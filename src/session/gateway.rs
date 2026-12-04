use std::collections::HashMap;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use super::channel::Channel;
use super::{DRAIN_TIME, HANDSHAKE_TIMEOUT, MAX_SESSION_AGE};
use crate::crypto::{Keypair, PublicKey, Responder};
use crate::protocol::{
    COOKIE_SIZE, ControlMessage, Frame, FrameType, GATEWAY_IP, MAX_PACKET_SIZE, SessionConfig,
    SessionId, encode_frame,
};

const MAX_PENDING: usize = 64;
/// Handshakes per second above which clients must present a cookie.
const COOKIE_THRESHOLD: u32 = 20;
const COOKIE_SECRET_LIFETIME: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Eq)]
pub enum GatewayEvent {
    /// A frame to send back to the address the datagram came from.
    Reply(Vec<u8>),
    /// An IP packet from a client. Its source address is the client's own, and the client may
    /// access its destination.
    Packet(Vec<u8>),
}

/// Gateway side of all connections.
pub struct Gateway {
    keys: Keypair,
    devices: HashMap<PublicKey, Device>,
    addresses: HashMap<Ipv4Addr, PublicKey>,
    sessions: HashMap<SessionId, Session>,
    cookies: Cookies,
    second: Instant,
    handshakes: u32,
}

struct Device {
    config: SessionConfig,
    session: Option<SessionId>,
}

struct Session {
    channel: Channel,
    device: PublicKey,
    remote: SocketAddr,
    expires: Instant,
    /// Set until the client proves with SESSION_FINISH that its INIT was not a replay.
    pending: Option<Pending>,
}

struct Pending {
    init: Vec<u8>,
    response: Vec<u8>,
}

impl Gateway {
    /// Fails if devices share a key or address, or a configuration does not fit in a frame.
    pub fn new(
        keys: Keypair,
        devices: impl IntoIterator<Item = (PublicKey, SessionConfig)>,
        now: Instant,
    ) -> io::Result<Self> {
        let mut gateway = Self {
            keys,
            devices: HashMap::new(),
            addresses: HashMap::new(),
            sessions: HashMap::new(),
            cookies: Cookies::new(now)?,
            second: now,
            handshakes: 0,
        };
        let invalid = |reason| Err(io::Error::new(ErrorKind::InvalidInput, reason));
        for (key, config) in devices {
            let accept = ControlMessage::SessionAccept(config.clone());
            if accept.encode().len() > MAX_PACKET_SIZE {
                return invalid("device configuration is too large");
            }
            if gateway.addresses.insert(config.virtual_ip, key).is_some() {
                return invalid("duplicate virtual IP address");
            }
            let device = Device {
                config,
                session: None,
            };
            if gateway.devices.insert(key, device).is_some() {
                return invalid("duplicate device key");
            }
        }
        Ok(gateway)
    }

    /// Removes expired sessions. Call every few seconds.
    pub fn remove_expired(&mut self, now: Instant) {
        self.sessions.retain(|_, session| now < session.expires);
    }

    /// Encrypts an IP packet for the client that owns its destination address.
    pub fn send(&mut self, now: Instant, packet: &[u8]) -> Option<(SocketAddr, Vec<u8>)> {
        let (_, destination) = ipv4_addresses(packet)?;
        let id = self
            .devices
            .get(self.addresses.get(&destination)?)?
            .session?;
        let session = self.sessions.get_mut(&id).filter(|s| now < s.expires)?;
        Some((
            session.remote,
            session.channel.seal(FrameType::Data, packet)?,
        ))
    }

    /// Processes a datagram received from the network.
    pub fn handle(
        &mut self,
        now: Instant,
        from: SocketAddr,
        datagram: &[u8],
    ) -> Option<GatewayEvent> {
        let frame = Frame::parse(datagram)?;
        match frame.frame_type {
            FrameType::HandshakeInit => {
                let reply = self.handle_init(now, from, &frame)?;
                Some(GatewayEvent::Reply(reply))
            }
            FrameType::Data | FrameType::Control => self.handle_encrypted(now, from, &frame),
            FrameType::HandshakeResponse | FrameType::HandshakeRetry => None,
        }
    }

    fn handle_init(&mut self, now: Instant, from: SocketAddr, frame: &Frame) -> Option<Vec<u8>> {
        self.remove_expired(now);
        let id = frame.session_id;
        let (cookie, init) = frame.body.split_at(COOKIE_SIZE);
        if let Some(session) = self.sessions.get(&id) {
            let pending = session.pending.as_ref().filter(|p| p.init == init)?;
            return Some(pending.response.clone());
        }
        if self.is_overloaded(now) && !self.cookies.verify(now, &id, from, cookie) {
            let cookie = self.cookies.create(&id, from);
            return Some(encode_frame(FrameType::HandshakeRetry, &id, &[&cookie]));
        }

        let (noise, device) = Responder::read(&self.keys, &id, init)?;
        if !self.devices.contains_key(&device) {
            return None;
        }
        let (message, cipher) = noise.finish()?;
        let response = encode_frame(FrameType::HandshakeResponse, &id, &[&message]);

        let pending = self.sessions.iter().filter(|(_, s)| s.pending.is_some());
        if pending.clone().count() >= MAX_PENDING {
            let oldest = pending.min_by_key(|(_, s)| s.expires).map(|(id, _)| *id)?;
            self.sessions.remove(&oldest);
        }
        let session = Session {
            channel: Channel::new(id, cipher),
            device,
            remote: from,
            expires: now + HANDSHAKE_TIMEOUT,
            pending: Some(Pending {
                init: init.to_vec(),
                response: response.clone(),
            }),
        };
        self.sessions.insert(id, session);
        Some(response)
    }

    fn handle_encrypted(
        &mut self,
        now: Instant,
        from: SocketAddr,
        frame: &Frame,
    ) -> Option<GatewayEvent> {
        let id = frame.session_id;
        let session = self.sessions.get_mut(&id).filter(|s| now < s.expires)?;
        let plaintext = session.channel.open(frame)?;
        // The client may change its address, for example when it switches networks.
        session.remote = from;
        let key = session.device;
        let confirmed = session.pending.is_none();

        if frame.frame_type == FrameType::Data {
            let (source, destination) = ipv4_addresses(&plaintext)?;
            let config = &self.devices.get(&key)?.config;
            let allowed = source == config.virtual_ip
                && (destination == GATEWAY_IP
                    || config
                        .routes
                        .iter()
                        .any(|route| route.contains(destination)));
            return (confirmed && allowed).then_some(GatewayEvent::Packet(plaintext));
        }
        let reply = match ControlMessage::decode(&plaintext) {
            Ok(Some(ControlMessage::SessionFinish)) => {
                if !confirmed {
                    self.activate(now, id, key);
                }
                let device = self.devices.get(&key).filter(|d| d.session == Some(id))?;
                ControlMessage::SessionAccept(device.config.clone())
            }
            Ok(Some(ControlMessage::Ping)) if confirmed => ControlMessage::Pong,
            Ok(_) => return None,
            Err(_) => {
                self.sessions.remove(&id);
                return None;
            }
        };
        let channel = &mut self.sessions.get_mut(&id)?.channel;
        let reply = channel.seal(FrameType::Control, &reply.encode())?;
        Some(GatewayEvent::Reply(reply))
    }

    /// Makes a confirmed session the device's current one.
    fn activate(&mut self, now: Instant, id: SessionId, key: PublicKey) {
        for (other, session) in &mut self.sessions {
            if *other == id {
                session.pending = None;
                session.expires = now + MAX_SESSION_AGE;
            } else if session.device == key {
                // A late SESSION_FINISH of an abandoned attempt must not take over.
                let abandoned = session.pending.is_some();
                let limit = if abandoned { now } else { now + DRAIN_TIME };
                session.expires = session.expires.min(limit);
            }
        }
        if let Some(device) = self.devices.get_mut(&key) {
            device.session = Some(id);
        }
    }

    fn is_overloaded(&mut self, now: Instant) -> bool {
        if now >= self.second + Duration::from_secs(1) {
            self.second = now;
            self.handshakes = 0;
        }
        self.handshakes = self.handshakes.saturating_add(1);
        self.handshakes > COOKIE_THRESHOLD
    }
}

/// Source and destination of an IPv4 packet.
fn ipv4_addresses(packet: &[u8]) -> Option<(Ipv4Addr, Ipv4Addr)> {
    let header = packet.first_chunk::<20>().filter(|h| h[0] >> 4 == 4)?;
    let source = Ipv4Addr::new(header[12], header[13], header[14], header[15]);
    let destination = Ipv4Addr::new(header[16], header[17], header[18], header[19]);
    Some((source, destination))
}

/// Stateless proof that a client receives datagrams at the address it sends from.
struct Cookies {
    secret: [u8; 32],
    previous: [u8; 32],
    created: Instant,
}

impl Cookies {
    fn new(now: Instant) -> io::Result<Self> {
        Ok(Self {
            secret: random()?,
            previous: random()?,
            created: now,
        })
    }

    fn create(&self, id: &SessionId, from: SocketAddr) -> [u8; COOKIE_SIZE] {
        let mac = Self::mac(&self.secret, id, from);
        mac.finalize().into_bytes().into()
    }

    fn verify(&mut self, now: Instant, id: &SessionId, from: SocketAddr, cookie: &[u8]) -> bool {
        if now >= self.created + COOKIE_SECRET_LIFETIME {
            if let Ok(secret) = random() {
                self.previous = std::mem::replace(&mut self.secret, secret);
                self.created = now;
            }
        }
        [&self.secret, &self.previous]
            .into_iter()
            .any(|secret| Self::mac(secret, id, from).verify_slice(cookie).is_ok())
    }

    fn mac(secret: &[u8; 32], id: &SessionId, from: SocketAddr) -> Hmac<Sha256> {
        let ip = match from.ip() {
            IpAddr::V4(ip) => ip.to_ipv6_mapped(),
            IpAddr::V6(ip) => ip,
        };
        let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC accepts any key size");
        mac.update(id);
        mac.update(&ip.octets());
        mac.update(&from.port().to_be_bytes());
        mac
    }
}

fn random() -> io::Result<[u8; 32]> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes)
}
