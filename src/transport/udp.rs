use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

use tokio::net::{ToSocketAddrs, UdpSocket, lookup_host};

use crate::protocol::MAX_FRAME_SIZE;

/// UDP socket connected to one peer, carrying one frame per datagram.
///
/// `send` and `recv` may run concurrently. Dropping the transport closes it.
pub struct UdpTransport {
    socket: UdpSocket,
}

impl UdpTransport {
    /// Success means the socket is ready, not that the peer is reachable.
    pub async fn connect(remote: impl ToSocketAddrs) -> io::Result<Self> {
        let mut result = Err(io::Error::new(ErrorKind::NotFound, "host has no addresses"));
        for address in lookup_host(remote).await? {
            result = Self::connect_to(address).await;
            if result.is_ok() {
                break;
            }
        }
        result
    }

    async fn connect_to(remote: SocketAddr) -> io::Result<Self> {
        let local: SocketAddr = match remote {
            SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
            SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
        };
        let socket = UdpSocket::bind(local).await?;
        socket.connect(remote).await?;
        Ok(Self { socket })
    }

    /// An error concerns this frame only; the transport stays usable.
    pub async fn send(&self, frame: &[u8]) -> io::Result<()> {
        check_size(frame)?;
        self.socket.send(frame).await.map(drop)
    }

    /// Waits for the next frame, skipping empty and oversized datagrams.
    pub async fn recv(&self) -> io::Result<Vec<u8>> {
        // The extra byte tells an oversized datagram from one of the maximum size.
        let mut frame = vec![0; MAX_FRAME_SIZE + 1];
        loop {
            match self.socket.recv(&mut frame).await {
                Ok(size) if (1..=MAX_FRAME_SIZE).contains(&size) => {
                    frame.truncate(size);
                    return Ok(frame);
                }
                Ok(_) => {}
                Err(error) if is_transient(&error) => {}
                Err(error) => return Err(error),
            }
        }
    }
}

/// UDP socket of the Gateway, shared by all clients. One datagram carries one frame.
pub struct UdpServer {
    socket: UdpSocket,
}

impl UdpServer {
    pub async fn bind(address: SocketAddr) -> io::Result<Self> {
        let socket = UdpSocket::bind(address).await?;
        Ok(Self { socket })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// An error concerns this frame only; the server stays usable.
    pub async fn send(&self, frame: &[u8], to: SocketAddr) -> io::Result<()> {
        check_size(frame)?;
        self.socket.send_to(frame, to).await.map(drop)
    }

    /// Waits for the next frame, skipping empty and oversized datagrams.
    pub async fn recv(&self) -> io::Result<(Vec<u8>, SocketAddr)> {
        let mut frame = vec![0; MAX_FRAME_SIZE + 1];
        loop {
            match self.socket.recv_from(&mut frame).await {
                Ok((size, from)) if (1..=MAX_FRAME_SIZE).contains(&size) => {
                    frame.truncate(size);
                    return Ok((frame, from));
                }
                Ok(_) => {}
                Err(error) if is_transient(&error) => {}
                Err(error) => return Err(error),
            }
        }
    }
}

fn check_size(frame: &[u8]) -> io::Result<()> {
    if frame.is_empty() || frame.len() > MAX_FRAME_SIZE {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid frame size",
        ));
    }
    Ok(())
}

/// ICMP errors caused by earlier sends are unauthenticated and the peer may come back,
/// so they must not end the connection.
fn is_transient(error: &io::Error) -> bool {
    // Windows reports a datagram larger than the buffer as an error, Linux truncates it.
    const WSAEMSGSIZE: i32 = 10040;
    matches!(
        error.kind(),
        ErrorKind::ConnectionRefused
            | ErrorKind::ConnectionReset
            | ErrorKind::NetworkUnreachable
            | ErrorKind::HostUnreachable
    ) || (cfg!(windows) && error.raw_os_error() == Some(WSAEMSGSIZE))
}
