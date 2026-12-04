# RFC-004: Transport Layer

**Project:** HomeMesh  
**Status:** Draft 0.1  
**Date:** 2026-12-03  
**Language:** Rust

## 1. Abstract

Transport Layer transfers HMP frames between Windows clients and the Linux Gateway using multiple network transports.

Responsibilities:
- asynchronous frame delivery;
- UDP, TCP/TLS, QUIC, and Relay adapters;
- transport health monitoring;
- reconnect and failover;
- bounded queues and message-size enforcement;
- transport-specific framing.

Transport does not own HMP cryptographic keys, assign VPN addresses, or inspect decrypted IP payloads.

## 2. Design Principles

### 2.1 Separation of concerns

| Module | Responsibility |
|---|---|
| Crypto Engine | Encryption, authentication, keys |
| Session Manager | HMP session lifecycle |
| Transport Layer | Frame delivery |
| Network Layer | TUN/Wintun and IP packets |
| Gateway | Forwarding, NAT, access control |
| Transport Manager | Transport selection and switching |

### 2.2 Transport independence

The same HMP frame format is used over all transports. Changing transport must not silently change cryptographic state.

### 2.3 Async I/O

Use Tokio for asynchronous I/O. QUIC is implemented through a separately selected QUIC library.

## 3. Architecture

```text
                    HMP Core
                       |
                 Session Manager
                       |
                 Transport Manager
                       |
        +--------------+--------------+
        |              |              |
   UDP Transport  TCP/TLS Transport  QUIC Transport
        |              |              |
        +--------------+--------------+
                       |
                  Relay Transport
                       |
                  Network Socket
```

## 4. Common Types

Frames are opaque byte slices. `MAX_FRAME_SIZE` is 1200 bytes on every transport (RFC-002 section 10). Errors are reported as `std::io::Error`.

## 5. Interfaces

Every transport provides the same operations:

| Operation | Meaning |
|---|---|
| `connect(remote)` | Completes when the transport is ready. For UDP this does not mean that the peer is reachable. |
| `send(&self, frame)` | Sends one frame. Rejects empty and oversized frames. |
| `recv(&self)` | Returns the next frame. |
| drop | Closes the transport. |

`send` and `recv` may run concurrently. Any pending operation is cancelled by dropping its future.

UDP preserves datagram boundaries: one HMP frame is carried in one datagram. TCP is a byte stream, so implementations must not assume that one socket read equals one HMP frame.

## 6. UDP Transport

UDP is the first transport to implement.

Advantages:
- low overhead;
- no TCP head-of-line blocking;
- datagram boundaries.

Limitations:
- packet loss and reordering;
- no delivery guarantee;
- UDP may be unavailable on some paths;
- path MTU constraints.

ICMP unreachable errors reported on the socket while receiving do not close UDP Transport: they are unauthenticated and may be temporary. Peer reachability is determined by health checks (section 10.3).

The Gateway serves all clients through one socket: `send` takes the client's address and `recv` returns it.

UDP Transport forwards HMP frames without changing them. It does not invent a separate reliable-delivery protocol.

The 1200-byte limit is a conservative starting point, not a universal path-MTU guarantee.

No HMP-level fragmentation in MVP. Sending an oversized frame is an error. Empty and oversized incoming datagrams are dropped.

## 7. TCP/TLS Transport

TCP/TLS is an alternative stream transport.

TLS configuration:
- TLS 1.3;
- certificate-chain validation;
- hostname verification;
- no disabled certificate checks;
- documented certificate rotation.

HMP end-to-end cryptographic protection remains active inside TLS.

### 7.1 Framing

Use a four-byte unsigned Big Endian length prefix:

```text
+----------------------+----------------------+
| Frame Length (4 B)   | HMP Frame            |
+----------------------+----------------------+
```

The length excludes the prefix and includes the complete HMP frame. Enforce `MAX_FRAME_SIZE`. Reject malformed or oversized frames before allocating their full buffers.

## 8. QUIC Transport

Add QUIC after UDP and TCP/TLS are operational.

QUIC offers TLS 1.3, congestion control, streams, and optional QUIC Datagram support. Prefer QUIC Datagram for HMP data frames where supported and appropriate. Streams require HMP frame framing.

QUIC does not replace HMP authentication or HMP session keys.

Select a library after evaluating:
- Windows and Linux support;
- Rust API quality;
- QUIC Datagram support;
- license;
- maintenance and security history;
- documentation and integration effort.

## 9. Relay Transport

Relay provides an intermediate forwarding path when direct client-to-Gateway connectivity is unavailable.

```text
Windows Client
      |
      | outbound connection
      v
  Relay Server
      |
      | outbound connection
      v
 Linux Gateway
```

Relay forwards opaque HMP frames and does not decrypt the HMP data plane. It can observe connection metadata, traffic volume, and timing.

Requirements:
- authenticated participants;
- authorized pairing/rendezvous;
- frame-size limits;
- rate limiting;
- connection and idle-time limits;
- bounded queues;
- protection against resource exhaustion;
- no logging of secrets or user payloads.

Relay is a separate deployable component and may run on an independent VPS.

## 10. Transport Manager

Responsibilities:
- maintain available transports;
- probe reachability;
- select an active transport;
- track health;
- reconnect after failures;
- switch transports;
- collect transport metrics.

It must not manage cryptographic keys or implement session authentication.

### 10.1 State machine

```text
Idle -> Probing -> Connecting -> Active
                              -> Degraded
Active -> Degraded -> Switching -> Active
Any state -> Closing -> Closed
Any unrecoverable failure -> Failed
```

### 10.2 Selection policy

Initial preference order:
1. UDP
2. QUIC
3. TCP/TLS
4. Relay

This is a configurable preference, not a claim that a particular transport will be available on every network. Selection should use observed reachability, RTT, loss where measurable, and stability.

### 10.3 Health metrics

Track:
- connection establishment time;
- RTT;
- loss where measurable;
- last successful transmission;
- error count;
- reconnect count;
- active-session duration.

Health checks must be bounded in frequency and traffic volume.

## 11. Switching Semantics

A transport switch must not automatically reset the HMP cryptographic session.

If the session remains valid:
- preserve Session ID;
- preserve directional keys;
- preserve packet-number state;
- preserve replay protection;
- never reuse a nonce;
- account for the new path MTU;
- avoid uncontrolled packet duplication.

If the session cannot be continued, establish a new HMP session with a fresh Noise handshake and fresh keys.

Packet numbers must remain unique in the scope defined by the cryptographic key and nonce construction. If control and data use separate keys, their nonce/counter scopes must be explicitly specified.

## 12. Reconnection

On connection failure:
1. Record a bounded diagnostic error.
2. Close or cancel the failed transport.
3. Evaluate alternate transports.
4. Attempt reconnection with bounded backoff.
5. Notify Session Manager whether migration is possible or a new handshake is required.

Suggested initial backoff:
- initial delay: 1 second;
- exponential growth;
- maximum delay: 30 seconds;
- jitter to avoid synchronized retries.

All values must be configurable.

## 13. Backpressure and Resource Limits

All queues must be bounded. UDP Transport has no queue of its own: `send` waits until the socket accepts the frame, and the operating system drops incoming datagrams that do not fit in the socket buffer.

Enforce:
- maximum frame size;
- maximum queued bytes;
- maximum queued frames;
- maximum concurrent operations;
- cancellation and shutdown behavior.

When a queue is full, wait or return an explicit error. Never allow unbounded buffer growth.

## 14. Technology Stack

| Component | Technology |
|---|---|
| Language | Rust |
| Build and tests | Cargo |
| Async I/O | Tokio |
| TLS | rustls |
| QUIC | separately selected library |
| Diagnostics | structured, secret-free logs |

## 15. Repository Layout

```text
src/transport/
├── mod.rs
├── udp.rs
├── tcp.rs
├── quic.rs
├── relay.rs
└── manager.rs
```

## 16. Testing

### Unit tests
- lifecycle and close;
- size limits;
- framing;
- queue limits;
- cancellation;
- error mapping;
- buffer ownership.

### Integration tests
- Windows Client to Linux Gateway over UDP;
- TCP/TLS;
- QUIC after implementation;
- Client to Relay to Gateway;
- multiple concurrent clients.

### Network simulation
Use Linux `tc netem` to simulate:
- packet loss;
- latency;
- reordering;
- bandwidth constraints;
- temporary outages.

### Reliability tests
- UDP to TCP/TLS failover;
- Relay fallback;
- reconnect after network loss;
- session migration where supported;
- fresh handshake when migration is not possible;
- nonce uniqueness;
- bounded memory during repeated reconnect.

## 17. Security Considerations

- Treat all network input as untrusted.
- HMP authentication and encryption remain mandatory.
- Do not alter encrypted HMP frames.
- Do not log keys or user payloads.
- Enforce all size and resource limits.
- Validate TLS certificates and hostnames.
- Relay must not be trusted with HMP plaintext.
- Multiple transports improve resilience but cannot guarantee availability if all paths are filtered or unavailable.

## 18. Implementation Roadmap

1. UDP transport and tests.
2. TCP/TLS framing and certificate validation.
3. Transport health, reconnect, and failover.
4. Relay server and client adapter.
5. QUIC library evaluation and implementation.
6. Cross-platform integration and fault-injection tests.

## 19. Open Questions

1. Which QUIC library will be selected?
2. How will path MTU be discovered and updated?
3. Is simultaneous multi-transport operation required?
4. Will Relay be included in MVP or added after direct connectivity testing?

**End of RFC-004 — Draft 0.1**
