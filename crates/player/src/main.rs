#![forbid(unsafe_code)]

use std::io;

fn main() -> io::Result<()> {
    protocol::validate_control_socket(io::stdin())
}
