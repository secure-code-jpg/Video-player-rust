//! Owns the sole libmpv 0.42 client handle for the playback worker.

#![allow(unsafe_code)]

use std::{
    ffi::{CStr, c_char, c_int, c_ulong},
    io,
    ptr::NonNull,
};

const CLIENT_API_VERSION: c_ulong = (2 << 16) | 6;

#[repr(C)]
struct MpvHandle {
    private: [u8; 0],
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
    fn mpv_terminate_destroy(handle: *mut MpvHandle);
}

pub(super) struct Client(NonNull<MpvHandle>);

impl Client {
    pub(super) fn create() -> io::Result<Self> {
        // SAFETY: This library function has no parameters or preconditions.
        let version = unsafe { mpv_client_api_version() };
        if version != CLIENT_API_VERSION {
            return Err(io::Error::other("Unsupported libmpv client API version."));
        }

        // SAFETY: No existing client is required, and libmpv owns the returned allocation.
        let handle = unsafe { mpv_create() };
        NonNull::new(handle)
            .map(Self)
            .ok_or_else(|| io::Error::other("Could not create the libmpv client."))
    }

    pub(super) fn set_startup_option(&mut self, name: &CStr, value: &CStr) -> io::Result<()> {
        // SAFETY: The owned handle is live and exclusively borrowed. Both strings
        // remain NUL-terminated and valid for the duration of this synchronous call.
        let result =
            unsafe { mpv_set_option_string(self.0.as_ptr(), name.as_ptr(), value.as_ptr()) };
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
        let result = unsafe { mpv_initialize(self.0.as_ptr()) };
        if result < 0 {
            return Err(io::Error::other(format!(
                "Could not initialize the libmpv client ({result})."
            )));
        }
        Ok(())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: This is the only owner of the handle, and no calls or auxiliary
        // handles can outlive it. libmpv also accepts an uninitialized handle here.
        unsafe { mpv_terminate_destroy(self.0.as_ptr()) }
    }
}
