//! Gateway for testing a client on the same computer. It answers pings to 10.77.0.1.
//!
//! Usage: `cargo run --example test_gateway -- <device public key>`
//!
//! Its key is stored unprotected in the target directory. Never use it for anything else.

use std::error::Error;
use std::net::{Ipv4Addr, UdpSocket};
use std::time::Instant;
use std::{env, fs};

use homemesh::crypto::{Keypair, decode_key, encode_key};
use homemesh::protocol::SessionConfig;
use homemesh::session::{Gateway, GatewayEvent};

const ADDRESS: &str = "127.0.0.1:51900";
const KEY_FILE: &str = "target/test_gateway.key";
const GATEWAY_IP: [u8; 4] = [10, 77, 0, 1];

fn main() -> Result<(), Box<dyn Error>> {
    let device = env::args().nth(1).and_then(|key| decode_key(&key));
    let device = device.ok_or("pass the public key that the client prints")?;

    let mut keys = Keypair::generate();
    match fs::read(KEY_FILE) {
        Ok(stored) if stored.len() == 64 => {
            keys.private.copy_from_slice(&stored[..32]);
            keys.public.copy_from_slice(&stored[32..]);
        }
        _ => fs::write(KEY_FILE, [*keys.private, keys.public].concat())?,
    }
    println!("gateway = \"{ADDRESS}\"");
    println!("gateway_key = \"{}\"", encode_key(&keys.public));

    let config = SessionConfig {
        virtual_ip: Ipv4Addr::new(10, 77, 0, 2),
        routes: vec![],
        dns_servers: vec![],
    };
    let mut gateway = Gateway::new(keys, [(device, config)], Instant::now())?;
    let socket = UdpSocket::bind(ADDRESS)?;
    let mut buffer = [0; 2000];
    loop {
        // Windows reports an error here after the client has been closed.
        let Ok((size, from)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        let now = Instant::now();
        match gateway.handle(now, from, &buffer[..size]) {
            Some(GatewayEvent::Reply(reply)) => {
                let _ = socket.send_to(&reply, from);
            }
            Some(GatewayEvent::Packet(packet)) => {
                let reply = echo_reply(packet).and_then(|reply| gateway.send(now, &reply));
                if let Some((to, frame)) = reply {
                    println!("ping");
                    let _ = socket.send_to(&frame, to);
                }
            }
            None => {}
        }
    }
}

/// Turns an ICMP echo request to the Gateway into the reply.
fn echo_reply(mut packet: Vec<u8>) -> Option<Vec<u8>> {
    let icmp = usize::from(packet.first()? & 0x0F) * 4;
    let is_echo = packet.len() >= icmp + 8 && packet[9] == 1 && packet[icmp] == 8;
    if !is_echo || packet[16..20] != GATEWAY_IP {
        return None;
    }
    // Swapping the addresses does not change the IP checksum.
    packet.copy_within(12..16, 16);
    packet[12..16].copy_from_slice(&GATEWAY_IP);
    // The type changes from 8 to 0, so the ones' complement checksum grows by 0x0800.
    packet[icmp] = 0;
    let checksum = u16::from_be_bytes([packet[icmp + 2], packet[icmp + 3]]);
    let (sum, carry) = checksum.overflowing_add(0x0800);
    packet[icmp + 2..icmp + 4].copy_from_slice(&(sum + u16::from(carry)).to_be_bytes());
    Some(packet)
}
