//! Noise IK handshake and traffic encryption (RFC-003).
//!
//! Functions return `None` when the peer's data is invalid: it is dropped without a reply.

use snow::{Builder, HandshakeState, StatelessTransportState};
use zeroize::Zeroizing;

use crate::protocol::{MAJOR, MINOR, NOISE_INIT_SIZE, NOISE_RESPONSE_SIZE, SessionId, TAG_SIZE};

pub const NOISE_PROTOCOL: &str = "Noise_IK_25519_ChaChaPoly_SHA256";

pub type PublicKey = [u8; 32];

/// Text form of a public key for configuration files: 64 hexadecimal digits.
pub fn encode_key(key: &PublicKey) -> String {
    key.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn decode_key(text: &str) -> Option<PublicKey> {
    if text.len() != 64 || !text.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let mut key = PublicKey::default();
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(key)
}

/// Long-term identity of a device.
#[derive(Clone)]
pub struct Keypair {
    pub private: Zeroizing<[u8; 32]>,
    pub public: PublicKey,
}

impl Keypair {
    pub fn generate() -> Self {
        let keys = builder()
            .generate_keypair()
            .expect("operating system random source");
        let private = Zeroizing::new(keys.private);
        Self {
            private: Zeroizing::new(private.as_slice().try_into().expect("X25519 key size")),
            public: keys.public.try_into().expect("X25519 key size"),
        }
    }
}

/// Client side of a handshake.
pub struct Initiator(Option<HandshakeState>);

impl Initiator {
    /// Returns the first Noise message as well. Fails only if a key is unusable.
    pub fn new(
        keys: &Keypair,
        gateway: &PublicKey,
        session_id: &SessionId,
    ) -> Option<(Self, [u8; NOISE_INIT_SIZE])> {
        let prologue = prologue(session_id);
        let mut state = builder()
            .prologue(&prologue)
            .and_then(|builder| builder.local_private_key(&*keys.private))
            .and_then(|builder| builder.remote_public_key(gateway))
            .and_then(Builder::build_initiator)
            .ok()?;
        let mut message = [0; NOISE_INIT_SIZE];
        state.write_message(&[], &mut message).ok()?;
        Some((Self(Some(state)), message))
    }

    /// An invalid response leaves the handshake intact, so a forged one cannot break it.
    pub fn finish(&mut self, response: &[u8]) -> Option<Cipher> {
        self.0.as_mut()?.read_message(response, &mut []).ok()?;
        let state = self.0.take()?.into_stateless_transport_mode().ok()?;
        Some(Cipher(state))
    }
}

/// Gateway side of a handshake, after the client's identity is known.
pub struct Responder(HandshakeState);

impl Responder {
    /// The caller must check that the returned key belongs to an authorized device.
    pub fn read(keys: &Keypair, session_id: &SessionId, init: &[u8]) -> Option<(Self, PublicKey)> {
        let prologue = prologue(session_id);
        let mut state = builder()
            .prologue(&prologue)
            .and_then(|builder| builder.local_private_key(&*keys.private))
            .and_then(Builder::build_responder)
            .ok()?;
        state.read_message(init, &mut []).ok()?;
        let device = state.get_remote_static()?.try_into().ok()?;
        Some((Self(state), device))
    }

    pub fn finish(mut self) -> Option<([u8; NOISE_RESPONSE_SIZE], Cipher)> {
        let mut message = [0; NOISE_RESPONSE_SIZE];
        self.0.write_message(&[], &mut message).ok()?;
        let state = self.0.into_stateless_transport_mode().ok()?;
        Some((message, Cipher(state)))
    }
}

/// Directional keys of one session. Callers must never repeat a packet number in `seal`.
pub struct Cipher(StatelessTransportState);

impl Cipher {
    pub fn seal(&self, packet_number: u64, header: &[u8], plaintext: &[u8]) -> Option<Vec<u8>> {
        let mut body = vec![0; plaintext.len() + TAG_SIZE];
        self.0
            .write_message_with_additional_data(packet_number, header, plaintext, &mut body)
            .ok()?;
        Some(body)
    }

    pub fn open(&self, packet_number: u64, header: &[u8], body: &[u8]) -> Option<Vec<u8>> {
        let mut plaintext = vec![0; body.len().checked_sub(TAG_SIZE)?];
        self.0
            .read_message_with_additional_data(packet_number, header, body, &mut plaintext)
            .ok()?;
        Some(plaintext)
    }
}

fn builder<'a>() -> Builder<'a> {
    Builder::new(NOISE_PROTOCOL.parse().expect("valid Noise protocol name"))
}

fn prologue(session_id: &SessionId) -> Vec<u8> {
    [b"HomeMesh-HMP".as_slice(), &[MAJOR, MINOR], session_id].concat()
}
