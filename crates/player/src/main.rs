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
    {
        if let Some(media) = mpv::Mpv::inherited_video()? {
            let mut mpv = mpv::Mpv::new()?;
            mpv.load(media)?;
            protocol::send_control(&control, protocol::Message::Ready, None)?;
            mpv.run(control)
        } else {
            window::run(&control)
        }
    }
    #[cfg(not(feature = "native-mpv"))]
    protocol::send_control(&control, protocol::Message::Ready, None)
}
