//! Initializes libmpv with the worker's fixed startup options.

mod ffi;

use std::io;

pub(crate) struct Mpv {
    _client: ffi::Client,
}

impl Mpv {
    pub(crate) fn new() -> io::Result<Self> {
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
        ] {
            client.set_startup_option(name, value)?;
        }
        client.initialize()?;
        Ok(Self { _client: client })
    }
}
