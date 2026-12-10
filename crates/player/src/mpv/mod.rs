//! Initializes libmpv with the worker's fixed startup options.

mod ffi;

pub(crate) use ffi::{GlResolver, WindowContext};

use std::{
    ffi::CString,
    ffi::c_void,
    fs::File,
    io,
    os::fd::{AsFd, AsRawFd},
    ptr::NonNull,
};

use protocol::{Incoming, Message, Sender};
use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::{Mode, OFlags, open},
    io::Errno,
};

pub(crate) struct Mpv {
    // The client must stop using the descriptor before Rust closes it.
    client: ffi::Client,
    media: Option<File>,
}

impl Mpv {
    pub(crate) fn new() -> io::Result<Self> {
        Self::with_output(false)
    }

    pub(crate) fn open_window_context(
        display: NonNull<c_void>,
        resolve: &GlResolver,
    ) -> io::Result<WindowContext> {
        WindowContext::new(Self::with_output(true)?.client, display, resolve)
    }

    fn with_output(windowed: bool) -> io::Result<Self> {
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
            (c"vo", if windowed { c"libmpv" } else { c"null" }),
            (c"ao", if windowed { c"pulse" } else { c"null" }),
            (c"hwdec", if windowed { c"vaapi" } else { c"no" }),
        ] {
            client.set_startup_option(name, value)?;
        }
        client.initialize()?;
        Ok(Self {
            client,
            media: None,
        })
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

    pub(crate) fn load(&mut self, media: File) -> io::Result<()> {
        if self.media.is_some() {
            return Err(io::Error::other("The worker already has a video."));
        }
        let uri = CString::new(format!("fd://{}", media.as_raw_fd())).map_err(io::Error::other)?;
        self.media = Some(media);
        self.client.load(&uri)
    }

    /// Wait for launcher shutdown or native events without a polling timer.
    pub(crate) fn run(mut self, control: impl AsFd) -> io::Result<()> {
        loop {
            let mut descriptors = [
                PollFd::new(&control, PollFlags::IN),
                PollFd::new(self.client.wakeup(), PollFlags::IN),
            ];
            match poll(&mut descriptors, None) {
                Ok(_) => {}
                Err(Errno::INTR) => continue,
                Err(error) => return Err(error.into()),
            }
            let control_events = descriptors[0].revents();
            let native_events = descriptors[1].revents();
            if control_events.intersects(PollFlags::ERR | PollFlags::NVAL)
                || native_events.intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL)
            {
                return Err(io::Error::other("The worker event source failed."));
            }
            if control_events.intersects(PollFlags::IN | PollFlags::HUP) {
                match protocol::receive_control(&control, Sender::Launcher)? {
                    None | Some(Incoming::Control(Message::Shutdown)) => {
                        if !self.client.idle()? {
                            self.client.stop()?;
                        }
                        return Ok(());
                    }
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Unexpected launcher message.",
                        ));
                    }
                }
            }
            if native_events.contains(PollFlags::IN) {
                let mut counter = [0; size_of::<u64>()];
                match rustix::io::read(self.client.wakeup(), &mut counter) {
                    Ok(_) | Err(Errno::AGAIN | Errno::INTR) => {}
                    Err(error) => return Err(error.into()),
                }
                loop {
                    match self.client.next_event()? {
                        ffi::Event::Empty => break,
                        ffi::Event::Shutdown | ffi::Event::EndOfFile => {
                            protocol::send_control(&control, Message::Closing, None)?;
                            return Ok(());
                        }
                        ffi::Event::Other => {}
                    }
                }
            }
        }
    }
}
