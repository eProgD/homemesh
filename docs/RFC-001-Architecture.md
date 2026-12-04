# RFC-001: System Architecture

**Project:** HomeMesh  
**Status:** Draft 0.1  
**Date:** 2026-12-03  
**Language:** Rust  
**Platforms:** Linux Gateway, Windows Client

## 1. Abstract

HomeMesh is a personal, cross-platform virtual networking system. A Linux Gateway hosted on a network with a public IPv4 address provides remote Windows clients with secure access to a private home LAN and, optionally, full-tunnel Internet egress through the Gateway.

The initial topology is centralized star topology. Full mesh and peer-to-peer routing are explicitly out of scope for the MVP.

## 2. Goals

- Securely connect authorized Windows clients to a Linux Gateway.
- Provide access to selected home-LAN subnets.
- Support split-tunnel and full-tunnel routing.
- Support multiple transport implementations behind a stable interface.
- Authenticate devices using cryptographic identities.
- Recover from temporary network failures.
- Keep protocol, cryptography, transport, and OS networking concerns separated.

## 3. Non-goals for MVP

- General-purpose commercial VPN service.
- Dynamic full-mesh peer discovery.
- Traffic inspection or content filtering.
- Custom cryptographic primitives.
- Guaranteed availability on every network.
- A claim that any transport is impossible to identify or block.

## 4. Topology

```text
Windows Client A ----\
Windows Client B -----+---- Internet ---- Linux Gateway ---- Home LAN
Windows Client C ----/
```

The Gateway is the central authority for client authentication, virtual addressing, forwarding, and access control.

## 5. Addressing

Initial proposed VPN subnet:

- VPN network: `10.77.0.0/24`
- Gateway: `10.77.0.1`
- Clients: `10.77.0.2`, `.3`, `.4`, etc.

The home LAN subnet is not yet confirmed. `192.168.1.0/24` is only an example and must be replaced with the actual LAN prefix.

Address allocation must be centrally managed by the Gateway. A client must not be able to spoof another client's assigned virtual source address.

## 6. Routing Modes

### 6.1 Split Tunnel

Route only:
- the HomeMesh VPN subnet;
- explicitly configured home-LAN prefixes.

The client's ordinary Internet traffic continues through its local network.

While connected, the client uses the DNS servers sent by the Gateway for all names. If the Gateway sends none, the client's DNS settings do not change. When the connection is lost, the client returns to its local DNS servers.

If the client's local network has the same addresses as a home-LAN prefix, the local network is preferred.

### 6.2 Full Tunnel

Route IPv4 default traffic through the Gateway. DNS must use a resolver reachable through the tunnel. IPv6 behavior must be explicit: route IPv6 through the tunnel or block IPv6 egress while full tunnel is enabled. Do not silently allow IPv6 leakage. The first version carries IPv4 only (RFC-002 section 10), so it blocks IPv6 egress in full-tunnel mode.

The Gateway performs IP forwarding and NAT for Internet egress. For home-LAN access it also uses NAT, so the LAN router needs no return route, and home devices see clients under the Gateway's address. Connections can be opened only by clients: home devices and other clients cannot reach them.

## 7. System Modules

### 7.1 HMP Core
- Protocol constants and common types.
- Control-message definitions.
- Device/session identifiers.
- Version negotiation and validation.

### 7.2 Crypto Engine
- Device identity keys.
- Peer authentication.
- Noise handshake integration.
- Session key derivation.
- AEAD encryption and decryption.
- Key lifecycle and secure-memory handling.

### 7.3 Session Manager
- Session lifecycle.
- Handshake orchestration.
- Session state and timers.
- Packet-number coordination.
- Replay protection coordination.
- Session teardown and re-establishment.

### 7.4 Transport Layer
- UDP, TCP/TLS, QUIC and Relay adapters.
- Asynchronous I/O.
- Transport health and reconnect.
- Transport selection and switching.

### 7.5 Virtual Network Layer
- Windows Wintun adapter.
- Linux TUN adapter.
- IP packet ingress/egress.
- MTU and route integration.

### 7.6 Gateway
- Device authorization.
- Virtual IP assignment.
- Forwarding and NAT.
- Home-LAN routing.
- Access-control enforcement.

### 7.7 Connection Manager
Coordinates connection establishment and recovery across Session Manager and Transport Manager. It must not duplicate cryptographic or transport responsibilities.

## 8. Device Registry

The Gateway maintains a device registry containing at least:

- Device ID.
- Public identity key.
- Assigned virtual IP.
- Device name.
- Permissions / allowed prefixes.
- Supported protocol version.
- Revocation status.

Unknown or revoked devices must not be admitted.

The registry is a settings file. The public key serves as the Device ID, and the protocol version is not stored, because both sides must have the same one (RFC-002 section 2). The Gateway reads the file when it starts, so a change, including a revocation, takes effect after a restart. Connected clients then reconnect by themselves.

## 9. Technology Baseline

- Rust, built with Cargo.
- Linux and Windows.
- `snow` for Noise IK and traffic encryption (RFC-003).
- Tokio for asynchronous networking.
- Wintun on Windows and TUN on Linux, through `tun-rs`.

Dependency versions are pinned in `Cargo.lock`. Licenses must be checked before adding a dependency.

## 10. Repository Layout

```text
HomeMesh/
├── Cargo.toml
├── AGENTS.md
├── README.md
├── deploy/
├── docs/
├── examples/
├── installer/
├── src/
│   ├── lib.rs
│   ├── protocol/
│   ├── crypto/
│   ├── session/
│   ├── transport/
│   ├── client.rs
│   ├── gateway.rs
│   └── bin/
│       ├── client/
│       ├── gateway/
│       └── relay.rs
└── tests/
```

Modules are created when they are implemented. Platform-specific code lives in the module that needs it: the Wintun interface is in `bin/client/`, the Linux TUN interface in `bin/gateway/`. Firewall rules and the systemd service are in `deploy/`.

## 11. Development Phases

1. Repository foundation and CI.
2. Crypto Engine and protocol test vectors.
3. UDP transport and session establishment.
4. Linux Gateway forwarding.
5. Windows client and Wintun integration.
6. TCP/TLS fallback and transport recovery.
7. Relay and optional QUIC.
8. Security review and reliability testing.

## 12. Security Principles

- No custom cryptographic algorithms.
- Authenticate peers before accepting routed traffic.
- Validate all untrusted network input.
- Enforce packet-size and queue limits.
- Do not log secrets or user payloads.
- Keep device revocation operationally possible.
- Fail closed in full-tunnel mode when configured to prevent direct egress.
- Treat transport availability as an empirical property, not a guarantee.

## 13. Open Questions

- Actual home-LAN subnet and router capabilities.
- Static versus dynamic public IPv4 and DDNS requirement.
- DNS resolver design.
