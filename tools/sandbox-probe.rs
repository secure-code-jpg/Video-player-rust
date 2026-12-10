#![forbid(unsafe_code)]

use std::{
    env, fs, io,
    net::{SocketAddr, TcpStream},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

fn main() -> io::Result<()> {
    assert_eq!(
        fs::read("/proc/self/fd/9")?,
        b"selected descriptor\n",
        "the explicitly forwarded descriptor was not readable",
    );
    assert!(
        !PathBuf::from("/tmp/video-player-private-sentinel").exists(),
        "the child could see the parent sandbox's private file",
    );
    assert!(
        env::var_os("VIDEO_PLAYER_PRIVATE_SENTINEL").is_none(),
        "an arbitrary launcher variable reached the worker",
    );
    assert!(
        env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none(),
        "the child received a session bus address",
    );
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR").expect("worker runtime directory");
    let display = env::var_os("WAYLAND_DISPLAY").expect("worker Wayland display");
    UnixStream::connect(PathBuf::from(&runtime_dir).join(display))?;
    assert!(
        UnixStream::connect(PathBuf::from(runtime_dir).join("bus")).is_err(),
        "the child could reach the session bus socket",
    );
    let host_listener = SocketAddr::from(([127, 0, 0, 1], 47852));
    assert!(
        TcpStream::connect_timeout(&host_listener, Duration::from_secs(1)).is_err(),
        "the child could connect to the parent network namespace",
    );
    Ok(())
}
