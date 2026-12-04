//! Virtual network interface of the Gateway.

use std::io;
use std::sync::Arc;
use std::thread;

use homemesh::protocol::{GATEWAY_IP, MAX_PACKET_SIZE, VPN_PREFIX_LENGTH};
use tokio::sync::mpsc::{Receiver, channel, error::TrySendError};
use tun_rs::{DeviceBuilder, SyncDevice};

/// The firewall rules in `deploy/homemesh.nft` refer to this name.
const NAME: &str = "homemesh";
const QUEUE_SIZE: usize = 256;

pub struct Adapter(Arc<SyncDevice>);

impl Adapter {
    /// Also returns the packets that Linux sends through the interface. The channel closes
    /// if the interface fails.
    pub fn create() -> io::Result<(Self, Receiver<Vec<u8>>)> {
        let device = DeviceBuilder::new()
            .name(NAME)
            .mtu(MAX_PACKET_SIZE as u16)
            .ipv4(GATEWAY_IP, VPN_PREFIX_LENGTH, None)
            .build_sync()?;
        let device = Arc::new(device);

        let (sender, packets) = channel(QUEUE_SIZE);
        let reader = device.clone();
        thread::spawn(move || {
            let mut buffer = [0; MAX_PACKET_SIZE];
            loop {
                let size = match reader.recv(&mut buffer) {
                    Ok(size) => size,
                    Err(error) => {
                        eprintln!("Virtual interface failed: {error}");
                        return;
                    }
                };
                // When the queue is full, the packet is dropped like on any busy link.
                if let Err(TrySendError::Closed(_)) = sender.try_send(buffer[..size].to_vec()) {
                    return;
                }
            }
        });
        Ok((Self(device), packets))
    }

    /// Passes a packet to Linux. It is dropped if the interface cannot take it.
    pub fn deliver(&self, packet: &[u8]) {
        let _ = self.0.send(packet);
    }
}
