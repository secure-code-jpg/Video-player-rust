#![deny(unsafe_code)]

mod confinement;
mod mpv;
mod process_limits;
mod window;

use std::{io, os::fd::AsFd};

fn main() -> io::Result<()> {
    let control = io::stdin();
    protocol::validate_control_socket(&control)?;
    if let Err(error) = run(&control) {
        let _ = protocol::send_control(
            &control,
            protocol::Message::WorkerError(error.to_string()),
            None,
        );
        return Err(error);
    }
    Ok(())
}

fn run(control: &impl AsFd) -> io::Result<()> {
    confinement::restrict_file_writes()?;
    process_limits::limit_private_memory()?;
    window::run(control)
}
