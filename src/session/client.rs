use std::time::{Duration, Instant};

use super::channel::Channel;
use super::{
    DRAIN_TIME, HANDSHAKE_TIMEOUT, MAX_SESSION_AGE, PING_INTERVAL, RENEW_AFTER, RETRANSMIT_DELAY,
    SILENCE_LIMIT,
};
use crate::crypto::{Initiator, Keypair, PublicKey};
use crate::protocol::{
    COOKIE_SIZE, ControlMessage, Frame, FrameType, NOISE_INIT_SIZE, SessionConfig, SessionId,
    encode_frame,
};

#[derive(Debug, PartialEq, Eq)]
pub enum ClientEvent {
    /// A session is ready. Also reported when a session replaces the previous one.
    Connected(SessionConfig),
    /// An IP packet for the virtual interface.
    Packet(Vec<u8>),
}

/// Client side of the connection. Connects, reconnects and renews the session by itself.
///
/// Call `poll` after every `handle` and several times a second.
pub struct Client {
    keys: Keypair,
    gateway: PublicKey,
    attempt: Option<Attempt>,
    current: Option<Session>,
    previous: Option<(Channel, Instant)>,
}

struct Session {
    channel: Channel,
    started: Instant,
    last_heard: Instant,
    next_ping: Instant,
}

struct Attempt {
    id: SessionId,
    started: Instant,
    next_send: Instant,
    delay: Duration,
    step: Step,
}

enum Step {
    Init {
        noise: Box<Initiator>,
        message: [u8; NOISE_INIT_SIZE],
        cookie: [u8; COOKIE_SIZE],
    },
    Finish(Channel),
}

impl Client {
    pub fn new(keys: Keypair, gateway: PublicKey) -> Self {
        Self {
            keys,
            gateway,
            attempt: None,
            current: None,
            previous: None,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.current.is_some()
    }

    /// Returns the next frame to send now. Call until it returns `None`.
    pub fn poll(&mut self, now: Instant) -> Option<Vec<u8>> {
        self.previous.take_if(|(_, expires)| now >= *expires);
        self.current.take_if(|session| {
            now >= session.started + MAX_SESSION_AGE || now >= session.last_heard + SILENCE_LIMIT
        });
        self.attempt
            .take_if(|attempt| now >= attempt.started + HANDSHAKE_TIMEOUT);

        let needs_session = self
            .current
            .as_ref()
            .is_none_or(|session| now >= session.started + RENEW_AFTER);
        if needs_session && self.attempt.is_none() {
            self.attempt = Attempt::new(&self.keys, &self.gateway, now);
        }

        if let Some(attempt) = self.attempt.as_mut().filter(|a| now >= a.next_send) {
            attempt.next_send = now + attempt.delay;
            attempt.delay *= 2;
            return attempt.frame();
        }
        let session = self.current.as_mut().filter(|s| now >= s.next_ping)?;
        session.next_ping = now + PING_INTERVAL;
        session
            .channel
            .seal(FrameType::Control, &ControlMessage::Ping.encode())
    }

    /// Encrypts an IP packet. Returns `None` if there is no session or the packet is too large.
    pub fn send(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        self.current.as_mut()?.channel.seal(FrameType::Data, packet)
    }

    /// Processes a datagram received from the network.
    pub fn handle(&mut self, now: Instant, datagram: &[u8]) -> Option<ClientEvent> {
        let frame = Frame::parse(datagram)?;
        let id = frame.session_id;
        if self.attempt.as_ref().is_some_and(|a| a.id == id) {
            return self.handle_handshake(now, &frame);
        }
        if !matches!(frame.frame_type, FrameType::Data | FrameType::Control) {
            return None;
        }
        let plaintext = if let Some(session) = self.current.as_mut().filter(|s| s.channel.id == id)
        {
            let plaintext = session.channel.open(&frame)?;
            session.last_heard = now;
            plaintext
        } else {
            let (channel, _) = self
                .previous
                .as_mut()
                .filter(|(channel, expires)| channel.id == id && now < *expires)?;
            channel.open(&frame)?
        };
        if frame.frame_type == FrameType::Data {
            return Some(ClientEvent::Packet(plaintext));
        }
        if ControlMessage::decode(&plaintext).is_err() {
            self.current.take_if(|session| session.channel.id == id);
            self.previous.take_if(|(channel, _)| channel.id == id);
        }
        None
    }

    fn handle_handshake(&mut self, now: Instant, frame: &Frame) -> Option<ClientEvent> {
        let attempt = self.attempt.as_mut()?;
        match (&mut attempt.step, frame.frame_type) {
            (Step::Init { noise, .. }, FrameType::HandshakeResponse) => {
                let cipher = noise.finish(frame.body)?;
                attempt.step = Step::Finish(Channel::new(attempt.id, cipher));
                attempt.next_send = now;
                attempt.delay = RETRANSMIT_DELAY;
                None
            }
            // Sent with the next retransmission: a forged retry must not trigger traffic.
            (Step::Init { cookie, .. }, FrameType::HandshakeRetry) => {
                *cookie = frame.body.try_into().ok()?;
                None
            }
            (Step::Finish(channel), FrameType::Control) => {
                let message = ControlMessage::decode(&channel.open(frame)?);
                let Ok(Some(ControlMessage::SessionAccept(config))) = message else {
                    return None;
                };
                let Step::Finish(channel) = self.attempt.take()?.step else {
                    return None;
                };
                let session = Session {
                    channel,
                    started: now,
                    last_heard: now,
                    next_ping: now + PING_INTERVAL,
                };
                if let Some(replaced) = self.current.replace(session) {
                    self.previous = Some((replaced.channel, now + DRAIN_TIME));
                }
                Some(ClientEvent::Connected(config))
            }
            _ => None,
        }
    }
}

impl Attempt {
    fn new(keys: &Keypair, gateway: &PublicKey, now: Instant) -> Option<Self> {
        let mut id = SessionId::default();
        getrandom::fill(&mut id).ok()?;
        let (noise, message) = Initiator::new(keys, gateway, &id)?;
        Some(Self {
            id,
            started: now,
            next_send: now,
            delay: RETRANSMIT_DELAY,
            step: Step::Init {
                noise: Box::new(noise),
                message,
                cookie: [0; COOKIE_SIZE],
            },
        })
    }

    fn frame(&mut self) -> Option<Vec<u8>> {
        match &mut self.step {
            Step::Init {
                message, cookie, ..
            } => Some(encode_frame(
                FrameType::HandshakeInit,
                &self.id,
                &[cookie.as_slice(), message.as_slice()],
            )),
            Step::Finish(channel) => {
                channel.seal(FrameType::Control, &ControlMessage::SessionFinish.encode())
            }
        }
    }
}
