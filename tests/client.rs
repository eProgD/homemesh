//! The client connects to a Gateway session over real UDP sockets.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use homemesh::client::{Event, run};
use homemesh::crypto::{Keypair, decode_key, encode_key};
use homemesh::gateway;
use homemesh::protocol::{GATEWAY_IP, SessionConfig};
use homemesh::session::{Client, Gateway};
use homemesh::transport::UdpServer;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};

#[tokio::test]
async fn carries_packets_through_a_gateway_that_starts_later() {
    let (gateway_keys, client_keys) = (Keypair::generate(), Keypair::generate());
    let config = SessionConfig {
        virtual_ip: Ipv4Addr::new(10, 77, 0, 2),
        routes: vec![],
        dns_servers: vec![],
    };
    let devices = [(client_keys.public, config.clone())];
    let session = Client::new(client_keys, gateway_keys.public);
    let gateway = Gateway::new(gateway_keys, devices, Instant::now()).unwrap();

    let address = {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        socket.local_addr().unwrap()
    };
    let serve = async {
        sleep(Duration::from_millis(500)).await;
        let server = UdpServer::bind(address).await.unwrap();
        let (to_client, packets) = mpsc::channel(1);
        // Every packet is returned to its sender.
        let echo = |mut packet: Vec<u8>| {
            let (source, destination) = packet[12..20].split_at_mut(4);
            source.swap_with_slice(destination);
            to_client.try_send(packet).unwrap();
        };
        gateway::run(&server, gateway, packets, echo).await.unwrap();
    };
    let (sender, mut events) = mpsc::unbounded_channel();
    let target = address.to_string();
    let (outgoing, packets) = mpsc::channel(1);
    let client = run(&target, session, packets, |event| {
        sender.send(event).unwrap()
    });

    let scenario = async {
        let event = events.recv().await.unwrap();
        assert!(matches!(event, Event::Connected(received) if received == config));

        let mut packet = vec![0; 100];
        packet[0] = 0x45;
        packet[12..16].copy_from_slice(&config.virtual_ip.octets());
        packet[16..20].copy_from_slice(&GATEWAY_IP.octets());
        outgoing.send(packet.clone()).await.unwrap();
        packet[12..16].copy_from_slice(&GATEWAY_IP.octets());
        packet[16..20].copy_from_slice(&config.virtual_ip.octets());
        let event = events.recv().await.unwrap();
        assert!(matches!(event, Event::Packet(received) if received == packet));
    };
    tokio::select! {
        result = timeout(Duration::from_secs(10), scenario) => result.unwrap(),
        () = client => unreachable!(),
        _ = serve => unreachable!(),
    }
}

#[test]
fn keys_are_written_as_hexadecimal() {
    let mut key = [0; 32];
    key[0] = 0xAB;
    key[31] = 0x01;
    let text = encode_key(&key);
    assert_eq!(text, format!("ab{}01", "00".repeat(30)));
    assert_eq!(decode_key(&text), Some(key));
    assert_eq!(decode_key(&text.to_uppercase()), Some(key));
    assert_eq!(decode_key(&text[1..]), None);
    assert_eq!(decode_key(&text.replace("ab", "+b")), None);
    assert_eq!(decode_key(&"я".repeat(32)), None);
}
