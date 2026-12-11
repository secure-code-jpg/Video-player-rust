//! Fixed libmpv playback settings for the sandboxed worker.

mod ffi;

pub(crate) use ffi::{Action, Decoder, Event, GlResolver, SubtitleTrack, Wakeup, WindowContext};

use std::{ffi::c_void, io, ptr::NonNull};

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
        (c"sub-font-provider", c"fontconfig"),
        (c"sub-fonts-dir", c"/app/share/video-player/subtitle-fonts"),
        (c"sid", c"no"),
        (c"secondary-sid", c"no"),
        (c"sub-auto", c"no"),
        (c"sub-demuxer", c"lavf"),
        (c"audio-pitch-correction", c"yes"),
        (c"input-default-bindings", c"no"),
        (c"input-vo-keyboard", c"no"),
        (c"save-position-on-quit", c"no"),
        (c"cache-on-disk", c"no"),
        (c"demuxer-max-bytes", c"32MiB"),
        (c"demuxer-max-back-bytes", c"8MiB"),
        (c"demuxer", c"lavf"),
        (
            c"demuxer-lavf-o",
            c"format_whitelist=[mov,matroska,ass,srt]",
        ),
        (c"vd", c"h264,hevc,libdav1d,av1"),
        (c"ad", c"aac,mp3,mp3float,opus,flac,ac3"),
        (c"vo", c"libmpv"),
        // A bilinear chroma sample avoids libmpv's full-resolution chroma pass.
        (c"cscale", c"bilinear"),
        (c"ao", c"pulse"),
        (c"volume-max", c"100"),
        (c"hwdec", c"vaapi"),
    ] {
        client.set_startup_option(name, value)?;
    }
    client.initialize()?;
    WindowContext::new(client, display, resolve)
}
