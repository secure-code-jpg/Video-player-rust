//! Fixed libmpv playback settings and the inherited video descriptor.

mod ffi;

pub(crate) use ffi::{Action, Event, GlResolver, WindowContext};

use rustix::{
    fs::{Mode, OFlags, open},
    io::Errno,
};
use std::{ffi::c_void, fs::File, io, ptr::NonNull};

pub(crate) fn open_window_context(
    display: NonNull<c_void>,
    resolve: &GlResolver,
) -> io::Result<WindowContext> {
    let mut client = ffi::Client::create()?;
    // The packaged build excludes scripts, OSC and yt-dlp at compile time.
    for (name, value) in [
        (c"config", c"no"),
        (c"autoload-files", c"no"),
        (c"access-references", c"no"),
        (c"embeddedfonts", c"no"),
        (c"audio-pitch-correction", c"yes"),
        (c"input-default-bindings", c"no"),
        (c"input-vo-keyboard", c"no"),
        (c"save-position-on-quit", c"no"),
        (c"cache-on-disk", c"no"),
        (c"demuxer", c"lavf"),
        (c"demuxer-lavf-o", c"format_whitelist=[mov,matroska]"),
        (c"vd", c"hevc,libdav1d,av1"),
        (c"ad", c"aac,mp3,mp3float,opus,flac,ac3"),
        (c"vo", c"libmpv"),
        (c"ao", c"pulse"),
        (c"volume-max", c"100"),
        (c"hwdec", c"vaapi"),
    ] {
        client.set_startup_option(name, value)?;
    }
    client.initialize()?;
    WindowContext::new(client, display, resolve)
}

/// Reopen the trusted launcher's fixed inherited slot before libmpv opens any FDs.
pub(crate) fn inherited_video() -> io::Result<Option<File>> {
    let path = format!("/proc/self/fd/{}", protocol::VIDEO_FD);
    let descriptor = match open(
        path,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    ) {
        Ok(descriptor) => descriptor,
        Err(Errno::NOENT) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let file = File::from(descriptor);
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected a regular video file.",
        ));
    }
    Ok(Some(file))
}
