//! Owns the sole libmpv 0.42 client handle for the playback worker.

#![allow(unsafe_code)]

use std::{
    ffi::{CStr, CString, c_char, c_int, c_uint, c_ulong, c_void},
    fs::File,
    io,
    mem::ManuallyDrop,
    os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd},
    panic::catch_unwind,
    ptr::{self, NonNull},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicPtr, Ordering},
    },
    thread::{self, ThreadId},
};

use eframe::glow::{self, HasContext};
use rustix::{
    event::{EventfdFlags, eventfd},
    io::Errno,
};

const MPV_EVENT_NONE: c_uint = 0;
const MPV_EVENT_SHUTDOWN: c_uint = 1;
const MPV_EVENT_COMMAND_REPLY: c_uint = 5;
const MPV_EVENT_TICK: c_uint = 14;
const MPV_EVENT_PROPERTY_CHANGE: c_uint = 22;
const MPV_EVENT_QUEUE_OVERFLOW: c_uint = 24;
const MPV_FORMAT_NONE: c_int = 0;
const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;
const DECODER_PROPERTY: u64 = 1;
const POSITION_PROPERTY: u64 = 2;
const DURATION_PROPERTY: u64 = 3;
const PAUSE_PROPERTY: u64 = 4;
const TRACKS_PROPERTY: u64 = 5;
const SUBTITLE_SELECTION_PROPERTY: u64 = 6;
const SUBTITLE_DELAY_PROPERTY: u64 = 7;
const AUDIO_SELECTION_PROPERTY: u64 = 8;
const SELECT_AUDIO_REPLY: u64 = 4;
const ADD_AUDIO_REPLY: u64 = 5;
const ADD_SUBTITLE_REPLY: u64 = 1;
const LOAD_VIDEO_REPLY: u64 = 2;
const SELECT_SUBTITLE_REPLY: u64 = 3;
const MAX_TRACKS_SCANNED: i64 = 64;
const MAX_EXTERNAL_TRACKS_PER_KIND: usize = 4;
const MPV_EVENT_END_FILE: c_uint = 7;
const MPV_EVENT_FILE_LOADED: c_uint = 8;
const MPV_EVENT_IDLE: c_uint = 11;
const MPV_END_FILE_REASON_ERROR: c_uint = 4;

#[repr(C)]
struct EndFile {
    reason: c_uint,
    error: c_int,
    playlist_entry_id: i64,
    playlist_insert_id: i64,
    playlist_insert_num_entries: c_int,
}

const CLIENT_API_VERSION: c_ulong = (2 << 16) | 6;

#[repr(C)]
struct MpvHandle {
    private: [u8; 0],
}

#[repr(C)]
struct MpvEvent {
    event_id: c_uint,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

pub(crate) enum Event {
    Empty,
    Shutdown,
    FileLoaded,
    FileEnded,
    VideoLoadReply(Result<(), String>),
    Idle,
    Decoder(Option<Decoder>),
    Position(Option<f64>),
    Duration(Option<f64>),
    Paused(bool),
    CommandFailed(String),
    PlaybackError(String),
    TracksChanged,
    SubtitleSelected,
    AudioSelected,
    SubtitleDelay(i32),
    ExternalTrackAdded(TrackKind, Result<(), String>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decoder {
    Software,
    Vaapi,
    OtherHardware,
}

fn decoder_from_mpv(value: &CStr) -> Decoder {
    match value.to_bytes() {
        b"no" => Decoder::Software,
        b"vaapi" => Decoder::Vaapi,
        _ => Decoder::OtherHardware,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum TrackKind {
    Audio,
    Subtitle,
}

pub(crate) struct MediaTrack {
    pub(crate) id: i64,
    pub(crate) language: Option<String>,
    pub(crate) external: bool,
    pub(crate) selected: bool,
}

#[derive(Default)]
struct ExternalTracks {
    retained: Vec<File>,
    pending: Option<File>,
    playback_ended: bool,
}

enum PendingVideo {
    AwaitingReply(File),
    Replacing(File),
}

#[derive(Default)]
struct VideoDescriptors {
    current: Option<File>,
    pending: Option<PendingVideo>,
}

impl VideoDescriptors {
    fn complete_load(&mut self, accepted: bool) -> io::Result<()> {
        let file = match self.pending.take() {
            Some(PendingVideo::AwaitingReply(file)) => file,
            pending => {
                self.pending = pending;
                return Err(io::Error::other("Unexpected video load reply."));
            }
        };
        if accepted {
            if self.current.is_some() {
                self.pending = Some(PendingVideo::Replacing(file));
            } else {
                self.current = Some(file);
            }
        }
        Ok(())
    }

    fn end_current(&mut self) -> bool {
        // END_FILE follows uninit_demuxer. A natural EOF can precede the
        // reply to a replacement, so that reply still owns its pending fd.
        self.current = match self.pending.take() {
            Some(PendingVideo::Replacing(file)) => Some(file),
            pending => {
                self.pending = pending;
                None
            }
        };
        self.current.is_some()
    }
}

#[repr(C)]
struct EventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

enum PropertyOutput<'a> {
    Integer(&'a mut i64),
    Flag(&'a mut c_int),
    String(&'a mut *mut c_char),
}

pub(crate) enum Action {
    TogglePause,
    SeekBack,
    SeekForward,
    SeekTo(f64),
    ChangeVolume(i8),
    ToggleMute,
    Speed(u16),
    ShiftSubtitles(i32),
}

pub(crate) enum PlaybackNotice {
    ControlsHidden(bool),
    Pause(bool),
    Fullscreen(bool),
    SubtitleSelection,
    AudioSelection,
}

const RENDER_END: c_uint = 0;
const RENDER_API_TYPE: c_uint = 1;
const RENDER_OPENGL_INIT: c_uint = 2;
const RENDER_OPENGL_FBO: c_uint = 3;
const RENDER_FLIP_Y: c_uint = 4;
const RENDER_WAYLAND_DISPLAY: c_uint = 9;
const RENDER_BLOCK_FOR_TARGET_TIME: c_uint = 12;
const RENDER_SKIP: c_uint = 13;

#[repr(C)]
struct RenderHandle {
    private: [u8; 0],
}

#[repr(C)]
struct RenderParam {
    kind: c_uint,
    data: *mut c_void,
}

#[repr(C)]
struct OpenGlFbo {
    framebuffer: c_int,
    width: c_int,
    height: c_int,
    internal_format: c_int,
}

pub(crate) type GlResolver = dyn Fn(&CStr) -> *const c_void + Send + Sync;

#[repr(C)]
struct OpenGlInit {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    context: *mut c_void,
}

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetCurrentContext() -> *mut c_void;
}

#[link(name = "mpv")]
unsafe extern "C" {
    fn mpv_client_api_version() -> c_ulong;
    fn mpv_create() -> *mut MpvHandle;
    fn mpv_set_option_string(
        handle: *mut MpvHandle,
        name: *const c_char,
        value: *const c_char,
    ) -> c_int;
    fn mpv_initialize(handle: *mut MpvHandle) -> c_int;
    fn mpv_free(data: *mut c_void);
    fn mpv_get_property(
        handle: *mut MpvHandle,
        name: *const c_char,
        format: c_int,
        data: *mut c_void,
    ) -> c_int;
    fn mpv_observe_property(
        handle: *mut MpvHandle,
        id: u64,
        name: *const c_char,
        format: c_int,
    ) -> c_int;
    fn mpv_unobserve_property(handle: *mut MpvHandle, id: u64) -> c_int;
    fn mpv_request_event(handle: *mut MpvHandle, event: c_uint, enable: c_int) -> c_int;
    fn mpv_command_async(handle: *mut MpvHandle, id: u64, args: *const *const c_char) -> c_int;
    fn mpv_wait_event(handle: *mut MpvHandle, timeout: f64) -> *mut MpvEvent;
    fn mpv_error_string(error: c_int) -> *const c_char;
    fn mpv_set_wakeup_callback(
        handle: *mut MpvHandle,
        callback: Option<unsafe extern "C" fn(*mut c_void)>,
        data: *mut c_void,
    );
    fn mpv_terminate_destroy(handle: *mut MpvHandle);
    fn mpv_render_context_create(
        context: *mut *mut RenderHandle,
        handle: *mut MpvHandle,
        params: *mut RenderParam,
    ) -> c_int;
    fn mpv_render_context_free(context: *mut RenderHandle);
    fn mpv_render_context_render(context: *mut RenderHandle, params: *mut RenderParam) -> c_int;
    fn mpv_render_context_set_update_callback(
        context: *mut RenderHandle,
        callback: Option<unsafe extern "C" fn(*mut c_void)>,
        data: *mut c_void,
    );
}

pub(super) struct Client {
    handle: NonNull<MpvHandle>,
    wakeup: Arc<Wakeup>,
    draining_events: bool,
}

pub(crate) struct Wakeup {
    fd: OwnedFd,
    pending: AtomicBool,
    client_events: AtomicBool,
}

impl Wakeup {
    fn new() -> io::Result<Self> {
        Ok(Self {
            fd: eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?,
            pending: AtomicBool::new(false),
            client_events: AtomicBool::new(false),
        })
    }

    fn signal(&self, client_events: bool) {
        if client_events {
            self.client_events.store(true, Ordering::Release);
        }
        if self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let counter = 1_u64.to_ne_bytes();
        loop {
            match rustix::io::write(&self.fd, &counter) {
                Ok(_) | Err(Errno::AGAIN) => return,
                Err(Errno::INTR) => {}
                Err(_) => {
                    self.pending.store(false, Ordering::Release);
                    return;
                }
            }
        }
    }

    fn take_client_events(&self) -> bool {
        self.client_events.load(Ordering::Acquire)
            && self.client_events.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn acknowledge(&self) -> io::Result<bool> {
        let mut counter = [0; size_of::<u64>()];
        loop {
            match rustix::io::read(&self.fd, &mut counter) {
                Ok(_) => {
                    // The listener requests a new pass after clearing this flag.
                    // Any callback coalesced before the clear is covered by that pass.
                    self.pending.store(false, Ordering::Release);
                    return Ok(true);
                }
                Err(Errno::AGAIN) => return Ok(false),
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl AsFd for Wakeup {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

unsafe extern "C" fn notify<const CLIENT_EVENTS: bool>(data: *mut c_void) {
    // SAFETY: Client keeps the Arc allocation live until libmpv synchronizes
    // removal of both callbacks. Wakeup only uses atomics and a nonblocking fd.
    let wakeup = unsafe { &*data.cast::<Wakeup>() };
    if let Err(payload) = catch_unwind(|| wakeup.signal(CLIENT_EVENTS)) {
        // A panic payload can itself panic on drop.
        std::mem::forget(payload);
    }
}

pub(crate) struct WindowContext {
    target: ManuallyDrop<Arc<RenderTarget>>,
    client: ManuallyDrop<Client>,
    video: ManuallyDrop<VideoDescriptors>,
    properties_observed: bool,
    position_observed: bool,
    subtitles: ManuallyDrop<ExternalTracks>,
    audio: ManuallyDrop<ExternalTracks>,
}

pub(crate) struct RenderTarget {
    renderer: AtomicPtr<RenderHandle>,
    idle_cleanup_pending: AtomicBool,
    gl_resolver: Arc<GlResolver>,
    egl: usize,
    owner: ThreadId,
}

impl RenderTarget {
    fn is_current(&self) -> bool {
        // SAFETY: EGL returns the current context for this thread.
        self.owner == thread::current().id() && unsafe { eglGetCurrentContext() }.addr() == self.egl
    }

    pub(crate) fn paint(&self, gl: &glow::Context, width: i32, height: i32) -> io::Result<()> {
        if width <= 0 || height <= 0 {
            return Ok(());
        }
        if !self.is_current() {
            return Err(io::Error::other("The video OpenGL context is not current."));
        }
        let renderer = self.renderer.load(Ordering::Relaxed);
        if renderer.is_null() {
            return Ok(());
        }
        let mut fbo = OpenGlFbo {
            framebuffer: 0,
            width,
            height,
            internal_format: 0,
        };
        let mut flip: c_int = 1;
        let mut skip: c_int = 1;
        let mut wait: c_int = 0;
        let cleanup = self.idle_cleanup_pending.load(Ordering::Relaxed);
        let (first, second) = if cleanup {
            (
                RenderParam {
                    kind: RENDER_SKIP,
                    data: ptr::from_mut(&mut skip).cast(),
                },
                RenderParam {
                    kind: RENDER_BLOCK_FOR_TARGET_TIME,
                    data: ptr::from_mut(&mut wait).cast(),
                },
            )
        } else {
            (
                RenderParam {
                    kind: RENDER_OPENGL_FBO,
                    data: ptr::from_mut(&mut fbo).cast(),
                },
                RenderParam {
                    kind: RENDER_FLIP_Y,
                    data: ptr::from_mut(&mut flip).cast(),
                },
            )
        };
        let mut params = [
            first,
            second,
            RenderParam {
                kind: RENDER_END,
                data: ptr::null_mut(),
            },
        ];
        // SAFETY: This path only runs on the owner thread with the original
        // context current. Destruction is serialized on that same thread.
        // Glow is painting the default framebuffer and the parameters live
        // through the call. Glow reapplies its paint state after the callback.
        let result = unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.use_program(None);
            // With advanced control disabled, render pulls the pending frame
            // itself. Calling update first would acquire another native lock.
            mpv_render_context_render(renderer, params.as_mut_ptr())
        };
        if result < 0 {
            let operation = if cleanup {
                "reset the idle renderer"
            } else {
                "render the video"
            };
            return Err(io::Error::other(format!(
                "Could not {operation} ({result})."
            )));
        }
        if cleanup {
            self.idle_cleanup_pending.store(false, Ordering::Relaxed);
            #[cfg(target_env = "gnu")]
            // SAFETY: malloc_trim is thread-safe and releases only free allocator pages.
            unsafe {
                libc::malloc_trim(0);
            }
        }
        Ok(())
    }
}

unsafe extern "C" fn resolve_gl(context: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: The render target's Arc remains live through creation and
    // teardown. libmpv passes a NUL-terminated GL symbol name for this call.
    let (target, name) = unsafe { (&*context.cast::<RenderTarget>(), CStr::from_ptr(name)) };
    match catch_unwind(std::panic::AssertUnwindSafe(|| (target.gl_resolver)(name))) {
        Ok(address) => address.cast_mut(),
        Err(payload) => {
            std::mem::forget(payload);
            ptr::null_mut()
        }
    }
}

impl WindowContext {
    pub(super) fn new(
        client: Client,
        display: NonNull<c_void>,
        resolve: Arc<GlResolver>,
    ) -> io::Result<Self> {
        // SAFETY: EGL returns the current context for this thread, or null.
        let egl = NonNull::new(unsafe { eglGetCurrentContext() })
            .ok_or_else(|| io::Error::other("The Wayland EGL context is not current."))?;
        let target = Arc::new(RenderTarget {
            renderer: AtomicPtr::new(ptr::null_mut()),
            idle_cleanup_pending: AtomicBool::new(false),
            gl_resolver: resolve,
            egl: egl.as_ptr().addr(),
            owner: thread::current().id(),
        });
        let mut init = OpenGlInit {
            get_proc_address: resolve_gl,
            context: Arc::as_ptr(&target).cast_mut().cast(),
        };
        let mut params = [
            RenderParam {
                kind: RENDER_API_TYPE,
                data: c"opengl".as_ptr().cast_mut().cast(),
            },
            RenderParam {
                kind: RENDER_OPENGL_INIT,
                data: ptr::from_mut(&mut init).cast(),
            },
            RenderParam {
                kind: RENDER_WAYLAND_DISPLAY,
                data: display.as_ptr(),
            },
            RenderParam {
                kind: RENDER_END,
                data: ptr::null_mut(),
            },
        ];
        let mut renderer = ptr::null_mut();
        // SAFETY: Eframe calls creation with its GL context current and owns
        // the Wayland display for the app lifetime. The parameter array ends
        // with a sentinel. The callback stays at the same address after creation.
        let result = unsafe {
            mpv_render_context_create(&mut renderer, client.handle.as_ptr(), params.as_mut_ptr())
        };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not create libmpv OpenGL context ({result})."
            )));
        }
        let renderer = NonNull::new(renderer)
            .ok_or_else(|| io::Error::other("libmpv returned no OpenGL context."))?;
        target.renderer.store(renderer.as_ptr(), Ordering::Relaxed);
        // SAFETY: The callback points to the client's stable, live eventfd and
        // is cleared before the client is destroyed.
        unsafe {
            mpv_render_context_set_update_callback(
                renderer.as_ptr(),
                Some(notify::<false>),
                Arc::as_ptr(&client.wakeup).cast_mut().cast(),
            );
        }
        Ok(Self {
            target: ManuallyDrop::new(target),
            client: ManuallyDrop::new(client),
            video: ManuallyDrop::new(VideoDescriptors::default()),
            properties_observed: false,
            position_observed: false,
            subtitles: ManuallyDrop::new(ExternalTracks::default()),
            audio: ManuallyDrop::new(ExternalTracks::default()),
        })
    }

    pub(crate) fn act(&mut self, action: Action) -> io::Result<()> {
        let parameter;
        let (command, argument, value) = match action {
            Action::TogglePause => (c"cycle", c"pause", None),
            Action::SeekBack => (c"seek", c"-5", Some(c"relative")),
            Action::SeekForward => (c"seek", c"5", Some(c"relative")),
            Action::SeekTo(seconds) => {
                if !seconds.is_finite() || seconds < 0.0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Invalid seek position.",
                    ));
                }
                parameter = CString::new(format!("{seconds:.6}")).map_err(io::Error::other)?;
                (c"seek", parameter.as_c_str(), Some(c"absolute+exact"))
            }
            Action::ChangeVolume(change) => {
                parameter = CString::new(change.to_string()).map_err(io::Error::other)?;
                (c"add", c"volume", Some(parameter.as_c_str()))
            }
            Action::ToggleMute => (c"cycle", c"mute", None),
            Action::Speed(percent) => {
                parameter = CString::new(format!("{}.{:02}", percent / 100, percent % 100))
                    .map_err(io::Error::other)?;
                (c"set", c"speed", Some(parameter.as_c_str()))
            }
            Action::ShiftSubtitles(milliseconds) => {
                // libmpv uses seconds, with a negative delay advancing the cue.
                let seconds = f64::from(milliseconds) / 1000.0;
                parameter = CString::new(format!("{seconds:.3}")).map_err(io::Error::other)?;
                (c"add", c"sub-delay", Some(parameter.as_c_str()))
            }
        };
        // Pause uses the observed property to show a plain-language message.
        let osd = if matches!(action, Action::TogglePause) {
            c"no-osd"
        } else {
            c"osd-msg"
        };
        match value {
            Some(value) => self
                .client
                .queue_command(0, &[osd, command, argument, value]),
            None => self.client.queue_command(0, &[osd, command, argument]),
        }
    }

    pub(crate) fn show_notice(&mut self, notice: PlaybackNotice) -> io::Result<()> {
        let message = match notice {
            PlaybackNotice::ControlsHidden(true) => c"Controls hidden",
            PlaybackNotice::ControlsHidden(false) => c"Controls shown",
            PlaybackNotice::Pause(true) => c"Paused",
            PlaybackNotice::Pause(false) => c"Playing",
            PlaybackNotice::Fullscreen(true) => c"Fullscreen",
            PlaybackNotice::Fullscreen(false) => c"Windowed",
            PlaybackNotice::AudioSelection => c"Audio: ${current-tracks/audio/id:Off}",
            PlaybackNotice::SubtitleSelection => c"Subtitles: ${current-tracks/sub/id:Off}",
        };
        self.client
            .queue_command(0, &[c"expand-properties", c"show-text", message])
    }

    pub(crate) fn load(&mut self, media: File) -> io::Result<()> {
        if self.video.pending.is_some() {
            return Err(io::Error::other(
                "A video replacement is already in progress.",
            ));
        }
        if !self.properties_observed {
            for (id, name, format) in [
                (PAUSE_PROPERTY, c"pause", MPV_FORMAT_FLAG),
                (AUDIO_SELECTION_PROPERTY, c"aid", MPV_FORMAT_NONE),
                (TRACKS_PROPERTY, c"track-list", MPV_FORMAT_NONE),
                (SUBTITLE_SELECTION_PROPERTY, c"sid", MPV_FORMAT_NONE),
                (SUBTITLE_DELAY_PROPERTY, c"sub-delay", MPV_FORMAT_DOUBLE),
            ] {
                self.client.observe(id, name, format)?;
            }
            self.properties_observed = true;
        }
        let uri = CString::new(format!("fd://{}", media.as_raw_fd())).map_err(io::Error::other)?;
        self.client.load(&uri)?;
        self.video.pending = Some(PendingVideo::AwaitingReply(media));
        Ok(())
    }

    pub(crate) fn observe_position(&mut self, enabled: bool) -> io::Result<()> {
        if self.position_observed == enabled {
            return Ok(());
        }
        if enabled {
            self.client
                .observe(POSITION_PROPERTY, c"time-pos", MPV_FORMAT_DOUBLE)?;
        } else {
            self.client.unobserve(POSITION_PROPERTY)?;
        }
        self.position_observed = enabled;
        Ok(())
    }

    pub(crate) fn add_external_track(&mut self, kind: TrackKind, file: File) -> io::Result<()> {
        let (tracks, reply, command) = match kind {
            TrackKind::Audio => (&mut self.audio, ADD_AUDIO_REPLY, c"audio-add"),
            TrackKind::Subtitle => (&mut self.subtitles, ADD_SUBTITLE_REPLY, c"sub-add"),
        };
        if tracks.pending.is_some() || tracks.retained.len() >= MAX_EXTERNAL_TRACKS_PER_KIND {
            return Err(io::Error::other(
                "At most four external files of each track type can be loaded per video.",
            ));
        }
        let uri = CString::new(format!("fd://{}", file.as_raw_fd())).map_err(io::Error::other)?;
        self.client
            .queue_command(reply, &[command, &uri, c"select"])?;
        tracks.playback_ended = false;
        tracks.pending = Some(file);
        Ok(())
    }

    pub(crate) fn tracks(&self, kind: TrackKind) -> Vec<MediaTrack> {
        let count = self.client.int_property("track-list/count").unwrap_or(0);
        (0..count.min(MAX_TRACKS_SCANNED))
            .filter_map(|index| self.client.track(index, kind))
            .collect()
    }

    pub(crate) fn select_subtitle(&mut self, track: Option<i64>) -> io::Result<()> {
        self.select_track(TrackKind::Subtitle, track)
    }

    pub(crate) fn select_audio(&mut self, track: i64) -> io::Result<()> {
        self.select_track(TrackKind::Audio, Some(track))
    }

    fn select_track(&mut self, kind: TrackKind, track: Option<i64>) -> io::Result<()> {
        let (reply, property) = match kind {
            TrackKind::Subtitle => (SELECT_SUBTITLE_REPLY, c"sid"),
            TrackKind::Audio => (SELECT_AUDIO_REPLY, c"aid"),
        };
        let value = match track {
            Some(id) => CString::new(id.to_string()).map_err(io::Error::other)?,
            None => c"no".to_owned(),
        };
        self.client
            .queue_command(reply, &[c"set", property, &value])
    }

    pub(crate) fn next_event(&mut self) -> io::Result<Event> {
        let event = self.client.next_event()?;
        match &event {
            Event::VideoLoadReply(result) => {
                self.video.complete_load(result.is_ok())?;
                if result.is_ok() {
                    // Normal rendering will apply any outstanding native reset.
                    self.target
                        .idle_cleanup_pending
                        .store(false, Ordering::Relaxed);
                }
            }
            Event::FileLoaded => {
                // The UI clears these values per file. A replacement can have
                // the same duration or decoder, so request fresh observations.
                for (id, name, format) in [
                    (DECODER_PROPERTY, c"hwdec-current", MPV_FORMAT_STRING),
                    (DURATION_PROPERTY, c"duration", MPV_FORMAT_DOUBLE),
                ] {
                    self.client.unobserve(id)?;
                    self.client.observe(id, name, format)?;
                }
                if self.position_observed {
                    self.observe_position(false)?;
                    self.observe_position(true)?;
                }
            }
            Event::ExternalTrackAdded(kind, result) => {
                let tracks = match kind {
                    TrackKind::Audio => &mut self.audio,
                    TrackKind::Subtitle => &mut self.subtitles,
                };
                if let Some(file) = tracks.pending.take()
                    && result.is_ok()
                    && !tracks.playback_ended
                {
                    tracks.retained.push(file);
                }
            }
            Event::FileEnded | Event::PlaybackError(_) => {
                for tracks in [&mut self.audio, &mut self.subtitles] {
                    tracks.retained.clear();
                    tracks.playback_ended = true;
                }
                if self.video.end_current() {
                    return Ok(Event::Other);
                }
            }
            _ => {}
        }
        Ok(event)
    }

    pub(crate) fn wakeup(&self) -> Arc<Wakeup> {
        Arc::clone(&self.client.wakeup)
    }

    pub(crate) fn target(&self) -> Arc<RenderTarget> {
        Arc::clone(&self.target)
    }

    pub(crate) fn replacing_video(&self) -> bool {
        matches!(&self.video.pending, Some(PendingVideo::Replacing(_)))
    }

    pub(crate) fn request_idle_cleanup(&self) {
        // The idle event follows video output teardown. A pending load must
        // finish before the callback applies the idle reset.
        if self.video.current.is_none() {
            self.target
                .idle_cleanup_pending
                .store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn idle_cleanup_pending(&self) -> bool {
        self.video.current.is_none()
            && self.video.pending.is_none()
            && self.target.idle_cleanup_pending.load(Ordering::Relaxed)
    }
}

impl Drop for WindowContext {
    fn drop(&mut self) {
        let renderer = self
            .target
            .renderer
            .swap(ptr::null_mut(), Ordering::Relaxed);
        if !self.target.is_current() {
            // The process releases these resources after an abnormal window teardown.
            eprintln!("libmpv OpenGL context was unavailable during window teardown.");
            return;
        }
        // SAFETY: The original context is current on the owner thread. The
        // pointer is cleared so retained paint callbacks cannot use it again.
        unsafe {
            mpv_render_context_set_update_callback(renderer, None, ptr::null_mut());
            mpv_render_context_free(renderer);
        }
        // SAFETY: The renderer has been released and no native code uses the
        // borrowed descriptors after mpv_terminate_destroy stops and joins the core.
        unsafe {
            ManuallyDrop::drop(&mut self.client);
            ManuallyDrop::drop(&mut self.target);
            ManuallyDrop::drop(&mut self.video);
            ManuallyDrop::drop(&mut self.subtitles);
            ManuallyDrop::drop(&mut self.audio);
        }
    }
}

impl Client {
    pub(super) fn create() -> io::Result<Self> {
        // SAFETY: This library function has no parameters or preconditions.
        let version = unsafe { mpv_client_api_version() };
        if version != CLIENT_API_VERSION {
            return Err(io::Error::other("Unsupported libmpv client API version."));
        }

        let wakeup = Arc::new(Wakeup::new()?);
        // SAFETY: No existing client is required, and libmpv owns the returned allocation.
        let handle = unsafe { mpv_create() };
        NonNull::new(handle)
            .map(|handle| Self {
                handle,
                wakeup,
                draining_events: false,
            })
            .ok_or_else(|| io::Error::other("Could not create the libmpv client."))
    }

    pub(super) fn set_startup_option(&mut self, name: &CStr, value: &CStr) -> io::Result<()> {
        // SAFETY: The owned handle is live and exclusively borrowed. Both strings
        // remain NUL-terminated and valid for the duration of this synchronous call.
        let result =
            unsafe { mpv_set_option_string(self.handle.as_ptr(), name.as_ptr(), value.as_ptr()) };
        if result < 0 {
            return Err(io::Error::other(format!(
                "libmpv rejected startup option {} ({result}).",
                name.to_string_lossy()
            )));
        }
        Ok(())
    }

    pub(super) fn initialize(&mut self) -> io::Result<()> {
        // SAFETY: The owned handle is live, exclusively borrowed and configured
        // by the worker before calling this method once.
        let result = unsafe { mpv_initialize(self.handle.as_ptr()) };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not initialize the libmpv client ({result})."
            )));
        }
        // SAFETY: The client is live. Disabling delivery of the legacy tick
        // event leaves property notifications and the render callback active.
        let result = unsafe { mpv_request_event(self.handle.as_ptr(), MPV_EVENT_TICK, 0) };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not disable duplicate playback ticks ({result})."
            )));
        }
        // SAFETY: The callback data is a stable Arc address and remains valid
        // until Drop unregisters the callback under libmpv's wakeup lock.
        unsafe {
            mpv_set_wakeup_callback(
                self.handle.as_ptr(),
                Some(notify::<true>),
                Arc::as_ptr(&self.wakeup).cast_mut().cast(),
            );
        }
        Ok(())
    }

    fn observe(&self, id: u64, name: &CStr, format: c_int) -> io::Result<()> {
        // SAFETY: The client is initialized, and libmpv copies the property name.
        let result =
            unsafe { mpv_observe_property(self.handle.as_ptr(), id, name.as_ptr(), format) };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not observe {} ({result}).",
                name.to_string_lossy()
            )));
        }
        Ok(())
    }

    fn unobserve(&self, id: u64) -> io::Result<()> {
        // SAFETY: The initialized client owns the live handle. An unknown
        // observation ID simply removes zero observations.
        let result = unsafe { mpv_unobserve_property(self.handle.as_ptr(), id) };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not remove playback property observation {id} ({result})."
            )));
        }
        Ok(())
    }

    pub(super) fn load(&mut self, uri: &CStr) -> io::Result<()> {
        self.queue_command(
            LOAD_VIDEO_REPLY,
            &[
                c"loadfile",
                uri,
                c"replace",
                c"-1",
                c"aid=auto,sid=no,sub-delay=0",
            ],
        )
    }

    fn queue_command(&mut self, id: u64, args: &[&CStr]) -> io::Result<()> {
        const MAX_COMMAND_ARGS: usize = 5;
        let mut pointers = [ptr::null(); MAX_COMMAND_ARGS + 1];
        let slots = pointers[..MAX_COMMAND_ARGS]
            .get_mut(..args.len())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Too many playback command arguments.",
                )
            })?;
        for (slot, arg) in slots.iter_mut().zip(args) {
            *slot = arg.as_ptr();
        }
        // SAFETY: The referenced C strings live through the call. At least
        // one null pointer follows the arguments, which libmpv copies.
        let result = unsafe { mpv_command_async(self.handle.as_ptr(), id, pointers.as_ptr()) };
        if result < 0 {
            return Err(io::Error::other(mpv_error_message(result)));
        }
        Ok(())
    }

    fn int_property(&self, name: &str) -> Option<i64> {
        let mut value = 0;
        self.property(name, PropertyOutput::Integer(&mut value))?;
        Some(value)
    }

    fn flag_property(&self, name: &str) -> bool {
        let mut value = 0;
        self.property(name, PropertyOutput::Flag(&mut value))
            .is_some()
            && value != 0
    }

    fn property(&self, name: &str, output: PropertyOutput<'_>) -> Option<()> {
        let name = CString::new(name).ok()?;
        let (format, data) = match output {
            PropertyOutput::Integer(value) => (MPV_FORMAT_INT64, ptr::from_mut(value).cast()),
            PropertyOutput::Flag(value) => (MPV_FORMAT_FLAG, ptr::from_mut(value).cast()),
            PropertyOutput::String(value) => (MPV_FORMAT_STRING, ptr::from_mut(value).cast()),
        };
        // SAFETY: Each format uses its corresponding writable storage above.
        // The client, property name and output remain live throughout the call.
        let result = unsafe { mpv_get_property(self.handle.as_ptr(), name.as_ptr(), format, data) };
        (result >= 0).then_some(())
    }

    fn string_property<T>(&self, name: &str, read: impl FnOnce(&[u8]) -> T) -> Option<T> {
        let mut value = ptr::null_mut();
        self.property(name, PropertyOutput::String(&mut value))?;
        let value = NonNull::new(value)?;
        // SAFETY: For MPV_FORMAT_STRING libmpv returns an owned NUL-terminated
        // string. The callback receives bytes only for the duration of this call.
        let result = read(unsafe { CStr::from_ptr(value.as_ptr()) }.to_bytes());
        // SAFETY: This string was allocated by mpv_get_property for this caller.
        unsafe { mpv_free(value.as_ptr().cast()) };
        Some(result)
    }

    fn track(&self, index: i64, kind: TrackKind) -> Option<MediaTrack> {
        let prefix = format!("track-list/{index}");
        let stream_type: &[u8] = match kind {
            TrackKind::Audio => b"audio",
            TrackKind::Subtitle => b"sub",
        };
        if !self.string_property(&format!("{prefix}/type"), |value| value == stream_type)? {
            return None;
        }
        if !self.string_property(&format!("{prefix}/codec"), |value| match kind {
            TrackKind::Audio => super::AUDIO_DECODERS
                .to_bytes()
                .split(|byte| *byte == b',')
                .any(|codec| codec == value),
            TrackKind::Subtitle => matches!(value, b"subrip" | b"srt" | b"ass" | b"ssa"),
        })? {
            return None;
        }
        Some(MediaTrack {
            id: self
                .int_property(&format!("{prefix}/id"))
                .filter(|id| *id > 0)?,
            language: self
                .string_property(&format!("{prefix}/lang"), track_language)
                .flatten(),
            external: self.flag_property(&format!("{prefix}/external")),
            selected: self.flag_property(&format!("{prefix}/selected")),
        })
    }

    pub(super) fn next_event(&mut self) -> io::Result<Event> {
        if !self.draining_events && !self.wakeup.take_client_events() {
            return Ok(Event::Empty);
        }
        // A bounded UI pass may stop before libmpv has emptied its queue.
        // libmpv can coalesce callbacks until wait_event returns NONE.
        self.draining_events = true;
        // SAFETY: This client is the sole event consumer. The result remains
        // live until the next event call, and no reference escapes this method.
        let event = unsafe { mpv_wait_event(self.handle.as_ptr(), 0.0).as_ref() }
            .ok_or_else(|| io::Error::other("libmpv returned a null event."))?;
        match event.event_id {
            MPV_EVENT_NONE => {
                self.draining_events = false;
                Ok(Event::Empty)
            }
            MPV_EVENT_SHUTDOWN => Ok(Event::Shutdown),
            MPV_EVENT_QUEUE_OVERFLOW => {
                Err(io::Error::other("The playback event queue overflowed."))
            }
            MPV_EVENT_COMMAND_REPLY => {
                let result = if event.error < 0 {
                    Err(mpv_error_message(event.error))
                } else {
                    Ok(())
                };
                Ok(match event.reply_userdata {
                    LOAD_VIDEO_REPLY => Event::VideoLoadReply(result),
                    ADD_SUBTITLE_REPLY => Event::ExternalTrackAdded(TrackKind::Subtitle, result),
                    ADD_AUDIO_REPLY => Event::ExternalTrackAdded(TrackKind::Audio, result),
                    SELECT_AUDIO_REPLY if result.is_ok() => Event::AudioSelected,
                    SELECT_SUBTITLE_REPLY if result.is_ok() => Event::SubtitleSelected,
                    _ => result.err().map_or(Event::Other, Event::CommandFailed),
                })
            }
            MPV_EVENT_PROPERTY_CHANGE => {
                // SAFETY: This event ID carries a property with the same lifetime as the event.
                let property = unsafe { event.data.cast::<EventProperty>().as_ref() };
                Ok(property.map_or(Event::Other, |property| {
                    // SAFETY: libmpv keeps the property payload and any
                    // referenced string alive until the next event call.
                    unsafe { property_event(event.reply_userdata, property) }
                }))
            }
            MPV_EVENT_FILE_LOADED => Ok(Event::FileLoaded),
            MPV_EVENT_IDLE => Ok(Event::Idle),
            MPV_EVENT_END_FILE => {
                // SAFETY: The pinned API specifies EndFile as the data type
                // for this event ID. The data shares the event's lifetime.
                let end = unsafe { event.data.cast::<EndFile>().as_ref() }
                    .ok_or_else(|| io::Error::other("libmpv returned no end-of-file data."))?;
                match end.reason {
                    MPV_END_FILE_REASON_ERROR => {
                        Ok(Event::PlaybackError(mpv_error_message(end.error)))
                    }
                    _ => Ok(Event::FileEnded),
                }
            }
            _ => Ok(Event::Other),
        }
    }
}

fn mpv_error_message(error: c_int) -> String {
    // SAFETY: libmpv returns a pointer to a static, NUL-terminated error string.
    let message = unsafe { mpv_error_string(error) };
    if message.is_null() {
        format!("Unknown libmpv error ({error}).")
    } else {
        // SAFETY: The non-null pointer is the static string returned by libmpv.
        unsafe { CStr::from_ptr(message) }
            .to_string_lossy()
            .into_owned()
    }
}

fn track_language(value: &[u8]) -> Option<String> {
    if value.is_empty()
        || value.len() > 15
        || !value
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    {
        return None;
    }
    std::str::from_utf8(value).ok().map(str::to_owned)
}

/// A non-null payload and any referenced string must be live and match the format.
unsafe fn property_event(id: u64, property: &EventProperty) -> Event {
    match (id, property.format) {
        (TRACKS_PROPERTY | SUBTITLE_SELECTION_PROPERTY | AUDIO_SELECTION_PROPERTY, _) => {
            Event::TracksChanged
        }
        (DECODER_PROPERTY, MPV_FORMAT_STRING) => {
            // SAFETY: This format supplies a char* to a NUL-terminated string
            // with the enclosing event's lifetime.
            let value = unsafe {
                property
                    .data
                    .cast::<*const c_char>()
                    .as_ref()
                    .and_then(|pointer| (!pointer.is_null()).then(|| CStr::from_ptr(*pointer)))
            };
            Event::Decoder(value.map(decoder_from_mpv))
        }
        (DECODER_PROPERTY, _) => Event::Decoder(None),
        (SUBTITLE_DELAY_PROPERTY, _) => {
            // SAFETY: The payload meets the checked format's contract.
            unsafe { property_double(property) }.map_or(Event::Other, |seconds| {
                Event::SubtitleDelay((seconds * 1000.0).round() as i32)
            })
        }
        (POSITION_PROPERTY | DURATION_PROPERTY, _) => {
            // SAFETY: The payload meets the checked format's contract.
            let seconds = unsafe { property_double(property) }.filter(|seconds| *seconds >= 0.0);
            if id == POSITION_PROPERTY {
                Event::Position(seconds)
            } else {
                Event::Duration(seconds)
            }
        }
        (PAUSE_PROPERTY, MPV_FORMAT_FLAG) => {
            // SAFETY: The checked format supplies one int for this event.
            unsafe { property.data.cast::<c_int>().as_ref() }
                .map_or(Event::Other, |flag| Event::Paused(*flag != 0))
        }
        _ => Event::Other,
    }
}

/// A non-null MPV_FORMAT_DOUBLE payload must point to a live, aligned double.
unsafe fn property_double(property: &EventProperty) -> Option<f64> {
    if property.format != MPV_FORMAT_DOUBLE {
        return None;
    }
    // SAFETY: The checked format supplies one double for the lifetime of this event.
    unsafe { property.data.cast::<f64>().as_ref().copied() }.filter(|value| value.is_finite())
}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: This is the only owner of the handle, and no calls or auxiliary
        // handles can outlive it. libmpv also accepts an uninitialized handle here.
        unsafe {
            mpv_set_wakeup_callback(self.handle.as_ptr(), None, ptr::null_mut());
            mpv_terminate_destroy(self.handle.as_ptr());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Decoder, Event, EventProperty, MPV_FORMAT_DOUBLE, PendingVideo, SUBTITLE_DELAY_PROPERTY,
        VideoDescriptors, Wakeup, decoder_from_mpv, property_event, track_language,
    };
    use std::{fs::File, io, os::fd::AsRawFd, ptr};

    #[test]
    fn subtitle_delay_preserves_sign_and_rounds_to_milliseconds() {
        for (mut seconds, expected) in [(-0.2_f64, -200), (0.0, 0), (0.6000000000000001, 600)] {
            let property = EventProperty {
                name: ptr::null(),
                format: MPV_FORMAT_DOUBLE,
                data: ptr::from_mut(&mut seconds).cast(),
            };
            // SAFETY: The payload points to the live f64 declared above.
            let event = unsafe { property_event(SUBTITLE_DELAY_PROPERTY, &property) };
            assert!(matches!(
                event,
                Event::SubtitleDelay(delay) if delay == expected
            ));
        }
    }

    #[test]
    fn native_wakeup_coalesces_signals_and_rearms_after_acknowledgement() -> std::io::Result<()> {
        let wakeup = Wakeup::new()?;
        assert!(!wakeup.acknowledge()?);
        for _ in 0..3 {
            wakeup.signal(false);
            assert!(!wakeup.take_client_events());
            wakeup.signal(true);
            assert!(wakeup.acknowledge()?);
            assert!(!wakeup.acknowledge()?);
            assert!(wakeup.take_client_events());
            assert!(!wakeup.take_client_events());
        }
        Ok(())
    }

    #[test]
    fn video_descriptor_survives_eof_before_or_after_replacement_reply() -> io::Result<()> {
        for eof_before_reply in [false, true] {
            let old = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))?;
            let replacement = old.try_clone()?;
            let replacement_fd = replacement.as_raw_fd();
            let mut video = VideoDescriptors {
                current: Some(old),
                pending: Some(PendingVideo::AwaitingReply(replacement)),
            };
            if eof_before_reply {
                assert!(!video.end_current());
            }
            video.complete_load(true)?;
            if !eof_before_reply {
                assert!(video.end_current());
            }
            assert!(video.pending.is_none());
            assert_eq!(
                video.current.as_ref().map(AsRawFd::as_raw_fd),
                Some(replacement_fd)
            );
        }
        Ok(())
    }

    #[test]
    fn rejected_replacement_keeps_the_current_descriptor() -> io::Result<()> {
        let current = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))?;
        let replacement = current.try_clone()?;
        let current_fd = current.as_raw_fd();
        let mut video = VideoDescriptors {
            current: Some(current),
            pending: Some(PendingVideo::AwaitingReply(replacement)),
        };
        video.complete_load(false)?;
        assert!(video.pending.is_none());
        assert_eq!(
            video.current.as_ref().map(AsRawFd::as_raw_fd),
            Some(current_fd)
        );
        Ok(())
    }

    #[test]
    fn distinguishes_direct_vaapi_from_software_and_other_hardware_modes() {
        assert_eq!(decoder_from_mpv(c"no"), Decoder::Software);
        assert_eq!(decoder_from_mpv(c"vaapi"), Decoder::Vaapi);
        assert_eq!(decoder_from_mpv(c"vaapi-copy"), Decoder::OtherHardware);
    }
    #[test]
    fn track_languages_allow_only_short_ascii_tags() {
        assert_eq!(track_language(b"pt-BR").as_deref(), Some("pt-BR"));
        for invalid in [b"".as_slice(), b"en\n", b"en_US", b"0123456789012345"] {
            assert_eq!(track_language(invalid), None);
        }
    }
}
