#![forbid(unsafe_code)]

use std::{
    env, fs, io,
    net::{SocketAddr, TcpStream},
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr as UnixAddress, UnixStream},
    },
    path::PathBuf,
    time::Duration,
};

fn main() -> io::Result<()> {
    let selected = fs::read("/proc/self/fd/9")?;
    let hold = selected == b"selected descriptor\nhold\n";
    let graceful = selected == b"selected descriptor\ngraceful\n";
    let ignore_control = selected == b"selected descriptor\nignore-control\n";
    assert!(
        hold || graceful || ignore_control || selected == b"selected descriptor\n",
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
    if let Ok(addresses) = env::var("DBUS_SESSION_BUS_ADDRESS") {
        for address in addresses.split(';') {
            assert!(check_bus_socket(address)?.is_err(), "the child reached its session bus");
        }
    }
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
    protocol::validate_control_socket(io::stdin())?;
    if graceful {
        let mut message = [0];
        assert_eq!(io::Read::read(&mut io::stdin(), &mut message)?, 0);
        eprintln!("VIDEO_PLAYER_WORKER_CONTROL_EOF");
        return Ok(());
    }
    if ignore_control {
        std::thread::sleep(Duration::from_secs(60));
        return Err(io::Error::other("the worker survived forced termination"));
    }
    if hold {
        eprintln!("VIDEO_PLAYER_WORKER_READY");
        std::thread::sleep(Duration::from_secs(60));
        return Err(io::Error::other("the worker outlived its launcher"));
    }
    Ok(())
}

fn check_bus_socket(address: &str) -> io::Result<io::Result<UnixStream>> {
    let endpoint = address.split(',').next().unwrap_or_default();
    if endpoint.contains('%') {
        return Err(io::Error::other("unexpected escaped runner bus address"));
    }
    if let Some(path) = endpoint.strip_prefix("unix:path=") {
        return Ok(UnixStream::connect(path));
    }
    if let Some(name) = endpoint.strip_prefix("unix:abstract=") {
        let address = UnixAddress::from_abstract_name(name.as_bytes())?;
        return Ok(UnixStream::connect_addr(&address));
    }
    Err(io::Error::other("unexpected runner bus address transport"))
}
