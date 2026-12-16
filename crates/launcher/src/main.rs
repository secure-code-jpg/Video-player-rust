#![forbid(unsafe_code)]

mod sandbox;

use std::{path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    // The desktop entry uses %f, so each selected video gets its own launcher.
    let mut args = std::env::args_os().skip(1);
    let video = args.next().map(PathBuf::from);
    if args.next().is_some() || video.as_ref().is_some_and(|path| !path.is_absolute()) {
        eprintln!("Expected one absolute local video path per window.");
        return ExitCode::FAILURE;
    }
    match zbus::block_on(sandbox::run(video.as_deref())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
