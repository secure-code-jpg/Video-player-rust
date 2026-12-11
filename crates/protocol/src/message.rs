//! Versioned control messages. Media bytes are never carried in a packet.

use std::{error::Error, fmt};

const VERSION: u8 = 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Message {
    Ready,
    RequestOpenVideo,
    RequestOpenSubtitle,
    RequestOpenAudio,
    SelectionCancelled,
    SubtitleDescriptor,
    AudioDescriptor,
    SelectionFailed(SelectionError),
    Shutdown,
    Closing,
    WorkerError(String),
    VideoDescriptor,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionError {
    PortalUnavailable,
    InvalidSelection,
    FileUnavailable,
}

impl fmt::Display for SelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::PortalUnavailable => "The file chooser is unavailable.",
            Self::InvalidSelection => "Choose a valid local file.",
            Self::FileUnavailable => "The selected file could not be opened.",
        })
    }
}

impl Error for SelectionError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DecodeError {
    InvalidLength,
    UnsupportedVersion(u8),
    UnknownOpcode(u8),
    InvalidSelectionError(u8),
    InvalidUtf8,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength => formatter.write_str("Invalid control packet length."),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "Unsupported control protocol version {version}.")
            }
            Self::UnknownOpcode(opcode) => write!(formatter, "Unknown control opcode {opcode}."),
            Self::InvalidSelectionError(code) => {
                write!(formatter, "Unknown selection error {code}.")
            }
            Self::InvalidUtf8 => formatter.write_str("Worker error is not valid UTF-8."),
        }
    }
}

impl Error for DecodeError {}

impl Message {
    /// Encode a message into a caller-owned buffer.
    pub(crate) fn encode<'buffer>(
        &self,
        buffer: &'buffer mut [u8; crate::MAX_PACKET_BYTES],
    ) -> &'buffer [u8] {
        buffer[0] = VERSION;
        buffer[1] = match self {
            Self::Ready => 1,
            Self::RequestOpenVideo => 2,
            Self::RequestOpenSubtitle => 3,
            Self::SelectionCancelled => 4,
            Self::SubtitleDescriptor => 5,
            Self::SelectionFailed(_) => 6,
            Self::Shutdown => 7,
            Self::Closing => 8,
            Self::WorkerError(_) => 9,
            Self::VideoDescriptor => 10,
            Self::RequestOpenAudio => 11,
            Self::AudioDescriptor => 12,
        };
        let payload = &mut buffer[2..];
        let length = match self {
            Self::SelectionFailed(error) => {
                payload[0] = match error {
                    SelectionError::PortalUnavailable => 1,
                    SelectionError::InvalidSelection => 2,
                    SelectionError::FileUnavailable => 3,
                };
                1
            }
            Self::WorkerError(message) => {
                let message = if message.is_empty() {
                    "Worker failed without details."
                } else {
                    message.as_str()
                };
                let mut end = message.len().min(payload.len());
                while !message.is_char_boundary(end) {
                    end -= 1;
                }
                payload[..end].copy_from_slice(&message.as_bytes()[..end]);
                end
            }
            _ => 0,
        };
        &buffer[..2 + length]
    }

    /// Reject unknown versions, opcodes, enum values, and trailing data.
    pub(crate) fn decode(packet: &[u8]) -> Result<Self, DecodeError> {
        let [version, opcode, payload @ ..] = packet else {
            return Err(DecodeError::InvalidLength);
        };
        if *version != VERSION {
            return Err(DecodeError::UnsupportedVersion(*version));
        }

        match (*opcode, payload) {
            (1, []) => Ok(Self::Ready),
            (2, []) => Ok(Self::RequestOpenVideo),
            (3, []) => Ok(Self::RequestOpenSubtitle),
            (4, []) => Ok(Self::SelectionCancelled),
            (5, []) => Ok(Self::SubtitleDescriptor),
            (6, [1]) => Ok(Self::SelectionFailed(SelectionError::PortalUnavailable)),
            (6, [2]) => Ok(Self::SelectionFailed(SelectionError::InvalidSelection)),
            (6, [3]) => Ok(Self::SelectionFailed(SelectionError::FileUnavailable)),
            (6, [code]) => Err(DecodeError::InvalidSelectionError(*code)),
            (7, []) => Ok(Self::Shutdown),
            (8, []) => Ok(Self::Closing),
            (9, payload) if !payload.is_empty() => {
                let message = std::str::from_utf8(payload).map_err(|_| DecodeError::InvalidUtf8)?;
                Ok(Self::WorkerError(message.to_owned()))
            }
            (10, []) => Ok(Self::VideoDescriptor),
            (11, []) => Ok(Self::RequestOpenAudio),
            (12, []) => Ok(Self::AudioDescriptor),
            (1..=12, _) => Err(DecodeError::InvalidLength),
            (opcode, _) => Err(DecodeError::UnknownOpcode(opcode)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_messages_round_trip() {
        let messages = [
            Message::Ready,
            Message::RequestOpenVideo,
            Message::RequestOpenSubtitle,
            Message::RequestOpenAudio,
            Message::SelectionCancelled,
            Message::SubtitleDescriptor,
            Message::AudioDescriptor,
            Message::SelectionFailed(SelectionError::PortalUnavailable),
            Message::SelectionFailed(SelectionError::InvalidSelection),
            Message::SelectionFailed(SelectionError::FileUnavailable),
            Message::Shutdown,
            Message::Closing,
            Message::WorkerError("libmpv initialization failed".to_owned()),
            Message::VideoDescriptor,
        ];
        let mut buffer = [0; crate::MAX_PACKET_BYTES];
        for message in messages {
            let packet = message.encode(&mut buffer);
            assert_eq!(Message::decode(packet), Ok(message));
        }
    }

    #[test]
    fn worker_error_packets_are_bounded_without_splitting_utf8() {
        let message = Message::WorkerError("€".repeat(crate::MAX_PACKET_BYTES));
        let mut buffer = [0; crate::MAX_PACKET_BYTES];
        let packet = message.encode(&mut buffer);
        assert_eq!(packet.len(), crate::MAX_PACKET_BYTES - 2);
        assert!(std::str::from_utf8(packet).is_ok());
        assert!(matches!(
            Message::decode(packet),
            Ok(Message::WorkerError(_))
        ));
    }

    #[test]
    fn malformed_packets_are_rejected() {
        for packet in [&[][..], &[1], &[1, 6], &[1, 7, 0], &[1, 6, 1, 0], &[1; 257]] {
            assert_eq!(Message::decode(packet), Err(DecodeError::InvalidLength));
        }
        assert_eq!(
            Message::decode(&[2, 1]),
            Err(DecodeError::UnsupportedVersion(2))
        );
        assert_eq!(
            Message::decode(&[1, 13]),
            Err(DecodeError::UnknownOpcode(13))
        );
        assert_eq!(Message::decode(&[1, 9]), Err(DecodeError::InvalidLength));
        assert_eq!(
            Message::decode(&[1, 9, 0xff]),
            Err(DecodeError::InvalidUtf8)
        );
        assert_eq!(
            Message::decode(&[1, 6, 4]),
            Err(DecodeError::InvalidSelectionError(4))
        );
    }
}
