//! Serves client sessions over the network.

use std::io;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::Receiver;
use tokio::time::{MissedTickBehavior, interval};

use crate::session::{Gateway, GatewayEvent};
use crate::transport::UdpServer;

const CLEANUP_INTERVAL: Duration = Duration::from_secs(5);

/// Runs until the socket fails or the sender of `packets` is dropped.
///
/// `packets` are the IP packets for clients, `on_packet` receives those from clients.
pub async fn run(
    server: &UdpServer,
    mut session: Gateway,
    mut packets: Receiver<Vec<u8>>,
    mut on_packet: impl FnMut(Vec<u8>),
) -> io::Result<()> {
    let mut timer = interval(CLEANUP_INTERVAL);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let outgoing = tokio::select! {
            _ = timer.tick() => {
                session.remove_expired(Instant::now());
                None
            }
            packet = packets.recv() => match packet {
                Some(packet) => session.send(Instant::now(), &packet),
                None => return Ok(()),
            },
            datagram = server.recv() => {
                let (frame, from) = datagram?;
                match session.handle(Instant::now(), from, &frame) {
                    Some(GatewayEvent::Reply(reply)) => Some((from, reply)),
                    Some(GatewayEvent::Packet(packet)) => {
                        on_packet(packet);
                        None
                    }
                    None => None,
                }
            }
        };
        if let Some((to, frame)) = outgoing {
            // A frame that cannot be sent is as good as lost, and the sessions handle loss.
            let _ = server.send(&frame, to).await;
        }
    }
}
