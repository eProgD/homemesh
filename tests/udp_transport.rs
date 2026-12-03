use std::io::ErrorKind;
use std::time::Duration;

use homemesh::protocol::MAX_FRAME_SIZE;
use homemesh::transport::UdpTransport;
use tokio::net::UdpSocket;
use tokio::time::{sleep, timeout};

const TIMEOUT: Duration = Duration::from_secs(5);

async fn connected_pair() -> (UdpTransport, UdpSocket) {
    let peer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let transport = UdpTransport::connect(peer.local_addr().unwrap())
        .await
        .unwrap();
    (transport, peer)
}

/// Makes the peer wait for a datagram and answer with each of `replies`.
async fn reply(peer: &UdpSocket, replies: &[&[u8]]) {
    let mut buffer = [0; 2000];
    let (_, sender) = timeout(TIMEOUT, peer.recv_from(&mut buffer))
        .await
        .unwrap()
        .unwrap();
    for data in replies {
        peer.send_to(data, sender).await.unwrap();
    }
}

#[tokio::test]
async fn exchanges_frames() {
    let (transport, peer) = connected_pair().await;
    transport.send(b"ping").await.unwrap();
    reply(&peer, &[b"pong"]).await;
    assert_eq!(
        timeout(TIMEOUT, transport.recv()).await.unwrap().unwrap(),
        b"pong"
    );
}

#[tokio::test]
async fn survives_peer_restart() {
    let (transport, peer) = connected_pair().await;
    let address = peer.local_addr().unwrap();
    drop(peer);

    let scenario = async {
        for _ in 0..3 {
            // Linux may report the ICMP error of the previous datagram here.
            let _ = transport.send(b"lost").await;
            sleep(Duration::from_millis(50)).await;
        }
        let peer = UdpSocket::bind(address).await.unwrap();
        transport.send(b"ping").await.unwrap();
        reply(&peer, &[b"pong"]).await;
    };
    // recv stays pending during the whole outage.
    let (frame, ()) = tokio::join!(timeout(TIMEOUT, transport.recv()), scenario);
    assert_eq!(frame.unwrap().unwrap(), b"pong");
}

#[tokio::test]
async fn rejects_invalid_frame_sizes() {
    let (transport, _peer) = connected_pair().await;
    transport.send(&[0; MAX_FRAME_SIZE]).await.unwrap();
    for size in [0, MAX_FRAME_SIZE + 1] {
        let error = transport.send(&vec![0; size]).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
    }
}

#[tokio::test]
async fn skips_invalid_datagrams() {
    let (transport, peer) = connected_pair().await;
    transport.send(b"ping").await.unwrap();
    let largest = [7; MAX_FRAME_SIZE];
    reply(
        &peer,
        &[
            b"",
            &[0; MAX_FRAME_SIZE + 1],
            &[0; MAX_FRAME_SIZE + 100],
            &largest,
        ],
    )
    .await;
    assert_eq!(
        timeout(TIMEOUT, transport.recv()).await.unwrap().unwrap(),
        largest
    );
}
