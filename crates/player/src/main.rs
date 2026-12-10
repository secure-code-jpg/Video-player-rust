#![deny(unsafe_code)]

mod confinement;
#[cfg(feature = "native-mpv")]
mod mpv;
#[cfg(feature = "native-mpv")]
mod window;

use std::io;

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    confinement::restrict_file_writes()?;
    #[cfg(feature = "native-mpv")]
    return window::run(&control, mpv::inherited_video()?);
    #[cfg(not(feature = "native-mpv"))]
    protocol::send_control(&control, protocol::Message::Ready, None)
}
