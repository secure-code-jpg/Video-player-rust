//! Private transport shared by the launcher and player.
#![forbid(unsafe_code)]

mod message;
mod transport;

pub use message::{DecodeError, Message, SelectionError};
pub use transport::{Incoming, Sender, receive_control, send_control};

use std::{
    io,
    os::fd::{AsFd, OwnedFd},
    time::Duration,
};

use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair, sockopt};

const CONTROL_IO_TIMEOUT: Duration = Duration::from_secs(2);

/// Maximum size of a control packet, including its protocol header.
pub(crate) const MAX_PACKET_BYTES: usize = 1024;

/// The only inherited descriptor used for worker IPC.
pub const CONTROL_FD: u32 = 0;

/// Create connected, unnamed Unix sockets that preserve packet boundaries.
pub fn control_socket_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let (launcher, worker) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )?;
    for endpoint in [&launcher, &worker] {
        sockopt::set_socket_timeout(endpoint, sockopt::Timeout::Recv, Some(CONTROL_IO_TIMEOUT))?;
        sockopt::set_socket_timeout(endpoint, sockopt::Timeout::Send, Some(CONTROL_IO_TIMEOUT))?;
    }
    Ok((launcher, worker))
}

/// Check that the inherited worker endpoint uses the expected transport.
pub fn validate_control_socket(socket: impl AsFd) -> io::Result<()> {
    let descriptor = socket.as_fd();
    if sockopt::socket_domain(descriptor)? != AddressFamily::UNIX
        || sockopt::socket_type(descriptor)? != SocketType::SEQPACKET
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a Unix sequenced-packet control socket.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{fs::File, io::Read, io::Write};

    use super::*;
    use rustix::io::{FdFlags, fcntl_getfd};

    #[test]
    fn endpoints_preserve_packets_and_report_peer_close() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        for socket in [&launcher, &worker] {
            validate_control_socket(socket)?;
            assert!(fcntl_getfd(socket)?.contains(FdFlags::CLOEXEC));
            for direction in [sockopt::Timeout::Recv, sockopt::Timeout::Send] {
                assert_eq!(
                    sockopt::socket_timeout(socket, direction)?,
                    Some(CONTROL_IO_TIMEOUT)
                );
            }
        }

        let mut launcher = File::from(launcher);
        let mut worker = File::from(worker);
        launcher.write_all(b"a")?;
        launcher.write_all(b"bc")?;
        drop(launcher);

        let mut packet = [0; 8];
        assert_eq!(worker.read(&mut packet)?, 1);
        assert_eq!(packet[0], b'a');
        assert_eq!(worker.read(&mut packet)?, 2);
        assert_eq!(&packet[..2], b"bc");
        assert_eq!(worker.read(&mut packet)?, 0);
        Ok(())
    }

    #[test]
    fn stream_socket_is_not_a_control_endpoint() -> io::Result<()> {
        let (wrong_socket, _peer) = std::os::unix::net::UnixStream::pair()?;
        let error = validate_control_socket(wrong_socket).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        Ok(())
    }
}

/// Maximum size of a user-selected external subtitle file.
pub const MAX_SUBTITLE_BYTES: u64 = 16 * 1024 * 1024;
