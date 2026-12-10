//! Owns the sole libmpv 0.42 client handle for the playback worker.

#![allow(unsafe_code)]

use std::{
    ffi::{CStr, c_char, c_int, c_uint, c_ulong, c_void},
    io,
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
