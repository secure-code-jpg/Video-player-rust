//! Owns the sole libmpv 0.42 client handle for the playback worker.

#![allow(unsafe_code)]

use std::{
    ffi::{CStr, c_char, c_int, c_uint, c_ulong, c_void},
    io,
    mem::ManuallyDrop,
    os::fd::OwnedFd,
    panic::catch_unwind,
    ptr::{self, NonNull},
};

use rustix::event::{EventfdFlags, eventfd};

const MPV_FORMAT_FLAG: c_int = 3;
const MPV_EVENT_NONE: c_uint = 0;
const MPV_EVENT_SHUTDOWN: c_uint = 1;
const MPV_EVENT_END_FILE: c_uint = 7;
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

pub(super) enum Event {
    Empty,
    Shutdown,
    EndOfFile,
    Other,
}

const RENDER_END: c_uint = 0;
const RENDER_API_TYPE: c_uint = 1;
const RENDER_OPENGL_INIT: c_uint = 2;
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
    fn mpv_get_property(
        handle: *mut MpvHandle,
        name: *const c_char,
        format: c_int,
        data: *mut c_void,
    ) -> c_int;
    fn mpv_command(handle: *mut MpvHandle, args: *const *const c_char) -> c_int;
    fn mpv_wait_event(handle: *mut MpvHandle, timeout: f64) -> *mut MpvEvent;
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
    renderer: NonNull<RenderHandle>,
    egl: NonNull<c_void>,
    client: ManuallyDrop<Client>,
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
        Ok(Self {
            renderer,
            egl,
            client: ManuallyDrop::new(client),
        })
    }
}

impl Drop for WindowContext {
    fn drop(&mut self) {
        // SAFETY: EGL returns the current context for this thread.
        if unsafe { eglGetCurrentContext() } != self.egl.as_ptr() {
            // During abnormal window teardown the OS reclaims both handles.
            // Destroying either in this state would violate the render API.
            eprintln!("libmpv OpenGL context was unavailable during window teardown.");
            return;
        }
        // SAFETY: The creating EGL context is current and no rendering calls
        // can outlive this owner. The renderer must be freed before its client.
        unsafe {
            mpv_render_context_free(self.renderer.as_ptr());
            ManuallyDrop::drop(&mut self.client);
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
            [c"loadfile".as_ptr(), uri.as_ptr(), ptr::null()],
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
            MPV_EVENT_END_FILE => {
                // SAFETY: The pinned API specifies EndFile as the data type
                // for this event ID. The data shares the event's lifetime.
                let end = unsafe { event.data.cast::<EndFile>().as_ref() }
                    .ok_or_else(|| io::Error::other("libmpv returned no end-of-file data."))?;
                match end.reason {
                    MPV_END_FILE_REASON_EOF => Ok(Event::EndOfFile),
                    MPV_END_FILE_REASON_ERROR => Err(io::Error::other(format!(
                        "The selected video could not be played ({}).",
                        end.error
                    ))),
                    _ => Err(io::Error::other("Unexpected end of video.")),
                }
            }
            _ => Ok(Event::Other),
        }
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
