//! Worker fixture for the installed descriptor forwarding test.
#![deny(unsafe_code)]

mod confinement;
mod mpv;

use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    time::{Duration, Instant},
};

use protocol::{Message, Sender};

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    confinement::restrict_file_writes()?;
    drop(mpv::Mpv::new()?);
    let _mpv = mpv::Mpv::new()?;
    protocol::send_control(&control, Message::Ready, None)?;
    let descriptor_path = format!("/proc/self/fd/{}", protocol::VIDEO_FD);
    match File::open(&descriptor_path) {
        Ok(mut video) => {
            let mut selected = String::new();
            video.read_to_string(&mut selected)?;
            match selected.as_str() {
                "selected descriptor\n" => eprintln!("VIDEO_PLAYER_SELECTED_DESCRIPTOR"),
                "write isolation fixture\n" => {
                    let result = OpenOptions::new().write(true).open(&descriptor_path);
                    assert!(
                        result.is_err_and(|error| {
                            matches!(
                                error.kind(),
                                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
                            )
                        }),
                        "The isolated worker must be denied writable access to the fixture"
                    );
                    eprintln!("VIDEO_PLAYER_WRITE_ISOLATION");
                }
                _ => return Err(io::Error::other("Unexpected descriptor contents")),
            }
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
