//! Worker fixture for the installed descriptor forwarding test.
#![deny(unsafe_code)]

mod confinement;
mod mpv;
mod window;

use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
};

use protocol::{Incoming, Message, Sender};

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    confinement::restrict_file_writes()?;
    let media = mpv::Mpv::inherited_video()?;
    drop(mpv::Mpv::new()?);
    let mut mpv = mpv::Mpv::new()?;
    protocol::send_control(&control, Message::Ready, None)?;
    if let Some(media) = media
        && media.metadata()?.len() > 64
    {
        mpv.load(media)?;
        mpv.run(&control)?;
        eprintln!("VIDEO_PLAYER_DESCRIPTOR_PLAYBACK");
        return Ok(());
    }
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
                    window::run(&worker)?;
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
            mpv.run(worker)?;
            eprintln!("VIDEO_PLAYER_EVENT_LOOP_SHUTDOWN");
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            protocol::send_control(&control, Message::RequestOpenVideo, None)?;
            mpv.run(&control)
        }
        Err(error) => Err(error),
    }
}
