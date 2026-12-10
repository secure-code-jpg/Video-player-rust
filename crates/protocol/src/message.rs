//! Versioned control messages. Media bytes are never carried in a packet.

use std::{error::Error, fmt};

const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Message {
    Ready,
    RequestOpenVideo,
    RequestOpenSubtitle,
    SelectionCancelled,
    SubtitleDescriptor,
    SelectionFailed(SelectionError),
    Shutdown,
    Closing,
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
pub enum DecodeError {
    InvalidLength,
    UnsupportedVersion(u8),
    UnknownOpcode(u8),
    InvalidSelectionError(u8),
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
        }
    }
}

impl Error for DecodeError {}

impl Message {
    /// Encode the message into a caller-owned buffer of three bytes.
    pub fn encode(self, buffer: &mut [u8; 3]) -> &[u8] {
        let (opcode, error) = match self {
            Self::Ready => (1, None),
            Self::RequestOpenVideo => (2, None),
            Self::RequestOpenSubtitle => (3, None),
            Self::SelectionCancelled => (4, None),
            Self::SubtitleDescriptor => (5, None),
            Self::SelectionFailed(error) => (6, Some(error)),
            Self::Shutdown => (7, None),
            Self::Closing => (8, None),
        };
        buffer[0] = VERSION;
        buffer[1] = opcode;
        if let Some(error) = error {
            buffer[2] = match error {
                SelectionError::PortalUnavailable => 1,
                SelectionError::InvalidSelection => 2,
                SelectionError::FileUnavailable => 3,
            };
            return buffer;
        }
        &buffer[..2]
    }

    /// Reject unknown versions, opcodes, enum values, and trailing data.
    pub fn decode(packet: &[u8]) -> Result<Self, DecodeError> {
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
            (1..=8, _) => Err(DecodeError::InvalidLength),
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
            Message::SelectionCancelled,
            Message::SubtitleDescriptor,
            Message::SelectionFailed(SelectionError::PortalUnavailable),
            Message::SelectionFailed(SelectionError::InvalidSelection),
            Message::SelectionFailed(SelectionError::FileUnavailable),
            Message::Shutdown,
            Message::Closing,
        ];
        for message in messages {
            assert_eq!(Message::decode(message.encode(&mut [0; 3])), Ok(message));
        }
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
        assert_eq!(Message::decode(&[1, 9]), Err(DecodeError::UnknownOpcode(9)));
        assert_eq!(
            Message::decode(&[1, 6, 4]),
            Err(DecodeError::InvalidSelectionError(4))
        );
    }
}
