#![forbid(unsafe_code)]

mod sandbox;

use std::process::ExitCode;

fn main() -> ExitCode {
    match zbus::block_on(sandbox::check_portal()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
