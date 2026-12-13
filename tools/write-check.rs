#![forbid(unsafe_code)]
#[path = "../crates/player/src/confinement.rs"]
mod confinement;

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read};

fn main() -> io::Result<()> {
    // All paths here refer to disposable fixtures in the private CI session.
    let reopen = || OpenOptions::new().write(true).open("/proc/self/fd/0");
    let scratch = "/tmp/plain-video-write-control";
    File::create_new(scratch)?;
    drop(reopen()?);
    confinement::restrict_file_writes()?;
    let mut tag = [0; 7];
    io::stdin().read_exact(&mut tag)?;
    assert_eq!(&tag, b"fixture");
    for attempt in [
        reopen(),
        File::create(scratch),
        File::create_new("/tmp/plain-video-other"),
    ] {
        assert!(matches!(attempt, Err(e) if e.kind() == ErrorKind::PermissionDenied));
    }
    assert_eq!(
        std::fs::remove_file(scratch).err().map(|e| e.kind()),
        Some(ErrorKind::PermissionDenied)
    );
    OpenOptions::new().write(true).open("/dev/null")?;
    println!("PASS policy fixture read, write reopen, truncate, create and delete");
    Ok(())
}
