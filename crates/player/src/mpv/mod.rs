//! Initializes libmpv with the worker's fixed startup options.

mod ffi;

use std::{io, os::fd::AsFd};

use protocol::{Incoming, Message, Sender};
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
};

pub(crate) struct Mpv {
    client: ffi::Client,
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
        Ok(Self { client })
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
                        ffi::Event::Shutdown => {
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
