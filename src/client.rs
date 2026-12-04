//! Connects a client session to the Gateway over the network.

use std::io;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::Receiver;
use tokio::time::{MissedTickBehavior, interval, sleep};

use crate::protocol::SessionConfig;
use crate::session::{Client, ClientEvent, HANDSHAKE_TIMEOUT};
use crate::transport::UdpTransport;

const RETRY_DELAY: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub enum Event {
    /// Also reported when a session replaces the previous one.
    Connected(SessionConfig),
    Disconnected,
    /// An IP packet for the virtual interface.
    Packet(Vec<u8>),
    /// The network or the Gateway's host name is unavailable. The client keeps trying.
    Error(io::Error),
}

/// Keeps the session connected to `gateway` (`host:port`) until the future is dropped.
///
/// `packets` are the IP packets to send. They are dropped while there is no session.
pub async fn run(
    gateway: &str,
    mut session: Client,
    mut packets: Receiver<Vec<u8>>,
    mut on_event: impl FnMut(Event),
) {
    loop {
        // A new socket every time: the Gateway's address or the local network may have changed.
        let result = match UdpTransport::connect(gateway).await {
            Ok(transport) => exchange(&transport, &mut session, &mut packets, &mut on_event).await,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            on_event(Event::Error(error));
        }
        sleep(RETRY_DELAY).await;
    }
}

/// Returns when the session is lost or cannot be established.
async fn exchange(
    transport: &UdpTransport,
    session: &mut Client,
    packets: &mut Receiver<Vec<u8>>,
    on_event: &mut impl FnMut(Event),
) -> io::Result<()> {
    let give_up = Instant::now() + HANDSHAKE_TIMEOUT;
    let mut timer = interval(POLL_INTERVAL);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let was_connected = session.is_connected();
        let now = Instant::now();
        while let Some(frame) = session.poll(now) {
            // A frame that cannot be sent is as good as lost, and the session handles loss.
            let _ = transport.send(&frame).await;
        }
        if !session.is_connected() {
            if was_connected {
                on_event(Event::Disconnected);
                return Ok(());
            }
            if now >= give_up {
                return Ok(());
            }
        }
        tokio::select! {
            _ = timer.tick() => {}
            Some(packet) = packets.recv() => {
                if let Some(frame) = session.send(&packet) {
                    let _ = transport.send(&frame).await;
                }
            }
            datagram = transport.recv() => match session.handle(Instant::now(), &datagram?) {
                Some(ClientEvent::Connected(config)) => on_event(Event::Connected(config)),
                Some(ClientEvent::Packet(packet)) => on_event(Event::Packet(packet)),
                None => {}
            },
        }
    }
}
