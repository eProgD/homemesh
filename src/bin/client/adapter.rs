//! Virtual network interface of the client, provided by Wintun.

use std::io::{self, ErrorKind};
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::{env, thread};

use homemesh::protocol::MAX_PACKET_SIZE;
use tokio::sync::mpsc::{Receiver, channel, error::TrySendError};
use tun_rs::{DeviceBuilder, SyncDevice};

/// A fixed identifier makes Windows remember the network between starts.
const GUID: u128 = 0x3f0c1d5e_7a42_4b86_9d13_5c8e2b6f7a90;
const QUEUE_SIZE: usize = 256;

pub struct Adapter {
    device: Arc<SyncDevice>,
    address: Option<Ipv4Addr>,
}

impl Adapter {
    /// Also returns the IPv4 packets that Windows sends through the interface.
    pub fn create() -> io::Result<(Self, Receiver<Vec<u8>>)> {
        // A full path, so that Windows does not search other directories for the library.
        let library = env::current_exe()?.with_file_name("wintun.dll");
        if !library.exists() {
            let message = format!("{} is missing", library.display());
            return Err(io::Error::new(ErrorKind::NotFound, message));
        }
        let device = DeviceBuilder::new()
            .name("HomeMesh")
            .device_guid(GUID)
            .wintun_file(library.to_string_lossy().into_owned())
            // IPv6 does not allow an MTU this small, and the VPN carries IPv4 only.
            .mtu_v4(MAX_PACKET_SIZE as u16)
            .build_sync()?;
        let device = Arc::new(device);

        let (sender, packets) = channel(QUEUE_SIZE);
        let reader = device.clone();
        thread::spawn(move || {
            // The interface MTU limits IPv4 packets only.
            let mut buffer = vec![0; 65535];
            loop {
                let size = match reader.recv(&mut buffer) {
                    Ok(size) => size,
                    Err(error) => {
                        eprintln!("Virtual interface failed: {error}");
                        return;
                    }
                };
                let packet = &buffer[..size];
                if packet.first().is_none_or(|byte| byte >> 4 != 4) {
                    continue;
                }
                // When the queue is full, the packet is dropped like on any busy link.
                if let Err(TrySendError::Closed(_)) = sender.try_send(packet.to_vec()) {
                    return;
                }
            }
        });
        let adapter = Self {
            device,
            address: None,
        };
        Ok((adapter, packets))
    }

    /// Does nothing if the address is already set: changing it breaks open connections.
    pub fn set_address(&mut self, address: Ipv4Addr, prefix_length: u8) -> io::Result<()> {
        if self.address != Some(address) {
            self.device
                .set_network_address(address, prefix_length, None)?;
            self.address = Some(address);
        }
        Ok(())
    }

    /// Passes a packet to Windows. It is dropped if the interface cannot take it.
    pub fn deliver(&self, packet: &[u8]) {
        let _ = self.device.try_send(packet);
    }
}
