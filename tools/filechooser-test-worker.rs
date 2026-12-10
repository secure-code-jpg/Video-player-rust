//! Worker fixture for the installed descriptor forwarding test.
#![deny(unsafe_code)]

mod confinement;
mod mpv;
mod window;

use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    time::{Duration, Instant},
};

use protocol::{Incoming, Message, Sender};

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    confinement::restrict_file_writes()?;
    let media = mpv::inherited_video()?;
    if let Some(media) = media
        && media.metadata()?.len() > 64
    {
        window::run(&control, Some(media))?;
        eprintln!("VIDEO_PLAYER_WINDOWED_PLAYBACK");
        return Ok(());
    }
    protocol::send_control(&control, Message::Ready, None)?;
    let descriptor_path = format!("/proc/self/fd/{}", protocol::VIDEO_FD);
    match File::open(&descriptor_path) {
        Ok(mut video) => {
            let mut selected = String::new();
            video.read_to_string(&mut selected)?;
            match selected.as_str() {
                "selected descriptor\n" => eprintln!("VIDEO_PLAYER_SELECTED_DESCRIPTOR"),
                "wayland window fixture\n" => {
                    let (launcher, worker) = protocol::control_socket_pair()?;
                    protocol::send_control(&launcher, Message::Shutdown, None)?;
                    window::run(&worker, None)?;
                    assert!(matches!(
                        protocol::receive_control(&launcher, Sender::Worker)?,
                        Some(Incoming::Control(Message::Ready))
                    ));
                    eprintln!("VIDEO_PLAYER_WAYLAND_GLOW");
                }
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
            let (launcher, worker) = protocol::control_socket_pair()?;
            protocol::send_control(&launcher, Message::Shutdown, None)?;
            assert!(matches!(
                protocol::receive_control(&worker, Sender::Launcher)?,
                Some(Incoming::Control(Message::Shutdown))
            ));
            eprintln!("VIDEO_PLAYER_EVENT_LOOP_SHUTDOWN");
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
