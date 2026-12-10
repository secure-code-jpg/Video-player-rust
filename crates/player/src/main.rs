#![forbid(unsafe_code)]

use std::io;

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    protocol::send_control(&control, protocol::Message::Ready, None)
}
