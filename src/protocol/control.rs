use std::net::Ipv4Addr;

use prost::Message;

const VERSION: u8 = 1;
const MANDATORY: u8 = 1;
const ENVELOPE_SIZE: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlMessage {
    SessionFinish,
    SessionAccept(SessionConfig),
    Ping,
    Pong,
}

/// Network settings the Gateway assigns to a client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionConfig {
    pub virtual_ip: Ipv4Addr,
    pub routes: Vec<Route>,
    pub dns_servers: Vec<Ipv4Addr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub network: Ipv4Addr,
    pub prefix_length: u8,
}

impl Route {
    pub fn contains(&self, address: Ipv4Addr) -> bool {
        let host_bits = 32 - u32::from(self.prefix_length.min(32));
        let difference = u32::from(self.network) ^ u32::from(address);
        difference.checked_shr(host_bits).unwrap_or(0) == 0
    }
}

/// A mandatory message that this version cannot process: the session must be closed.
#[derive(Debug, PartialEq, Eq)]
pub struct UnsupportedMessage;

#[derive(Message)]
struct AcceptPayload {
    #[prost(fixed32, tag = "1")]
    virtual_ip: u32,
    #[prost(message, repeated, tag = "2")]
    routes: Vec<RoutePayload>,
    #[prost(fixed32, repeated, tag = "3")]
    dns_servers: Vec<u32>,
}

#[derive(Message)]
struct RoutePayload {
    #[prost(fixed32, tag = "1")]
    network: u32,
    #[prost(uint32, tag = "2")]
    prefix_length: u32,
}

impl ControlMessage {
    pub fn encode(&self) -> Vec<u8> {
        let (message_type, payload) = match self {
            Self::SessionFinish => (1u16, Vec::new()),
            Self::SessionAccept(config) => (2, config.encode()),
            Self::Ping => (3, Vec::new()),
            Self::Pong => (4, Vec::new()),
        };
        let mut message = message_type.to_be_bytes().to_vec();
        message.extend([VERSION, MANDATORY]);
        message.extend((payload.len() as u32).to_be_bytes());
        message.extend(payload);
        message
    }

    /// Returns `Ok(None)` for a message that must be ignored.
    pub fn decode(message: &[u8]) -> Result<Option<Self>, UnsupportedMessage> {
        let Some((envelope, payload)) = message.split_at_checked(ENVELOPE_SIZE) else {
            return Ok(None);
        };
        let length = u32::from_be_bytes([envelope[4], envelope[5], envelope[6], envelope[7]]);
        let decoded = if envelope[2] != VERSION || length as usize != payload.len() {
            None
        } else {
            match u16::from_be_bytes([envelope[0], envelope[1]]) {
                1 => Some(Self::SessionFinish),
                2 => SessionConfig::decode(payload).map(Self::SessionAccept),
                3 => Some(Self::Ping),
                4 => Some(Self::Pong),
                _ => None,
            }
        };
        if decoded.is_none() && envelope[3] & MANDATORY != 0 {
            return Err(UnsupportedMessage);
        }
        Ok(decoded)
    }
}

impl SessionConfig {
    fn encode(&self) -> Vec<u8> {
        let routes = self.routes.iter().map(|route| RoutePayload {
            network: route.network.into(),
            prefix_length: route.prefix_length.into(),
        });
        AcceptPayload {
            virtual_ip: self.virtual_ip.into(),
            routes: routes.collect(),
            dns_servers: self.dns_servers.iter().map(|&ip| ip.into()).collect(),
        }
        .encode_to_vec()
    }

    fn decode(payload: &[u8]) -> Option<Self> {
        let payload = AcceptPayload::decode(payload).ok()?;
        let routes = payload.routes.iter().map(|route| {
            let prefix_length = u8::try_from(route.prefix_length).ok()?;
            (prefix_length <= 32).then_some(Route {
                network: route.network.into(),
                prefix_length,
            })
        });
        Some(Self {
            virtual_ip: payload.virtual_ip.into(),
            routes: routes.collect::<Option<_>>()?,
            dns_servers: payload.dns_servers.into_iter().map(Into::into).collect(),
        })
    }
}
