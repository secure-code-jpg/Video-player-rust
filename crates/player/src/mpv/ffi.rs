//! Owns the sole libmpv 0.42 client handle for the playback worker.

#![allow(unsafe_code)]

use std::{
    ffi::{CStr, CString, c_char, c_int, c_uint, c_ulong, c_void},
    fs::File,
    io,
    mem::ManuallyDrop,
    os::fd::{AsRawFd, OwnedFd},
    panic::catch_unwind,
    ptr::{self, NonNull},
    sync::{
        Arc,
        atomic::{AtomicPtr, Ordering},
    },
    thread::{self, ThreadId},
};

use eframe::glow::{self, HasContext};
use rustix::event::{EventfdFlags, eventfd};

const MPV_EVENT_NONE: c_uint = 0;
const MPV_EVENT_SHUTDOWN: c_uint = 1;
const MPV_EVENT_COMMAND_REPLY: c_uint = 5;
const MPV_EVENT_PROPERTY_CHANGE: c_uint = 22;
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
const ADD_SUBTITLE_REPLY: u64 = 1;
const MAX_TRACKS_SCANNED: i64 = 64;
const MAX_EXTERNAL_SUBTITLES: usize = 4;
const MPV_EVENT_END_FILE: c_uint = 7;
const MPV_EVENT_FILE_LOADED: c_uint = 8;
const MPV_END_FILE_REASON_EOF: c_uint = 0;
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
    EndOfFile,
    FileLoaded,
    FileEnded,
    FileReplaced,
    Decoder(Option<Decoder>),
    Position(Option<f64>),
    Duration(Option<f64>),
    Paused(bool),
    CommandFailed(String),
    PlaybackError(String),
    SubtitleTracksChanged,
    SubtitleAdded(Result<(), String>),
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

pub(crate) struct SubtitleTrack {
    pub(crate) id: i64,
    pub(crate) language: Option<String>,
    pub(crate) external: bool,
    pub(crate) selected: bool,
}

#[derive(Default)]
struct ExternalSubtitles {
    retained: Vec<File>,
    pending: Option<File>,
    playback_ended: bool,
}

#[repr(C)]
struct EventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

pub(crate) enum Action {
    TogglePause,
    SeekBack,
    SeekForward,
    SeekTo(f64),
    VolumeDown,
    VolumeUp,
    ToggleMute,
    Speed(u16),
}

const RENDER_END: c_uint = 0;
const RENDER_API_TYPE: c_uint = 1;
const RENDER_OPENGL_INIT: c_uint = 2;
const RENDER_OPENGL_FBO: c_uint = 3;
const RENDER_FLIP_Y: c_uint = 4;
const RENDER_WAYLAND_DISPLAY: c_uint = 9;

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
    fn mpv_command_async(handle: *mut MpvHandle, id: u64, args: *const *const c_char) -> c_int;
    fn mpv_command(handle: *mut MpvHandle, args: *const *const c_char) -> c_int;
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
    fn mpv_render_context_update(context: *mut RenderHandle) -> u64;
    fn mpv_render_context_render(context: *mut RenderHandle, params: *mut RenderParam) -> c_int;
    fn mpv_render_context_set_update_callback(
        context: *mut RenderHandle,
        callback: Option<unsafe extern "C" fn(*mut c_void)>,
        data: *mut c_void,
    );
}

pub(super) struct Client {
    handle: NonNull<MpvHandle>,
    wakeup: Box<OwnedFd>,
}

unsafe extern "C" fn notify(data: *mut c_void) {
    // SAFETY: Client registers the stable heap address of an OwnedFd and keeps
    // it alive until libmpv has synchronized callback removal.
    let wakeup = unsafe { &*data.cast::<OwnedFd>() };
    if let Err(payload) = catch_unwind(|| {
        // The nonblocking counter coalesces notifications. A full counter is already readable.
        let _ = rustix::io::write(wakeup, &1_u64.to_ne_bytes());
    }) {
        // A panic payload can itself panic on drop.
        std::mem::forget(payload);
    }
}

pub(crate) struct WindowContext {
    target: Arc<RenderTarget>,
    client: ManuallyDrop<Client>,
    media: ManuallyDrop<Option<File>>,
    pending_media: ManuallyDrop<Option<File>>,
    properties_observed: bool,
    subtitles: ManuallyDrop<ExternalSubtitles>,
}

pub(crate) struct RenderTarget {
    renderer: AtomicPtr<RenderHandle>,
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
        let mut params = [
            RenderParam {
                kind: RENDER_OPENGL_FBO,
                data: ptr::from_mut(&mut fbo).cast(),
            },
            RenderParam {
                kind: RENDER_FLIP_Y,
                data: ptr::from_mut(&mut flip).cast(),
            },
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
            mpv_render_context_update(renderer);
            mpv_render_context_render(renderer, params.as_mut_ptr())
        };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not render the video ({result})."
            )));
        }
        Ok(())
    }
}

unsafe extern "C" fn resolve_gl(context: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: Creation passes the address of a live resolver reference. The
    // pinned renderer calls it synchronously with NUL-terminated GL symbols.
    let (resolve, name) = unsafe { (*context.cast::<&GlResolver>(), CStr::from_ptr(name)) };
    match catch_unwind(std::panic::AssertUnwindSafe(|| resolve(name))) {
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
        resolve: &GlResolver,
    ) -> io::Result<Self> {
        // SAFETY: EGL returns the current context for this thread, or null.
        let egl = NonNull::new(unsafe { eglGetCurrentContext() })
            .ok_or_else(|| io::Error::other("The Wayland EGL context is not current."))?;
        let mut init = OpenGlInit {
            get_proc_address: resolve_gl,
            context: ptr::from_ref(&resolve).cast_mut().cast(),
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
        // with a sentinel and the loader only uses the resolver during creation.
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
        // SAFETY: The callback points to the client's stable, live eventfd and
        // is cleared before the client is destroyed.
        unsafe {
            mpv_render_context_set_update_callback(
                renderer.as_ptr(),
                Some(notify),
                ptr::from_ref(client.wakeup.as_ref()).cast_mut().cast(),
            );
        }
        Ok(Self {
            target: Arc::new(RenderTarget {
                renderer: AtomicPtr::new(renderer.as_ptr()),
                egl: egl.as_ptr().addr(),
                owner: thread::current().id(),
            }),
            client: ManuallyDrop::new(client),
            media: ManuallyDrop::new(None),
            pending_media: ManuallyDrop::new(None),
            properties_observed: false,
            subtitles: ManuallyDrop::new(ExternalSubtitles::default()),
        })
    }

    pub(crate) fn act(&mut self, action: Action) -> io::Result<()> {
        let parameter;
        let args = match action {
            Action::TogglePause => [
                c"cycle".as_ptr(),
                c"pause".as_ptr(),
                ptr::null(),
                ptr::null(),
            ],
            Action::SeekBack => [
                c"seek".as_ptr(),
                c"-5".as_ptr(),
                c"relative".as_ptr(),
                ptr::null(),
            ],
            Action::SeekForward => [
                c"seek".as_ptr(),
                c"5".as_ptr(),
                c"relative".as_ptr(),
                ptr::null(),
            ],
            Action::SeekTo(seconds) => {
                if !seconds.is_finite() || seconds < 0.0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Invalid seek position.",
                    ));
                }
                parameter = CString::new(format!("{seconds:.6}")).map_err(io::Error::other)?;
                [
                    c"seek".as_ptr(),
                    parameter.as_ptr(),
                    c"absolute+exact".as_ptr(),
                    ptr::null(),
                ]
            }
            Action::VolumeDown => [
                c"add".as_ptr(),
                c"volume".as_ptr(),
                c"-5".as_ptr(),
                ptr::null(),
            ],
            Action::VolumeUp => [
                c"add".as_ptr(),
                c"volume".as_ptr(),
                c"5".as_ptr(),
                ptr::null(),
            ],
            Action::ToggleMute => [
                c"cycle".as_ptr(),
                c"mute".as_ptr(),
                ptr::null(),
                ptr::null(),
            ],
            Action::Speed(percent) => {
                parameter = CString::new(format!("{}.{:02}", percent / 100, percent % 100))
                    .map_err(io::Error::other)?;
                [
                    c"set".as_ptr(),
                    c"speed".as_ptr(),
                    parameter.as_ptr(),
                    ptr::null(),
                ]
            }
        };
        // SAFETY: Both the array and each used C string are valid until the
        // synchronous part of this function copies them. The array is terminated.
        let result = unsafe { mpv_command_async(self.client.handle.as_ptr(), 0, args.as_ptr()) };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not queue the playback command ({result})."
            )));
        }
        Ok(())
    }

    pub(crate) fn load(&mut self, media: File) -> io::Result<()> {
        if self.pending_media.is_some() {
            return Err(io::Error::other(
                "A video replacement is already in progress.",
            ));
        }
        if !self.properties_observed {
            for (id, name, format) in [
                (DECODER_PROPERTY, c"hwdec-current", MPV_FORMAT_STRING),
                (POSITION_PROPERTY, c"time-pos", MPV_FORMAT_DOUBLE),
                (DURATION_PROPERTY, c"duration", MPV_FORMAT_DOUBLE),
                (PAUSE_PROPERTY, c"pause", MPV_FORMAT_FLAG),
                (TRACKS_PROPERTY, c"track-list", MPV_FORMAT_NONE),
                (SUBTITLE_SELECTION_PROPERTY, c"sid", MPV_FORMAT_NONE),
            ] {
                // SAFETY: This initialized handle is exclusively owned, and each
                // name is static. Fixed IDs identify the property events.
                let result = unsafe {
                    mpv_observe_property(self.client.handle.as_ptr(), id, name.as_ptr(), format)
                };
                if result < 0 {
                    return Err(io::Error::other(format!(
                        "Could not observe playback state ({result})."
                    )));
                }
            }
            self.properties_observed = true;
        }
        let uri = CString::new(format!("fd://{}", media.as_raw_fd())).map_err(io::Error::other)?;
        let replacing = self.media.is_some();
        self.client.load(&uri)?;
        if replacing {
            *self.pending_media = Some(media);
        } else {
            *self.media = Some(media);
        }
        Ok(())
    }

    pub(crate) fn add_subtitle(&mut self, subtitle: File) -> io::Result<()> {
        if self.subtitles.pending.is_some()
            || self.subtitles.retained.len() >= MAX_EXTERNAL_SUBTITLES
        {
            return Err(io::Error::other(
                "At most four external subtitle files can be loaded per video.",
            ));
        }
        let uri =
            CString::new(format!("fd://{}", subtitle.as_raw_fd())).map_err(io::Error::other)?;
        self.client.queue_command(
            ADD_SUBTITLE_REPLY,
            [
                c"sub-add".as_ptr(),
                uri.as_ptr(),
                c"select".as_ptr(),
                ptr::null(),
            ],
        )?;
        self.subtitles.playback_ended = false;
        self.subtitles.pending = Some(subtitle);
        Ok(())
    }

    pub(crate) fn subtitle_tracks(&self) -> Vec<SubtitleTrack> {
        let count = self.client.int_property("track-list/count").unwrap_or(0);
        (0..count.min(MAX_TRACKS_SCANNED))
            .filter_map(|index| self.client.subtitle_track(index))
            .collect()
    }

    pub(crate) fn select_subtitle(&mut self, track: Option<i64>) -> io::Result<()> {
        let value = match track {
            Some(id) => CString::new(id.to_string()).map_err(io::Error::other)?,
            None => c"no".to_owned(),
        };
        self.client.queue_command(
            0,
            [
                c"set".as_ptr(),
                c"sid".as_ptr(),
                value.as_ptr(),
                ptr::null(),
            ],
        )
    }

    pub(crate) fn next_event(&mut self) -> io::Result<Event> {
        let event = self.client.next_event()?;
        if let Event::SubtitleAdded(result) = &event
            && let Some(file) = self.subtitles.pending.take()
            && result.is_ok()
            && !self.subtitles.playback_ended
        {
            self.subtitles.retained.push(file);
        }
        if matches!(
            &event,
            Event::EndOfFile | Event::FileEnded | Event::PlaybackError(_)
        ) {
            self.subtitles.retained.clear();
            self.subtitles.playback_ended = true;
            if let Some(media) = self.pending_media.take() {
                let previous = self.media.take();
                *self.media = Some(media);
                drop(previous);
                return Ok(Event::FileReplaced);
            }
            self.media.take();
        }
        Ok(event)
    }

    pub(crate) fn wakeup(&self) -> &OwnedFd {
        self.client.wakeup()
    }

    pub(crate) fn target(&self) -> Arc<RenderTarget> {
        self.target.clone()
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
        if self.client.idle().is_ok_and(|idle| !idle)
            && let Err(error) = self.client.stop()
        {
            eprintln!("{error}");
        }
        // SAFETY: The renderer has been released and no native code uses the
        // borrowed media descriptor after the client's synchronous teardown.
        unsafe {
            ManuallyDrop::drop(&mut self.client);
            ManuallyDrop::drop(&mut self.media);
            ManuallyDrop::drop(&mut self.pending_media);
            ManuallyDrop::drop(&mut self.subtitles);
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

        let wakeup = Box::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?);
        // SAFETY: No existing client is required, and libmpv owns the returned allocation.
        let handle = unsafe { mpv_create() };
        NonNull::new(handle)
            .map(|handle| Self { handle, wakeup })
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
        // SAFETY: The callback data is a stable heap address and remains valid
        // until Drop unregisters the callback under libmpv's wakeup lock.
        unsafe {
            mpv_set_wakeup_callback(
                self.handle.as_ptr(),
                Some(notify),
                ptr::from_ref(self.wakeup.as_ref()).cast_mut().cast(),
            );
        }
        Ok(())
    }

    pub(super) fn idle(&mut self) -> io::Result<bool> {
        let mut flag: c_int = 0;
        // SAFETY: MPV_FORMAT_FLAG writes one int. The output and fixed name
        // remain valid for the duration of this synchronous call.
        let result = unsafe {
            mpv_get_property(
                self.handle.as_ptr(),
                c"idle-active".as_ptr(),
                MPV_FORMAT_FLAG,
                ptr::from_mut(&mut flag).cast(),
            )
        };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not read libmpv idle state ({result})."
            )));
        }
        Ok(flag != 0)
    }

    pub(super) fn stop(&mut self) -> io::Result<()> {
        self.command([c"stop".as_ptr(), ptr::null()], "Could not stop libmpv")
    }

    pub(super) fn load(&mut self, uri: &CStr) -> io::Result<()> {
        self.command(
            [
                c"loadfile".as_ptr(),
                uri.as_ptr(),
                c"replace".as_ptr(),
                c"-1".as_ptr(),
                c"sid=no".as_ptr(),
                ptr::null(),
            ],
            "Could not load the selected video",
        )
    }

    fn command<const COUNT: usize>(
        &mut self,
        args: [*const c_char; COUNT],
        failure: &'static str,
    ) -> io::Result<()> {
        // SAFETY: Both callers supply a null-terminated array of valid C strings.
        // libmpv copies the arguments before returning from this synchronous call.
        let result = unsafe { mpv_command(self.handle.as_ptr(), args.as_ptr()) };
        if result < 0 {
            return Err(io::Error::other(format!("{failure} ({result}).")));
        }
        Ok(())
    }

    fn queue_command<const COUNT: usize>(
        &mut self,
        id: u64,
        args: [*const c_char; COUNT],
    ) -> io::Result<()> {
        // SAFETY: Both callers supply valid C strings in a null-terminated array.
        // libmpv copies the arguments before returning.
        let result = unsafe { mpv_command_async(self.handle.as_ptr(), id, args.as_ptr()) };
        if result < 0 {
            return Err(io::Error::other(mpv_error_message(result)));
        }
        Ok(())
    }

    fn int_property(&self, name: &str) -> Option<i64> {
        // SAFETY: libmpv stores an i64 for MPV_FORMAT_INT64.
        unsafe { self.property(name, MPV_FORMAT_INT64) }
    }

    fn flag_property(&self, name: &str) -> bool {
        // SAFETY: libmpv stores a C int for MPV_FORMAT_FLAG.
        unsafe { self.property::<c_int>(name, MPV_FORMAT_FLAG) }.is_some_and(|value| value != 0)
    }

    /// The caller must supply storage of the exact Rust equivalent of the C
    /// output type for this libmpv format.
    unsafe fn property<T: Default>(&self, name: &str, format: c_int) -> Option<T> {
        let name = CString::new(name).ok()?;
        let mut value = T::default();
        // SAFETY: The caller guarantees that the storage matches the format.
        // The property name and output storage remain live for the call.
        let result = unsafe {
            mpv_get_property(
                self.handle.as_ptr(),
                name.as_ptr(),
                format,
                ptr::from_mut(&mut value).cast(),
            )
        };
        (result >= 0).then_some(value)
    }

    fn string_property<T>(&self, name: &str, read: impl FnOnce(&[u8]) -> T) -> Option<T> {
        // SAFETY: libmpv stores a char pointer for MPV_FORMAT_STRING.
        let value: *mut c_char = unsafe { self.property(name, MPV_FORMAT_STRING) }?;
        let value = NonNull::new(value)?;
        // SAFETY: For MPV_FORMAT_STRING libmpv returns an owned NUL-terminated
        // string. The callback receives bytes only for the duration of this call.
        let result = read(unsafe { CStr::from_ptr(value.as_ptr()) }.to_bytes());
        // SAFETY: This string was allocated by mpv_get_property for this caller.
        unsafe { mpv_free(value.as_ptr().cast()) };
        Some(result)
    }

    fn subtitle_track(&self, index: i64) -> Option<SubtitleTrack> {
        let prefix = format!("track-list/{index}");
        if !self.string_property(&format!("{prefix}/type"), |value| value == b"sub")? {
            return None;
        }
        if !self.string_property(&format!("{prefix}/codec"), |value| {
            matches!(value, b"subrip" | b"srt" | b"ass" | b"ssa")
        })? {
            return None;
        }
        Some(SubtitleTrack {
            id: self
                .int_property(&format!("{prefix}/id"))
                .filter(|id| *id > 0)?,
            language: self
                .string_property(&format!("{prefix}/lang"), subtitle_language)
                .flatten(),
            external: self.flag_property(&format!("{prefix}/external")),
            selected: self.flag_property(&format!("{prefix}/selected")),
        })
    }

    pub(super) fn wakeup(&self) -> &OwnedFd {
        &self.wakeup
    }

    pub(super) fn next_event(&mut self) -> io::Result<Event> {
        // SAFETY: This client is the sole event consumer. The result remains
        // live until the next event call, and no reference escapes this method.
        let event = unsafe { mpv_wait_event(self.handle.as_ptr(), 0.0).as_ref() }
            .ok_or_else(|| io::Error::other("libmpv returned a null event."))?;
        match event.event_id {
            MPV_EVENT_NONE => Ok(Event::Empty),
            MPV_EVENT_SHUTDOWN => Ok(Event::Shutdown),
            MPV_EVENT_COMMAND_REPLY if event.reply_userdata == ADD_SUBTITLE_REPLY => {
                Ok(Event::SubtitleAdded(if event.error < 0 {
                    Err(mpv_error_message(event.error))
                } else {
                    Ok(())
                }))
            }
            MPV_EVENT_COMMAND_REPLY if event.error < 0 => {
                Ok(Event::CommandFailed(mpv_error_message(event.error)))
            }
            MPV_EVENT_PROPERTY_CHANGE => {
                // SAFETY: This event ID carries a property with the same lifetime as the event.
                let property = unsafe { event.data.cast::<EventProperty>().as_ref() };
                Ok(property.map_or(Event::Other, |property| {
                    property_event(event.reply_userdata, property)
                }))
            }
            MPV_EVENT_FILE_LOADED => Ok(Event::FileLoaded),
            MPV_EVENT_END_FILE => {
                // SAFETY: The pinned API specifies EndFile as the data type
                // for this event ID. The data shares the event's lifetime.
                let end = unsafe { event.data.cast::<EndFile>().as_ref() }
                    .ok_or_else(|| io::Error::other("libmpv returned no end-of-file data."))?;
                match end.reason {
                    MPV_END_FILE_REASON_EOF => Ok(Event::EndOfFile),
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

fn subtitle_language(value: &[u8]) -> Option<String> {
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

fn property_event(id: u64, property: &EventProperty) -> Event {
    match (id, property.format) {
        (TRACKS_PROPERTY | SUBTITLE_SELECTION_PROPERTY, _) => Event::SubtitleTracksChanged,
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
        (POSITION_PROPERTY | DURATION_PROPERTY, format) => {
            let seconds = if format == MPV_FORMAT_DOUBLE {
                // SAFETY: The checked format supplies one double for this event.
                unsafe { property.data.cast::<f64>().as_ref().copied() }
                    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            } else {
                None
            };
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
mod decoder_tests {
    use super::{Decoder, decoder_from_mpv, subtitle_language};

    #[test]
    fn distinguishes_direct_vaapi_from_software_and_other_hardware_modes() {
        assert_eq!(decoder_from_mpv(c"no"), Decoder::Software);
        assert_eq!(decoder_from_mpv(c"vaapi"), Decoder::Vaapi);
        assert_eq!(decoder_from_mpv(c"vaapi-copy"), Decoder::OtherHardware);
    }
    #[test]
    fn subtitle_languages_allow_only_short_ascii_tags() {
        assert_eq!(subtitle_language(b"pt-BR").as_deref(), Some("pt-BR"));
        for invalid in [b"".as_slice(), b"en\n", b"en_US", b"0123456789012345"] {
            assert_eq!(subtitle_language(invalid), None);
        }
    }
}
