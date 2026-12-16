//! Fixed libmpv playback settings for the sandboxed worker.

mod ffi;
mod tracks;

pub(crate) use ffi::{Action, Decoder, Event, GlResolver, PlaybackNotice, Wakeup, WindowContext};
pub(crate) use tracks::{MediaTrack, Selection, TrackKind, TrackList};

use std::{
    ffi::{CStr, c_void},
    io,
    ptr::NonNull,
    sync::Arc,
};

// Keep decoder checks disjoint from menu request IDs, even across replacements.
const VIDEO_QUERY_BASE: u64 = 1 << 63;
const MAX_EXTERNAL_TRACKS_PER_KIND: usize = 4;
const PRIMARY_FORMATS: &CStr = c"format_whitelist=[mov,matroska]";
const AUDIO_FORMATS: &CStr = c"format_whitelist=[mov,aac,mp3,flac]";
const SUBTITLE_FORMATS: &CStr = c"format_whitelist=[ass,srt]";
const VIDEO_DECODERS: &CStr = c"h264,hevc,libdav1d,av1";
const AUDIO_DECODERS: &CStr = c"aac,mp3,mp3float,opus,flac,ac3";

pub(crate) fn open_window_context(
    display: NonNull<c_void>,
    resolve: Arc<GlResolver>,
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
        (c"audio-demuxer", c"lavf"),
        (c"audio-pitch-correction", c"yes"),
        (c"input-default-bindings", c"no"),
        (c"input-vo-keyboard", c"no"),
        (c"resume-playback", c"no"),
        (c"save-position-on-quit", c"no"),
        (c"cache-on-disk", c"no"),
        (c"demuxer-max-bytes", c"32MiB"),
        (c"demuxer-max-back-bytes", c"8MiB"),
        (c"demuxer", c"lavf"),
        (c"demuxer-lavf-o", PRIMARY_FORMATS),
        (c"audio-display", c"no"),
        (c"vd", VIDEO_DECODERS),
        (c"ad", AUDIO_DECODERS),
        (c"vo", c"libmpv"),
        // A bilinear chroma sample avoids libmpv's full-resolution chroma pass.
        (c"cscale", c"bilinear"),
        (c"ao", c"pulse"),
        (c"volume-max", c"100"),
        // The reused client keeps these across file loads for this session.
        (c"volume", c"100"),
        (c"mute", c"no"),
        (c"speed", c"1"),
        (c"osd-level", c"1"),
        (c"osd-duration", c"1200"),
        (c"osd-align-x", c"center"),
        (c"hwdec", c"vaapi"),
    ] {
        client.set_startup_option(name, value)?;
    }
    client.initialize()?;
    WindowContext::new(client, display, resolve)
}
