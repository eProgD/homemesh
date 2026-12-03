//! Session lifecycle (RFC-002 sections 4 to 7).
//!
//! `Client` and `Gateway` do no I/O and read no clock: the caller passes in received frames
//! and the current time, and sends the frames it gets back.

mod channel;
mod client;
mod gateway;

use std::time::Duration;

pub use client::{Client, ClientEvent};
pub use gateway::{Gateway, GatewayEvent};

/// Time limit of each handshake attempt.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Delay before the first retransmission. It doubles every time.
pub const RETRANSMIT_DELAY: Duration = Duration::from_secs(1);
/// Age at which the client starts replacing the session.
pub const RENEW_AFTER: Duration = Duration::from_secs(60 * 60);
/// Age at which a session is closed in any case.
pub const MAX_SESSION_AGE: Duration = Duration::from_secs(75 * 60);
/// How long a replaced session still accepts frames.
pub const DRAIN_TIME: Duration = Duration::from_secs(30);
pub const PING_INTERVAL: Duration = Duration::from_secs(10);
/// The client reconnects after hearing nothing from the Gateway for this long.
pub const SILENCE_LIMIT: Duration = Duration::from_secs(30);
