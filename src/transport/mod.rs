//! Delivery of opaque HMP frames (RFC-004).

mod udp;

pub use udp::UdpTransport;

/// Largest HMP frame, header and authentication tag included, on any transport.
pub const MAX_FRAME_SIZE: usize = 1200;
