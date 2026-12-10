#![deny(unsafe_code)]

mod confinement;
#[cfg(feature = "native-mpv")]
mod mpv;

use std::io;

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    confinement::restrict_file_writes()?;
    #[cfg(feature = "native-mpv")]
    let mpv = mpv::Mpv::new()?;
    protocol::send_control(&control, protocol::Message::Ready, None)?;
    #[cfg(feature = "native-mpv")]
    mpv.run(control)?;
    Ok(())
}
