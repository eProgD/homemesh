//! Settings file with the device registry.

use std::error::Error;
use std::net::Ipv4Addr;

use homemesh::crypto::{PublicKey, decode_key};
use homemesh::protocol::{GATEWAY_IP, Route, SessionConfig, VPN_PREFIX_LENGTH};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    /// Networks that devices may access, unless a device has its own list.
    routes: Vec<String>,
    dns_servers: Vec<Ipv4Addr>,
    #[serde(default, rename = "device")]
    devices: Vec<Device>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Device {
    name: String,
    key: String,
    ip: Ipv4Addr,
    routes: Option<Vec<String>>,
    #[serde(default)]
    revoked: bool,
}

/// Returns the devices that may connect.
pub fn parse(text: &str) -> Result<Vec<(PublicKey, SessionConfig)>, Box<dyn Error>> {
    let config: Config = toml::from_str(text)?;
    let mut devices = vec![];
    for device in config.devices.iter().filter(|device| !device.revoked) {
        let name = &device.name;
        let key = decode_key(&device.key)
            .ok_or_else(|| format!("key of {name} must be 64 hexadecimal digits"))?;
        let vpn = Route {
            network: GATEWAY_IP,
            prefix_length: VPN_PREFIX_LENGTH,
        };
        // The first and the last address of a network do not belong to any device.
        let usable = vpn.contains(device.ip) && !matches!(device.ip.octets()[3], 0 | 255);
        if !usable || device.ip == GATEWAY_IP {
            return Err(format!("ip of {name} must be from 10.77.0.2 to 10.77.0.254").into());
        }
        let routes = device.routes.as_ref().unwrap_or(&config.routes);
        let session = SessionConfig {
            virtual_ip: device.ip,
            routes: routes
                .iter()
                .map(|r| parse_route(r))
                .collect::<Result<_, _>>()?,
            dns_servers: config.dns_servers.clone(),
        };
        devices.push((key, session));
    }
    Ok(devices)
}

fn parse_route(text: &str) -> Result<Route, String> {
    let route = text.split_once('/').and_then(|(network, prefix_length)| {
        let route = Route {
            network: network.parse().ok()?,
            prefix_length: prefix_length.parse().ok()?,
        };
        let host_bits = u32::MAX
            .checked_shr(route.prefix_length.into())
            .unwrap_or(0);
        // Full-tunnel mode (a prefix length of zero) is not supported yet.
        let valid =
            (1..=32).contains(&route.prefix_length) && u32::from(route.network) & host_bits == 0;
        valid.then_some(route)
    });
    route.ok_or_else(|| format!("{text} is not a network like 192.168.1.0/24"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(ip: &str, rest: &str) -> String {
        let key = "ab".repeat(32);
        format!("[[device]]\nname = \"laptop\"\nkey = \"{key}\"\nip = \"{ip}\"\n{rest}\n")
    }

    fn parse_devices(devices: &str) -> Result<Vec<(PublicKey, SessionConfig)>, Box<dyn Error>> {
        let common = "routes = [\"192.168.1.0/24\"]\ndns_servers = [\"192.168.1.254\"]\n";
        parse(&format!("{common}{devices}"))
    }

    #[test]
    fn reads_devices() {
        let devices = parse_devices(&device("10.77.0.2", "")).unwrap();
        let home = Route {
            network: Ipv4Addr::new(192, 168, 1, 0),
            prefix_length: 24,
        };
        let expected = SessionConfig {
            virtual_ip: Ipv4Addr::new(10, 77, 0, 2),
            routes: vec![home],
            dns_servers: vec![Ipv4Addr::new(192, 168, 1, 254)],
        };
        assert_eq!(devices, [([0xAB; 32], expected)]);

        let own_routes = parse_devices(&device("10.77.0.2", "routes = []")).unwrap();
        assert_eq!(own_routes[0].1.routes, []);
        assert_eq!(parse_devices("").unwrap(), []);
    }

    #[test]
    fn revoked_devices_are_left_out() {
        let devices = parse_devices(&device("10.77.0.2", "revoked = true")).unwrap();
        assert_eq!(devices, []);
    }

    #[test]
    fn rejects_invalid_settings() {
        for ip in ["10.77.0.0", "10.77.0.1", "10.77.0.255", "10.77.1.2"] {
            assert!(parse_devices(&device(ip, "")).is_err(), "{ip}");
        }
        for route in ["192.168.1.1/24", "0.0.0.0/0", "10.0.0.0/33", "10.0.0.0"] {
            let routes = format!("routes = [\"{route}\"]");
            assert!(
                parse_devices(&device("10.77.0.2", &routes)).is_err(),
                "{route}"
            );
        }
        assert!(parse_devices(&device("10.77.0.2", "revokd = true")).is_err());
        assert!(
            parse_devices("[[device]]\nname = \"a\"\nkey = \"1\"\nip = \"10.77.0.2\"").is_err()
        );
    }

    #[test]
    fn shipped_example_is_valid() {
        assert_eq!(
            parse(include_str!("../../../deploy/gateway.toml")).unwrap(),
            []
        );
    }
}
