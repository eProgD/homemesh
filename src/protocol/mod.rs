//! HMP wire format (RFC-002).

mod control;
mod frame;

use std::net::Ipv4Addr;

pub use control::{ControlMessage, Route, SessionConfig, UnsupportedMessage};
pub use frame::{Frame, FrameType, encode_frame, encode_header};

pub type SessionId = [u8; 16];

pub const MAJOR: u8 = 0;
pub const MINOR: u8 = 1;

/// Largest HMP frame, header and authentication tag included, on any transport.
pub const MAX_FRAME_SIZE: usize = 1200;
pub const HEADER_SIZE: usize = 40;
pub const TAG_SIZE: usize = 16;
/// Largest plaintext in one frame, which is also the MTU of the virtual interface.
pub const MAX_PACKET_SIZE: usize = MAX_FRAME_SIZE - HEADER_SIZE - TAG_SIZE;

/// Address of the Gateway in the VPN network (RFC-001 section 5).
pub const GATEWAY_IP: Ipv4Addr = Ipv4Addr::new(10, 77, 0, 1);
pub const VPN_PREFIX_LENGTH: u8 = 24;

pub const COOKIE_SIZE: usize = 32;
pub const NOISE_INIT_SIZE: usize = 96;
pub const NOISE_RESPONSE_SIZE: usize = 48;
