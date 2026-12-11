//! Linux resource limits for the sandboxed playback worker.
#![allow(unsafe_code)]

use std::io;

const DATA_LIMIT_BYTES: libc::rlim_t = 2 * 1024 * 1024 * 1024;

pub(crate) fn limit_private_memory() -> io::Result<()> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: limit is writable storage of the size and alignment required by
    // getrlimit. Check the return value because a syscall filter can deny it.
    if unsafe { libc::getrlimit(libc::RLIMIT_DATA, &raw mut limit) } != 0 {
        return Err(io::Error::other(format!(
            "Could not read the worker memory limit: {}",
            io::Error::last_os_error()
        )));
    }

    // Keep a stricter inherited limit and prevent the worker from raising it.
    let ceiling = limit.rlim_cur.min(limit.rlim_max).min(DATA_LIMIT_BYTES);
    limit.rlim_cur = ceiling;
    limit.rlim_max = ceiling;
    // SAFETY: limit is initialized and valid throughout this synchronous call.
    if unsafe { libc::setrlimit(libc::RLIMIT_DATA, &raw const limit) } != 0 {
        return Err(io::Error::other(format!(
            "Could not enforce the worker memory limit: {}",
            io::Error::last_os_error()
        )));
    }
    Ok(())
}
