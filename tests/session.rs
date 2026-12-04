//! Client and Gateway sessions connected in memory, with simulated time.

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use homemesh::crypto::{Keypair, PublicKey};
use homemesh::protocol::{Frame, FrameType, GATEWAY_IP, Route, SessionConfig};
use homemesh::session::{Client, ClientEvent, Gateway, GatewayEvent};

const CLIENT_IP: Ipv4Addr = Ipv4Addr::new(10, 77, 0, 2);

fn address(port: u16) -> SocketAddr {
    (Ipv4Addr::new(203, 0, 113, 5), port).into()
}

fn config(virtual_ip: Ipv4Addr) -> SessionConfig {
    SessionConfig {
        virtual_ip,
        routes: vec![],
        dns_servers: vec![],
    }
}

/// Minimal IPv4 packet with a one-byte payload.
fn packet(source: Ipv4Addr, destination: Ipv4Addr, payload: u8) -> Vec<u8> {
    let mut packet = vec![0; 21];
    packet[0] = 0x45;
    packet[12..16].copy_from_slice(&source.octets());
    packet[16..20].copy_from_slice(&destination.octets());
    packet[20] = payload;
    packet
}

fn reply(event: Option<GatewayEvent>) -> Vec<u8> {
    match event {
        Some(GatewayEvent::Reply(frame)) => frame,
        other => panic!("expected a reply, got {other:?}"),
    }
}

struct World {
    now: Instant,
    gateway_keys: Keypair,
    client_keys: Keypair,
    gateway: Gateway,
    client: Client,
}

impl World {
    fn new() -> Self {
        let now = Instant::now();
        let (gateway_keys, client_keys) = (Keypair::generate(), Keypair::generate());
        Self {
            now,
            gateway: new_gateway(&gateway_keys, client_keys.public, now),
            client: Client::new(client_keys.clone(), gateway_keys.public),
            gateway_keys,
            client_keys,
        }
    }

    fn connected() -> Self {
        let mut world = Self::new();
        assert_eq!(world.run(), [ClientEvent::Connected(config(CLIENT_IP))]);
        world
    }

    fn advance(&mut self, seconds: u64) {
        self.now += Duration::from_secs(seconds);
    }

    /// Delivers everything the client wants to send, and the replies.
    fn run(&mut self) -> Vec<ClientEvent> {
        let mut never = || false;
        self.run_with_loss(&mut never)
    }

    fn run_with_loss(&mut self, lost: &mut dyn FnMut() -> bool) -> Vec<ClientEvent> {
        let mut events = vec![];
        while let Some(frame) = self.client.poll(self.now) {
            if lost() {
                continue;
            }
            let event = self.gateway.handle(self.now, address(1), &frame);
            if let Some(GatewayEvent::Reply(reply)) = event {
                if !lost() {
                    events.extend(self.client.handle(self.now, &reply));
                }
            }
        }
        events
    }

    /// Sends one packet in each direction.
    fn traffic_flows(&mut self) -> bool {
        let up = packet(CLIENT_IP, GATEWAY_IP, 1);
        let down = packet(GATEWAY_IP, CLIENT_IP, 2);
        let Some(frame) = self.client.send(&up) else {
            return false;
        };
        let received = self.gateway.handle(self.now, address(1), &frame);
        let Some((to, frame)) = self.gateway.send(self.now, &down) else {
            return false;
        };
        received == Some(GatewayEvent::Packet(up))
            && to == address(1)
            && self.client.handle(self.now, &frame) == Some(ClientEvent::Packet(down))
    }
}

fn new_gateway(keys: &Keypair, device: PublicKey, now: Instant) -> Gateway {
    Gateway::new(keys.clone(), [(device, config(CLIENT_IP))], now).unwrap()
}

#[test]
fn connects_and_carries_packets() {
    let mut world = World::new();
    assert!(!world.client.is_connected());
    assert_eq!(world.client.send(&packet(CLIENT_IP, GATEWAY_IP, 0)), None);
    assert_eq!(world.run(), [ClientEvent::Connected(config(CLIENT_IP))]);
    assert!(world.traffic_flows());
}

#[test]
fn recovers_from_any_lost_handshake_frame() {
    // INIT, RESP, FINISH and ACCEPT, alone and in every combination.
    for pattern in 0..16u32 {
        let mut world = World::new();
        let mut sent = 0;
        let mut lost = || {
            sent += 1;
            sent <= 4 && pattern >> (sent - 1) & 1 == 1
        };
        for _ in 0..12 {
            world.run_with_loss(&mut lost);
            world.advance(1);
        }
        assert!(world.traffic_flows(), "pattern {pattern:04b}");
    }
}

#[test]
fn strangers_get_no_answer() {
    let mut world = World::new();
    let mut stranger = Client::new(Keypair::generate(), world.gateway_keys.public);
    let init = stranger.poll(world.now).unwrap();
    assert_eq!(world.gateway.handle(world.now, address(2), &init), None);

    // A client that trusts another gateway key cannot talk to this gateway.
    let mut deceived = Client::new(world.client_keys.clone(), Keypair::generate().public);
    let init = deceived.poll(world.now).unwrap();
    assert_eq!(world.gateway.handle(world.now, address(2), &init), None);
}

#[test]
fn modified_init_gets_no_answer() {
    let mut world = World::new();
    let init = world.client.poll(world.now).unwrap();
    // Bytes 40 to 71 are the cookie, which is ignored without load.
    for position in (0..40).chain(72..init.len()) {
        let mut modified = init.clone();
        modified[position] ^= 1;
        world.advance(1);
        assert_eq!(world.gateway.handle(world.now, address(1), &modified), None);
    }
}

#[test]
fn forged_response_does_not_break_the_handshake() {
    let mut world = World::new();
    let init = world.client.poll(world.now).unwrap();
    let response = reply(world.gateway.handle(world.now, address(1), &init));
    for position in 40..response.len() {
        let mut forged = response.clone();
        forged[position] ^= 1;
        assert_eq!(world.client.handle(world.now, &forged), None);
        assert_eq!(world.client.poll(world.now), None);
    }
    world.client.handle(world.now, &response);
    assert_eq!(world.run(), [ClientEvent::Connected(config(CLIENT_IP))]);
}

#[test]
fn modified_and_replayed_frames_are_dropped() {
    let mut world = World::connected();
    let data = packet(CLIENT_IP, GATEWAY_IP, 1);
    let frame = world.client.send(&data).unwrap();
    for position in 0..frame.len() {
        let mut modified = frame.clone();
        modified[position] ^= 1;
        assert_eq!(world.gateway.handle(world.now, address(1), &modified), None);
    }
    let event = world.gateway.handle(world.now, address(1), &frame);
    assert_eq!(event, Some(GatewayEvent::Packet(data)));
    assert_eq!(world.gateway.handle(world.now, address(1), &frame), None);
}

#[test]
fn reordered_frames_are_accepted() {
    let mut world = World::connected();
    let frames: Vec<_> = (0..100)
        .map(|i| {
            world
                .client
                .send(&packet(CLIENT_IP, GATEWAY_IP, i))
                .unwrap()
        })
        .collect();
    for frame in frames.iter().rev() {
        let event = world.gateway.handle(world.now, address(1), frame);
        assert!(matches!(event, Some(GatewayEvent::Packet(_))));
    }
}

#[test]
fn replayed_init_does_not_disturb_the_session() {
    let mut world = World::new();
    let mut earlier = Client::new(world.client_keys.clone(), world.gateway_keys.public);
    let recorded = earlier.poll(world.now).unwrap();
    world.run();
    reply(world.gateway.handle(world.now, address(9), &recorded));
    assert!(world.traffic_flows());
}

#[test]
fn late_finish_of_an_abandoned_attempt_is_ignored() {
    let mut world = World::new();
    let mut abandoned = Client::new(world.client_keys.clone(), world.gateway_keys.public);
    let init = abandoned.poll(world.now).unwrap();
    let response = reply(world.gateway.handle(world.now, address(1), &init));
    abandoned.handle(world.now, &response);
    let late_finish = abandoned.poll(world.now).unwrap();

    world.run();
    assert_eq!(
        world.gateway.handle(world.now, address(1), &late_finish),
        None
    );
    assert!(world.traffic_flows());
}

#[test]
fn renews_the_session_without_interruption() {
    let mut world = World::connected();
    let mut renewals = 0;
    for _ in 0..4 * 60 * 60 / 5 {
        world.advance(5);
        renewals += world.run().len();
        assert!(world.traffic_flows());
    }
    assert_eq!(renewals, 4);
}

#[test]
fn replaced_session_accepts_frames_for_a_while() {
    let mut world = World::connected();
    let mut delayed = || {
        let data = packet(CLIENT_IP, GATEWAY_IP, 1);
        world.client.send(&data).unwrap()
    };
    let (soon, late) = (delayed(), delayed());
    // A restarted client replaces the session.
    world.client = Client::new(world.client_keys.clone(), world.gateway_keys.public);
    world.run();
    world.advance(29);
    let event = world.gateway.handle(world.now, address(1), &soon);
    assert!(matches!(event, Some(GatewayEvent::Packet(_))));
    world.advance(1);
    assert_eq!(world.gateway.handle(world.now, address(1), &late), None);
}

#[test]
fn reconnects_after_a_gateway_restart() {
    let mut world = World::connected();
    world.gateway = new_gateway(&world.gateway_keys, world.client_keys.public, world.now);
    let mut seconds = 0;
    while !world.traffic_flows() {
        world.advance(1);
        world.run();
        seconds += 1;
        assert!(seconds <= 31, "still disconnected");
    }
}

#[test]
fn client_cannot_use_a_foreign_source_address() {
    let mut world = World::connected();
    let spoofed = packet(Ipv4Addr::new(10, 77, 0, 3), GATEWAY_IP, 1);
    let frame = world.client.send(&spoofed).unwrap();
    assert_eq!(world.gateway.handle(world.now, address(1), &frame), None);
}

#[test]
fn client_reaches_only_its_permitted_networks() {
    let mut world = World::new();
    let mut config = config(CLIENT_IP);
    config.routes.push(Route {
        network: Ipv4Addr::new(192, 168, 1, 0),
        prefix_length: 24,
    });
    let devices = [(world.client_keys.public, config)];
    world.gateway = Gateway::new(world.gateway_keys.clone(), devices, world.now).unwrap();
    world.run();

    let mut reaches = |destination: [u8; 4]| {
        let packet = packet(CLIENT_IP, destination.into(), 1);
        let frame = world.client.send(&packet).unwrap();
        let event = world.gateway.handle(world.now, address(1), &frame);
        event == Some(GatewayEvent::Packet(packet))
    };
    assert!(reaches(GATEWAY_IP.octets()));
    assert!(reaches([192, 168, 1, 0]));
    assert!(reaches([192, 168, 1, 255]));
    assert!(!reaches([192, 168, 2, 0]));
    assert!(!reaches([10, 77, 0, 3]));
    assert!(!reaches([8, 8, 8, 8]));
}

#[test]
fn gateway_follows_the_client_to_a_new_address() {
    let mut world = World::connected();
    let frame = world
        .client
        .send(&packet(CLIENT_IP, GATEWAY_IP, 1))
        .unwrap();
    world.gateway.handle(world.now, address(2), &frame);
    let down = packet(GATEWAY_IP, CLIENT_IP, 2);
    assert_eq!(world.gateway.send(world.now, &down).unwrap().0, address(2));
}

#[test]
fn requires_a_cookie_under_load() {
    let mut world = World::new();
    let flood = |world: &mut World| {
        for _ in 0..30 {
            let mut other = Client::new(Keypair::generate(), world.gateway_keys.public);
            let init = other.poll(world.now).unwrap();
            world.gateway.handle(world.now, address(3), &init);
        }
    };
    flood(&mut world);
    let init = world.client.poll(world.now).unwrap();
    let retry = reply(world.gateway.handle(world.now, address(1), &init));
    assert_eq!(
        Frame::parse(&retry).unwrap().frame_type,
        FrameType::HandshakeRetry
    );
    assert_eq!(world.client.handle(world.now, &retry), None);
    // A retry alone must not make the client send anything.
    assert_eq!(world.client.poll(world.now), None);

    world.advance(1);
    flood(&mut world);
    let init = world.client.poll(world.now).unwrap();
    // The cookie is valid only for the address it was issued to.
    let elsewhere = reply(world.gateway.handle(world.now, address(2), &init));
    assert_eq!(
        Frame::parse(&elsewhere).unwrap().frame_type,
        FrameType::HandshakeRetry
    );
    let response = reply(world.gateway.handle(world.now, address(1), &init));
    world.client.handle(world.now, &response);
    assert_eq!(world.run(), [ClientEvent::Connected(config(CLIENT_IP))]);
}

#[test]
fn rejects_ambiguous_device_lists() {
    let keys = [Keypair::generate(), Keypair::generate()];
    let create = |devices: [(PublicKey, SessionConfig); 2]| {
        Gateway::new(keys[0].clone(), devices, Instant::now()).is_ok()
    };
    let other_ip = Ipv4Addr::new(10, 77, 0, 3);
    let (a, b) = (keys[0].public, keys[1].public);
    assert!(create([(a, config(CLIENT_IP)), (b, config(other_ip))]));
    assert!(!create([(a, config(CLIENT_IP)), (b, config(CLIENT_IP))]));
    assert!(!create([(a, config(CLIENT_IP)), (a, config(other_ip))]));
}
