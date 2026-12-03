//! The client connects to a Gateway session over real UDP sockets.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use homemesh::client::{Event, run};
use homemesh::crypto::{Keypair, decode_key, encode_key};
use homemesh::protocol::SessionConfig;
use homemesh::session::{Client, Gateway, GatewayEvent};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};

#[tokio::test]
async fn connects_to_a_gateway_that_starts_later() {
    let (gateway_keys, client_keys) = (Keypair::generate(), Keypair::generate());
    let config = SessionConfig {
        virtual_ip: Ipv4Addr::new(10, 77, 0, 2),
        routes: vec![],
        dns_servers: vec![],
    };
    let devices = [(client_keys.public, config.clone())];
    let session = Client::new(client_keys, gateway_keys.public);
    let mut gateway = Gateway::new(gateway_keys, devices, Instant::now()).unwrap();

    let address = {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        socket.local_addr().unwrap()
    };
    let serve = async {
        sleep(Duration::from_millis(500)).await;
        let socket = UdpSocket::bind(address).await.unwrap();
        let mut buffer = [0; 2000];
        loop {
            let (size, from) = socket.recv_from(&mut buffer).await.unwrap();
            let event = gateway.handle(Instant::now(), from, &buffer[..size]);
            if let Some(GatewayEvent::Reply(reply)) = event {
                socket.send_to(&reply, from).await.unwrap();
            }
        }
    };
    let (sender, mut events) = mpsc::unbounded_channel();
    let target = address.to_string();
    let client = run(&target, session, move |event| sender.send(event).unwrap());

    let event = tokio::select! {
        event = timeout(Duration::from_secs(10), events.recv()) => event.unwrap().unwrap(),
        _ = client => unreachable!(),
        () = serve => unreachable!(),
    };
    assert!(matches!(event, Event::Connected(received) if received == config));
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
