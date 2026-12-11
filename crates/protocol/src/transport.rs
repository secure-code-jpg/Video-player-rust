//! Control packet and descriptor transport over the private sequenced-packet socket.

use std::{
    io::{self, IoSlice, IoSliceMut},
    mem::MaybeUninit,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
};

use rustix::{
    fs::{FileType, OFlags, fcntl_getfl, fstat},
    net::{
        RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, SendAncillaryBuffer,
        SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
    },
};

use crate::{MAX_PACKET_BYTES, Message};

/// The endpoint expected to have sent a packet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sender {
    Launcher,
    Worker,
}

/// A validated control message or an owned, read-only regular media descriptor.
#[derive(Debug)]
pub enum Incoming {
    Control(Message),
    Video(OwnedFd),
    Subtitle(OwnedFd),
    Audio(OwnedFd),
}

/// Send exactly one control packet, optionally with its media descriptor.
/// A full socket queue reaches its configured deadline and returns `WouldBlock`.
pub fn send_control(
    socket: impl AsFd,
    message: Message,
    descriptor: Option<BorrowedFd<'_>>,
) -> io::Result<()> {
    if matches!(
        &message,
        Message::VideoDescriptor | Message::SubtitleDescriptor | Message::AudioDescriptor
    ) != descriptor.is_some()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The packet and descriptor do not match.",
        ));
    }
    let mut payload = [0; MAX_PACKET_BYTES];
    let packet = message.encode(&mut payload);
    let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = SendAncillaryBuffer::new(&mut storage);
    let descriptors = descriptor.map(|descriptor| [descriptor]);
    if let Some(descriptors) = &descriptors
        && !ancillary.push(SendAncillaryMessage::ScmRights(descriptors))
    {
        return Err(io::Error::other("Could not encode the control descriptor."));
    }

    let written = sendmsg(
        socket,
        &[IoSlice::new(packet)],
        &mut ancillary,
        SendFlags::NOSIGNAL,
    )?;
    if written != packet.len() {
        return Err(io::Error::new(
            io::ErrorKind::WriteZero,
            "Incomplete control packet write.",
        ));
    }
    Ok(())
}

/// Receive one authorized packet. A peer closing the socket returns `None`.
/// A configured receive deadline without a packet returns `WouldBlock`.
pub fn receive_control(socket: impl AsFd, sender: Sender) -> io::Result<Option<Incoming>> {
    let mut payload = [0; MAX_PACKET_BYTES];
    let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut storage);
    let result = recvmsg(
        socket,
        &mut [IoSliceMut::new(&mut payload)],
        &mut ancillary,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    if result
        .flags
        .intersects(ReturnFlags::TRUNC | ReturnFlags::CTRUNC)
    {
        return Err(invalid_data("Truncated control packet or descriptors."));
    }

    let mut descriptor = None;
    for message in ancillary.drain() {
        let RecvAncillaryMessage::ScmRights(mut rights) = message else {
            return Err(invalid_data("Unexpected ancillary data."));
        };
        let candidate = rights
            .next()
            .ok_or_else(|| invalid_data("Empty descriptor message."))?;
        if descriptor.is_some() || rights.next().is_some() {
            return Err(invalid_data("Unexpected number of descriptors."));
        }
        descriptor = Some(candidate);
    }

    if result.bytes == 0 && descriptor.is_none() {
        return Ok(None);
    }
    let packet = payload
        .get(..result.bytes)
        .ok_or_else(|| invalid_data("Oversized control packet."))?;
    let message = Message::decode(packet)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

    let expected_sender = match &message {
        Message::Ready
        | Message::RequestOpenVideo
        | Message::RequestOpenSubtitle
        | Message::RequestOpenAudio
        | Message::Closing
        | Message::WorkerError(_) => Sender::Worker,
        Message::SelectionCancelled
        | Message::VideoDescriptor
        | Message::SubtitleDescriptor
        | Message::AudioDescriptor
        | Message::SelectionFailed(_)
        | Message::Shutdown => Sender::Launcher,
    };
    if sender != expected_sender {
        return Err(invalid_data("Unexpected control message direction."));
    }

    match (message, descriptor) {
        (Message::VideoDescriptor, Some(descriptor)) => {
            validate_media_descriptor(&descriptor)?;
            Ok(Some(Incoming::Video(descriptor)))
        }
        (Message::AudioDescriptor, Some(descriptor)) => {
            validate_media_descriptor(&descriptor)?;
            Ok(Some(Incoming::Audio(descriptor)))
        }
        (Message::SubtitleDescriptor, Some(descriptor)) => {
            let size = validate_media_descriptor(&descriptor)?;
            if size > crate::MAX_SUBTITLE_BYTES {
                return Err(invalid_data("External subtitle exceeds 16 MiB."));
            }
            Ok(Some(Incoming::Subtitle(descriptor)))
        }
        (
            Message::VideoDescriptor | Message::SubtitleDescriptor | Message::AudioDescriptor,
            None,
        )
        | (_, Some(_)) => Err(invalid_data(
            "The control packet and descriptor do not match.",
        )),
        (message, None) => Ok(Some(Incoming::Control(message))),
    }
}

fn validate_media_descriptor(descriptor: &OwnedFd) -> io::Result<u64> {
    let metadata = fstat(descriptor)?;
    let flags = fcntl_getfl(descriptor)?;
    if FileType::from_raw_mode(metadata.st_mode) != FileType::RegularFile
        || flags & OFlags::ACCMODE != OFlags::RDONLY
        || flags.contains(OFlags::PATH)
    {
        return Err(invalid_data("Expected a readable, read-only regular file."));
    }
    u64::try_from(metadata.st_size).map_err(|_| invalid_data("Invalid media file size."))
}

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use std::{fs::File, io::Read, os::fd::AsRawFd};

    use rustix::{
        fs::{MemfdFlags, memfd_create},
        io::{FdFlags, fcntl_getfd},
    };

    use super::*;
    use crate::control_socket_pair;

    #[test]
    fn read_only_regular_descriptor_is_delivered_close_on_exec() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        for message in [Message::AudioDescriptor, Message::SubtitleDescriptor] {
            let source = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))?;
            send_control(&launcher, message.clone(), Some(source.as_fd()))?;
            let descriptor = match (message, receive_control(&worker, Sender::Launcher)?) {
                (Message::AudioDescriptor, Some(Incoming::Audio(descriptor)))
                | (Message::SubtitleDescriptor, Some(Incoming::Subtitle(descriptor))) => descriptor,
                _ => panic!("expected the matching media descriptor"),
            };
            assert!(fcntl_getfd(&descriptor)?.contains(FdFlags::CLOEXEC));
            let mut contents = String::new();
            File::from(descriptor).read_to_string(&mut contents)?;
            assert!(contents.starts_with("[package]"));
        }
        Ok(())
    }

    #[test]
    fn enforces_subtitle_size_limit_without_restricting_videos() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        let storage = File::from(memfd_create("subtitle-size-test", MemfdFlags::CLOEXEC)?);
        let read_only = File::open(format!("/proc/self/fd/{}", storage.as_fd().as_raw_fd()))?;
        storage.set_len(crate::MAX_SUBTITLE_BYTES)?;
        send_control(
            &launcher,
            Message::SubtitleDescriptor,
            Some(read_only.as_fd()),
        )?;
        assert!(matches!(
            receive_control(&worker, Sender::Launcher)?,
            Some(Incoming::Subtitle(_))
        ));
        storage.set_len(crate::MAX_SUBTITLE_BYTES + 1)?;
        send_control(
            &launcher,
            Message::SubtitleDescriptor,
            Some(read_only.as_fd()),
        )?;
        assert_eq!(
            receive_control(&worker, Sender::Launcher)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        send_control(&launcher, Message::VideoDescriptor, Some(read_only.as_fd()))?;
        assert!(matches!(
            receive_control(&worker, Sender::Launcher)?,
            Some(Incoming::Video(_))
        ));
        Ok(())
    }

    #[test]
    fn video_descriptor_is_delivered_to_the_worker() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        let source = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))?;
        send_control(&launcher, Message::VideoDescriptor, Some(source.as_fd()))?;
        let incoming = receive_control(&worker, Sender::Launcher)?;
        let Some(Incoming::Video(descriptor)) = incoming else {
            panic!("expected a video descriptor");
        };
        assert!(fstat(&descriptor)?.st_size > 0);
        Ok(())
    }

    #[test]
    fn worker_error_is_delivered_to_the_launcher() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        let detail = "libmpv could not initialize the VA-API device.";
        send_control(&worker, Message::WorkerError(detail.to_owned()), None)?;
        assert!(matches!(
            receive_control(&launcher, Sender::Worker)?,
            Some(Incoming::Control(Message::WorkerError(message))) if message == detail
        ));
        Ok(())
    }

    #[test]
    fn rejects_writable_files_and_nonfiles() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        let writable = memfd_create("control-test", MemfdFlags::CLOEXEC)?;
        let directory = File::open(env!("CARGO_MANIFEST_DIR"))?;
        for message in [Message::AudioDescriptor, Message::SubtitleDescriptor] {
            for descriptor in [writable.as_fd(), directory.as_fd()] {
                send_control(&launcher, message.clone(), Some(descriptor))?;
                let error = receive_control(&worker, Sender::Launcher).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            }
        }
        Ok(())
    }

    #[test]
    fn rejects_wrong_direction_and_descriptors_on_control_messages() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        send_control(&worker, Message::Shutdown, None)?;
        assert_eq!(
            receive_control(&launcher, Sender::Worker)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );

        let source = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))?;
        let mut bytes = [0; MAX_PACKET_BYTES];
        let packet = Message::Ready.encode(&mut bytes);
        let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = SendAncillaryBuffer::new(&mut storage);
        let descriptors = [source.as_fd()];
        assert!(ancillary.push(SendAncillaryMessage::ScmRights(&descriptors)));
        sendmsg(
            worker,
            &[IoSlice::new(packet)],
            &mut ancillary,
            SendFlags::NOSIGNAL,
        )?;
        assert_eq!(
            receive_control(launcher, Sender::Worker)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        Ok(())
    }

    #[test]
    fn idle_receive_times_out_and_peer_close_is_observable() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        rustix::net::sockopt::set_socket_timeout(
            &launcher,
            rustix::net::sockopt::Timeout::Recv,
            Some(std::time::Duration::from_millis(25)),
        )?;
        let error = receive_control(&launcher, Sender::Worker).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        drop(worker);
        assert!(receive_control(&launcher, Sender::Worker)?.is_none());
        assert_eq!(
            send_control(&launcher, Message::Shutdown, None)
                .unwrap_err()
                .kind(),
            io::ErrorKind::BrokenPipe
        );
        Ok(())
    }

    #[test]
    fn rejects_multiple_descriptors_and_truncated_packets() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        let source = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))?;
        let descriptors = [source.as_fd(); 3];
        let mut bytes = [0; MAX_PACKET_BYTES];
        let packet = Message::SubtitleDescriptor.encode(&mut bytes);
        let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(3))];
        let mut ancillary = SendAncillaryBuffer::new(&mut storage);
        assert!(ancillary.push(SendAncillaryMessage::ScmRights(&descriptors)));
        sendmsg(
            &launcher,
            &[IoSlice::new(packet)],
            &mut ancillary,
            SendFlags::NOSIGNAL,
        )?;
        assert_eq!(
            receive_control(&worker, Sender::Launcher)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );

        let payload = [1; MAX_PACKET_BYTES + 1];
        sendmsg(
            launcher,
            &[IoSlice::new(&payload)],
            &mut SendAncillaryBuffer::default(),
            SendFlags::NOSIGNAL,
        )?;
        assert_eq!(
            receive_control(worker, Sender::Launcher)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        Ok(())
    }

    #[test]
    fn repeated_file_requests_keep_their_packet_boundaries() -> io::Result<()> {
        let (launcher, worker) = control_socket_pair()?;
        for request in [
            Message::RequestOpenVideo,
            Message::RequestOpenVideo,
            Message::RequestOpenSubtitle,
        ] {
            send_control(&worker, request, None)?;
        }
        drop(worker);

        for expected in [
            Message::RequestOpenVideo,
            Message::RequestOpenVideo,
            Message::RequestOpenSubtitle,
        ] {
            assert!(matches!(
                receive_control(&launcher, Sender::Worker)?,
                Some(Incoming::Control(message)) if message == expected
            ));
        }
        assert!(receive_control(launcher, Sender::Worker)?.is_none());
        Ok(())
    }

    #[test]
    fn full_send_queue_returns_after_the_socket_deadline() -> io::Result<()> {
        use rustix::{io::Errno, net::sockopt};
        use std::time::Duration;

        let (launcher, _worker) = control_socket_pair()?;
        sockopt::set_socket_send_buffer_size(&launcher, 1024)?;
        sockopt::set_socket_timeout(
            &launcher,
            sockopt::Timeout::Send,
            Some(Duration::from_millis(25)),
        )?;

        let payload = [0; MAX_PACKET_BYTES];
        let mut full = false;
        for _ in 0..256 {
            match sendmsg(
                &launcher,
                &[IoSlice::new(&payload)],
                &mut SendAncillaryBuffer::default(),
                SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
            ) {
                Ok(_) => {}
                Err(Errno::AGAIN) => {
                    full = true;
                    break;
                }
                Err(error) => return Err(error.into()),
            }
        }
        assert!(full);
        assert_eq!(
            send_control(&launcher, Message::Shutdown, None)
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        Ok(())
    }
}
