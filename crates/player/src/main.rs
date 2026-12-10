#![forbid(unsafe_code)]

mod confinement;

use std::io;

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    confinement::restrict_file_writes()?;
    protocol::send_control(&control, protocol::Message::Ready, None)
}
