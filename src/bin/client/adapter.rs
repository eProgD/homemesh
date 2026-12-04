//! Virtual network interface of the client, provided by Wintun.

use std::io::{self, ErrorKind};
use std::net::Ipv4Addr;
use std::process::Command;
use std::sync::Arc;
use std::{env, thread};

use homemesh::protocol::{MAX_PACKET_SIZE, Route, SessionConfig};
use tokio::sync::mpsc::{Receiver, channel, error::TrySendError};
use tun_rs::{DeviceBuilder, SyncDevice};

/// A fixed identifier makes Windows remember the network between starts.
const GUID: u128 = 0x3f0c1d5e_7a42_4b86_9d13_5c8e2b6f7a90;
const QUEUE_SIZE: usize = 256;
/// The VPN network is 10.77.0.0/24 (RFC-001 section 5).
const VPN_PREFIX_LENGTH: u8 = 24;
/// High, so that a local network with the same addresses is preferred. Otherwise the client
/// could lose its router, or the Gateway itself when it is used at home.
const ROUTE_METRIC: u32 = 9000;

pub struct Adapter {
    device: Arc<SyncDevice>,
    index: u32,
    address: Option<Ipv4Addr>,
    routes: Vec<Route>,
    /// `None` if the current setting is unknown.
    dns_servers: Option<Vec<Ipv4Addr>>,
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
            .build_sync()?;
        let mut adapter = Self {
            index: device.if_index()?,
            device: Arc::new(device),
            address: None,
            routes: vec![],
            dns_servers: None,
        };
        let index = adapter.index;
        netsh(&format!(
            "set subinterface {index} mtu={MAX_PACKET_SIZE} store=active"
        ))?;
        // Windows may remember the servers from the previous start.
        adapter.set_dns_servers(&[])?;

        let (sender, packets) = channel(QUEUE_SIZE);
        let reader = adapter.device.clone();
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
        Ok((adapter, packets))
    }

    /// Changes only the settings that differ, so that open connections survive.
    pub fn apply(&mut self, config: &SessionConfig) -> io::Result<()> {
        if config.routes.iter().any(|route| route.prefix_length == 0) {
            let message = "full-tunnel mode is not supported yet";
            return Err(io::Error::new(ErrorKind::Unsupported, message));
        }
        if self.address != Some(config.virtual_ip) {
            self.device
                .set_network_address(config.virtual_ip, VPN_PREFIX_LENGTH, None)?;
            self.address = Some(config.virtual_ip);
        }
        let index = self.index;
        for route in self.routes.clone() {
            if !config.routes.contains(&route) {
                let prefix = format!("{}/{}", route.network, route.prefix_length);
                netsh(&format!("delete route {prefix} {index} store=active"))?;
                self.routes.retain(|other| *other != route);
            }
        }
        for route in &config.routes {
            if !self.routes.contains(route) {
                let prefix = format!("{}/{}", route.network, route.prefix_length);
                netsh(&format!(
                    "add route {prefix} {index} metric={ROUTE_METRIC} store=active"
                ))?;
                self.routes.push(*route);
            }
        }
        self.set_dns_servers(&config.dns_servers)
    }

    /// Without servers, Windows uses those of the other networks.
    pub fn set_dns_servers(&mut self, servers: &[Ipv4Addr]) -> io::Result<()> {
        if self.dns_servers.as_deref() == Some(servers) {
            return Ok(());
        }
        self.dns_servers = None;
        let index = self.index;
        // Without `validate=no`, Windows waits for an answer from the server.
        netsh(&format!(
            "set dnsservers {index} static none register=none validate=no"
        ))?;
        for server in servers {
            netsh(&format!("add dnsservers {index} {server} validate=no"))?;
        }
        self.dns_servers = Some(servers.to_vec());
        Ok(())
    }

    /// Passes a packet to Windows. It is dropped if the interface cannot take it.
    pub fn deliver(&self, packet: &[u8]) {
        let _ = self.device.try_send(packet);
    }
}

/// Runs `netsh` directly: a shell would look for it in the current directory first.
fn netsh(command: &str) -> io::Result<()> {
    let output = Command::new("netsh")
        .args(["interface", "ipv4"])
        .args(command.split(' '))
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    // The output is in the language and encoding of the console, so it is not shown.
    let message = format!("`netsh interface ipv4 {command}` failed");
    Err(io::Error::other(message))
}
