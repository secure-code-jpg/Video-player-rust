//! Linux resource limits for the sandboxed playback worker.

use std::io;

use rustix::process::{Resource, Rlimit, prlimit};

const DATA_LIMIT_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub(crate) fn limit_private_memory() -> io::Result<()> {
    let limit = prlimit(None, Resource::Data, None).map_err(|error| {
        io::Error::other(format!("Could not read the worker memory limit: {error}"))
    })?;
    // Keep a stricter inherited limit and prevent the worker from raising it.
    let ceiling = DATA_LIMIT_BYTES
        .min(limit.current.unwrap_or(u64::MAX))
        .min(limit.maximum.unwrap_or(u64::MAX));
    prlimit(
        None,
        Resource::Data,
        Some(Rlimit {
            current: Some(ceiling),
            maximum: Some(ceiling),
        }),
    )
    .map_err(|error| {
        io::Error::other(format!(
            "Could not enforce the worker memory limit: {error}"
        ))
    })?;
    Ok(())
}
