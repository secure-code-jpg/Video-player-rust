//! Worker fixture for the installed descriptor forwarding test.
#![forbid(unsafe_code)]

use std::{
    fs::File,
    io::{self, Read},
    time::{Duration, Instant},
};

use protocol::{Message, Sender};

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    protocol::send_control(&control, Message::Ready, None)?;
    match File::open(format!("/proc/self/fd/{}", protocol::VIDEO_FD)) {
        Ok(mut video) => {
            let mut selected = String::new();
            video.read_to_string(&mut selected)?;
            assert_eq!(selected, "selected descriptor\n");
            eprintln!("VIDEO_PLAYER_SELECTED_DESCRIPTOR");
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            protocol::send_control(&control, Message::RequestOpenVideo, None)?;
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                match protocol::receive_control(&control, Sender::Launcher) {
                    Ok(None) => return Ok(()),
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock
                            && Instant::now() < deadline => {}
                    other => {
                        return Err(io::Error::other(format!(
                            "Unexpected selection reply: {other:?}"
                        )));
                    }
                }
            }
        }
        Err(error) => Err(error),
    }
}
