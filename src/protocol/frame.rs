use super::{
    COOKIE_SIZE, HEADER_SIZE, MAJOR, MAX_FRAME_SIZE, MINOR, NOISE_INIT_SIZE, NOISE_RESPONSE_SIZE,
    SessionId, TAG_SIZE,
};

const MAGIC: [u8; 2] = *b"HM";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameType {
    HandshakeInit = 0x01,
    HandshakeResponse = 0x02,
    HandshakeRetry = 0x03,
    Data = 0x10,
    Control = 0x11,
}

/// A received frame whose header is valid. Nothing in it is authenticated yet.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame<'a> {
    pub frame_type: FrameType,
    pub session_id: SessionId,
    pub packet_number: u64,
    /// Raw header, the associated data of encrypted frames.
    pub header: &'a [u8],
    pub body: &'a [u8],
}

impl<'a> Frame<'a> {
    /// Returns `None` for anything that must be dropped silently.
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() > MAX_FRAME_SIZE {
            return None;
        }
        let (header, body) = bytes.split_at_checked(HEADER_SIZE)?;
        let frame_type = match header[4] {
            0x01 => FrameType::HandshakeInit,
            0x02 => FrameType::HandshakeResponse,
            0x03 => FrameType::HandshakeRetry,
            0x10 => FrameType::Data,
            0x11 => FrameType::Control,
            _ => return None,
        };
        let session_id = header[12..28].try_into().ok()?;
        let packet_number = u64::from_be_bytes(header[28..36].try_into().ok()?);

        // Every other field has exactly one valid value.
        if header != encode_header(frame_type, &session_id, packet_number, body.len()) {
            return None;
        }
        let valid = match frame_type {
            FrameType::HandshakeInit => body.len() == COOKIE_SIZE + NOISE_INIT_SIZE,
            FrameType::HandshakeResponse => body.len() == NOISE_RESPONSE_SIZE,
            FrameType::HandshakeRetry => body.len() == COOKIE_SIZE,
            FrameType::Data | FrameType::Control => body.len() >= TAG_SIZE,
        };
        let encrypted = matches!(frame_type, FrameType::Data | FrameType::Control);
        (valid && (encrypted || packet_number == 0)).then_some(Self {
            frame_type,
            session_id,
            packet_number,
            header,
            body,
        })
    }
}

/// `body_size` must fit in a frame.
pub fn encode_header(
    frame_type: FrameType,
    session_id: &SessionId,
    packet_number: u64,
    body_size: usize,
) -> [u8; HEADER_SIZE] {
    // Flags, Reserved and Key Epoch stay zero.
    let mut header = [0; HEADER_SIZE];
    header[0..2].copy_from_slice(&MAGIC);
    header[2] = MAJOR;
    header[3] = MINOR;
    header[4] = frame_type as u8;
    header[6..8].copy_from_slice(&(HEADER_SIZE as u16).to_be_bytes());
    header[8..10].copy_from_slice(&(body_size as u16).to_be_bytes());
    header[12..28].copy_from_slice(session_id);
    header[28..36].copy_from_slice(&packet_number.to_be_bytes());
    header
}

/// Builds an unencrypted (handshake) frame.
pub fn encode_frame(frame_type: FrameType, session_id: &SessionId, body: &[&[u8]]) -> Vec<u8> {
    let body = body.concat();
    let mut frame = encode_header(frame_type, session_id, 0, body.len()).to_vec();
    frame.extend(body);
    frame
}
