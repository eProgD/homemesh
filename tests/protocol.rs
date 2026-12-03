use std::net::Ipv4Addr;

use homemesh::protocol::{
    ControlMessage, Frame, FrameType, MAX_FRAME_SIZE, Route, SessionConfig, UnsupportedMessage,
    encode_frame, encode_header,
};

const ID: [u8; 16] = [0xAB; 16];

fn data_frame(body_size: usize) -> Vec<u8> {
    let mut frame = encode_header(FrameType::Data, &ID, 0x0102, body_size).to_vec();
    frame.resize(frame.len() + body_size, 7);
    frame
}

#[test]
fn header_has_the_documented_layout() {
    let mut expected = vec![b'H', b'M', 0, 1, 0x10, 0, 0, 40, 0, 20, 0, 0];
    expected.extend(ID);
    expected.extend([0, 0, 0, 0, 0, 0, 1, 2]);
    expected.extend([0; 4]);
    let frame = data_frame(20);
    assert_eq!(frame[..40], expected);

    let parsed = Frame::parse(&frame).unwrap();
    assert_eq!(parsed.frame_type, FrameType::Data);
    assert_eq!(parsed.session_id, ID);
    assert_eq!(parsed.packet_number, 0x0102);
    assert_eq!(parsed.body, [7; 20]);
}

#[test]
fn invalid_frames_are_dropped() {
    let valid = data_frame(20);
    // Everything except Session ID and Packet Number has a fixed value.
    for position in (0..12).chain(36..40) {
        let mut frame = valid.clone();
        frame[position] ^= 0xFF;
        assert_eq!(Frame::parse(&frame), None, "byte {position}");
    }
    for size in 0..valid.len() {
        assert_eq!(Frame::parse(&valid[..size]), None, "{size} bytes");
    }
    assert!(Frame::parse(&data_frame(16)).is_some());
    assert_eq!(Frame::parse(&data_frame(15)), None);
    assert!(Frame::parse(&data_frame(MAX_FRAME_SIZE - 40)).is_some());
    assert_eq!(Frame::parse(&data_frame(MAX_FRAME_SIZE - 39)), None);
}

#[test]
fn handshake_frames_have_fixed_sizes() {
    for (frame_type, size) in [
        (FrameType::HandshakeInit, 168),
        (FrameType::HandshakeResponse, 88),
        (FrameType::HandshakeRetry, 72),
    ] {
        let frame = encode_frame(frame_type, &ID, &[&vec![0; size - 40]]);
        assert_eq!(frame.len(), size);
        assert!(Frame::parse(&frame).is_some());

        let longer = encode_frame(frame_type, &ID, &[&vec![0; size - 39]]);
        assert_eq!(Frame::parse(&longer), None);

        let mut numbered = frame;
        numbered[35] = 1;
        assert_eq!(Frame::parse(&numbered), None);
    }
}

#[test]
fn control_messages_round_trip() {
    let config = SessionConfig {
        virtual_ip: Ipv4Addr::new(10, 77, 0, 2),
        routes: vec![Route {
            network: Ipv4Addr::new(10, 77, 0, 0),
            prefix_length: 24,
        }],
        dns_servers: vec![Ipv4Addr::new(10, 77, 0, 1)],
    };
    for message in [
        ControlMessage::SessionFinish,
        ControlMessage::SessionAccept(config),
        ControlMessage::Ping,
        ControlMessage::Pong,
    ] {
        assert_eq!(ControlMessage::decode(&message.encode()), Ok(Some(message)));
    }
}

#[test]
fn unknown_control_messages_respect_the_mandatory_flag() {
    let unknown = |flags| [0, 99, 1, flags, 0, 0, 0, 0];
    assert_eq!(ControlMessage::decode(&unknown(0)), Ok(None));
    assert_eq!(ControlMessage::decode(&unknown(1)), Err(UnsupportedMessage));
    assert_eq!(ControlMessage::decode(&[0, 3, 1]), Ok(None));
    // The payload length must match.
    assert_eq!(ControlMessage::decode(&[0, 3, 1, 0, 0, 0, 0, 5]), Ok(None));
}

#[test]
fn invalid_route_is_rejected() {
    let message = ControlMessage::SessionAccept(SessionConfig {
        virtual_ip: Ipv4Addr::LOCALHOST,
        routes: vec![Route {
            network: Ipv4Addr::LOCALHOST,
            prefix_length: 33,
        }],
        dns_servers: vec![],
    });
    assert_eq!(
        ControlMessage::decode(&message.encode()),
        Err(UnsupportedMessage)
    );
}
