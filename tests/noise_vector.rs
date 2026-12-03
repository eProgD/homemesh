//! Cacophony test vector for the Noise protocol HMP uses.

use homemesh::crypto::NOISE_PROTOCOL;
use snow::{Builder, HandshakeState};

const PROLOGUE: &str = "4a6f686e2047616c74";
const INITIATOR_STATIC: &str = "e61ef9919cde45dd5f82166404bd08e38bceb5dfdfded0a34c8df7ed542214d1";
const INITIATOR_EPHEMERAL: &str =
    "893e28b9dc6ca8d611ab664754b8ceb7bac5117349a4439a6b0569da977c464a";
const RESPONDER_PUBLIC: &str = "31e0303fd6418d2f8c0e78b91f22e8caed0fbe48656dcf4767e4834f701b8f62";
const RESPONDER_STATIC: &str = "4a3acbfdb163dec651dfa3194dece676d437029c62a408b4c5ea9114246e4893";
const RESPONDER_EPHEMERAL: &str =
    "bbdb4cdbd309f1a1f2e1456967fe288cadd6f712d65dc7b7793d5e63da6b375b";

/// Payload and ciphertext, alternating between initiator and responder.
const MESSAGES: [(&str, &str); 4] = [
    (
        "4c756477696720766f6e204d69736573",
        "ca35def5ae56cec33dc2036731ab14896bc4c75dbb07a61f879f8e3afa4c7944718da798efbcd91528520204f904b9bd6c7413dccdc214d951e15253e39987f18146e8cd0873654207148333479d4d16c289f0294b29960a72f48e0b7bba2e89083169825e59642148d492020664ccf7",
    ),
    (
        "4d757272617920526f746862617264",
        "95ebc60d2b1fa672c1f46a8aa265ef51bfe38e7ccb39ec5be34069f1448088435361e70b2ed446e6c9ec387d1d6b3b840f194e373979d241b203c4acafccf5",
    ),
    (
        "462e20412e20486179656b",
        "050e9f3c8fac16b68dbce8f8c4bfbf6617c897f9ada4aa29aa19c8",
    ),
    (
        "4361726c204d656e676572",
        "344233a6cabb7141d80f3da2fedc311d9646bbb0f505afe403a667",
    ),
];

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn handshake(private: &str, ephemeral: &str, remote: Option<&str>) -> HandshakeState {
    let (prologue, private, ephemeral) = (bytes(PROLOGUE), bytes(private), bytes(ephemeral));
    let remote = remote.map(bytes);
    let builder = Builder::new(NOISE_PROTOCOL.parse().unwrap())
        .prologue(&prologue)
        .and_then(|builder| builder.local_private_key(&private))
        .unwrap()
        .fixed_ephemeral_key_for_testing_only(&ephemeral);
    match &remote {
        Some(key) => builder.remote_public_key(key).unwrap().build_initiator(),
        None => builder.build_responder(),
    }
    .unwrap()
}

#[test]
fn matches_the_published_vector() {
    let mut initiator = handshake(
        INITIATOR_STATIC,
        INITIATOR_EPHEMERAL,
        Some(RESPONDER_PUBLIC),
    );
    let mut responder = handshake(RESPONDER_STATIC, RESPONDER_EPHEMERAL, None);
    let mut message = [0; 256];
    let mut payload = [0; 256];

    let size = initiator
        .write_message(&bytes(MESSAGES[0].0), &mut message)
        .unwrap();
    assert_eq!(message[..size], bytes(MESSAGES[0].1));
    responder
        .read_message(&message[..size], &mut payload)
        .unwrap();
    let size = responder
        .write_message(&bytes(MESSAGES[1].0), &mut message)
        .unwrap();
    assert_eq!(message[..size], bytes(MESSAGES[1].1));
    initiator
        .read_message(&message[..size], &mut payload)
        .unwrap();

    let initiator = initiator.into_stateless_transport_mode().unwrap();
    let responder = responder.into_stateless_transport_mode().unwrap();
    for (sender, (plaintext, expected)) in [initiator, responder].iter().zip(&MESSAGES[2..]) {
        let size = sender
            .write_message(0, &bytes(plaintext), &mut message)
            .unwrap();
        assert_eq!(message[..size], bytes(expected));
    }
}
