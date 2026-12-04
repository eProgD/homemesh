//! Client for testing a Gateway from any computer. It pings addresses through the VPN without
//! creating a virtual interface.
//!
//! Usage: `cargo run --example test_client -- <gateway host:port> <gateway key> <address>...`
//!
//! Without arguments it prints its public key for the Gateway settings.
//! Its key is stored unprotected in the target directory. Revoke it after testing.

use std::error::Error;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};
use std::{env, fs};

use homemesh::client::{Event, run};
use homemesh::crypto::{Keypair, decode_key, encode_key};
use homemesh::protocol::MAX_PACKET_SIZE;
use homemesh::session::Client;
use tokio::sync::mpsc;
use tokio::time::timeout;

const KEY_FILE: &str = "target/test_client.key";
const TIMEOUT: Duration = Duration::from_secs(3);

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut keys = Keypair::generate();
    match fs::read(KEY_FILE) {
        Ok(stored) if stored.len() == 64 => {
            keys.private.copy_from_slice(&stored[..32]);
            keys.public.copy_from_slice(&stored[32..]);
        }
        _ => fs::write(KEY_FILE, [*keys.private, keys.public].concat())?,
    }
    let arguments: Vec<_> = env::args().skip(1).collect();
    let [gateway, gateway_key, targets @ ..] = arguments.as_slice() else {
        println!("{}", encode_key(&keys.public));
        return Ok(());
    };
    let gateway_key = decode_key(gateway_key).ok_or("invalid Gateway key")?;
    let targets: Vec<Ipv4Addr> = targets
        .iter()
        .map(|t| t.parse())
        .collect::<Result<_, _>>()?;

    let (outgoing, packets) = mpsc::channel(1);
    let (sender, mut events) = mpsc::unbounded_channel();
    let client = run(gateway, Client::new(keys, gateway_key), packets, |event| {
        let _ = sender.send(event);
    });
    let test = async {
        let config = loop {
            match timeout(Duration::from_secs(15), events.recv()).await? {
                Some(Event::Connected(config)) => break config,
                event => println!("{event:?}"),
            }
        };
        println!("Connected: {config:?}");
        let mut failed = false;
        for target in targets {
            for size in [64, MAX_PACKET_SIZE] {
                let started = Instant::now();
                outgoing
                    .send(echo_request(config.virtual_ip, target, size))
                    .await?;
                let reply = async {
                    while let Some(event) = events.recv().await {
                        if matches!(&event, Event::Packet(p) if is_reply(p, target, size)) {
                            break;
                        }
                    }
                };
                let answered = timeout(TIMEOUT, reply).await.is_ok();
                failed |= !answered;
                let result = if answered { "answered" } else { "NO ANSWER" };
                println!("{target}, {size} bytes: {result}, {:?}", started.elapsed());
            }
        }
        if failed {
            Err("some addresses did not answer".into())
        } else {
            Ok(())
        }
    };
    tokio::select! {
        result = test => result,
        () = client => unreachable!(),
    }
}

fn echo_request(source: Ipv4Addr, destination: Ipv4Addr, size: usize) -> Vec<u8> {
    let mut packet = vec![0; size];
    packet[0] = 0x45;
    packet[2..4].copy_from_slice(&(size as u16).to_be_bytes());
    packet[8] = 64; // TTL
    packet[9] = 1; // ICMP
    packet[12..16].copy_from_slice(&source.octets());
    packet[16..20].copy_from_slice(&destination.octets());
    let sum = checksum(&packet[..20]);
    packet[10..12].copy_from_slice(&sum);
    packet[20] = 8; // echo request
    packet[25] = 1; // identifier
    let sum = checksum(&packet[20..]);
    packet[22..24].copy_from_slice(&sum);
    packet
}

fn is_reply(packet: &[u8], from: Ipv4Addr, size: usize) -> bool {
    packet.len() == size && packet[9] == 1 && packet[12..16] == from.octets() && packet[20] == 0
}

/// Internet checksum of an even number of bytes.
fn checksum(bytes: &[u8]) -> [u8; 2] {
    let words = bytes
        .chunks_exact(2)
        .map(|w| u32::from(u16::from_be_bytes([w[0], w[1]])));
    let mut sum: u32 = words.sum();
    while sum > 0xFFFF {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    (!(sum as u16)).to_be_bytes()
}
