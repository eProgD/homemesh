# HomeMesh

Personal VPN that connects Windows clients to a Linux Gateway in the home network.

**Status:** early development, there is no working VPN yet.

| Module | State |
|---|---|
| `protocol`: frames and control messages | done |
| `crypto`: Noise handshake and encryption | done |
| `session`: client and Gateway sessions | done, tested in memory |
| `transport`: UDP | client side only |
| `client`: console program for Windows | connects, carries no traffic yet |
| Gateway program, virtual interfaces, routing, Windows service | not started |

## Next steps
1. Gateway program on Linux: a UDP socket for many clients around `session::Gateway`, key storage and a device registry file.
2. TUN on Linux and Wintun on Windows, with an MTU of `protocol::MAX_PACKET_SIZE`.
3. Access to the home LAN, then full-tunnel mode (RFC-001 section 6).

## Documents
- `docs/RFC-001-Architecture.md`: system architecture and module boundaries.
- `docs/RFC-002-Protocol.md`: HMP wire protocol.
- `docs/RFC-003-Crypto.md`: cryptographic architecture and key management.
- `docs/RFC-004-Transport.md`: transport abstractions and failover.
- `docs/PROPOSAL-001-Protocol-Decisions.md`: why the protocol decisions were made (in Russian).

All RFCs are Draft 0.1. Obtain an independent cryptographic and protocol review before deploying outside a controlled test environment.

## Build and test

Requires Rust 1.87 or later.

```sh
cargo test
```

## Windows client

```sh
cargo run --bin client
```

The first start creates the device key and `%APPDATA%\HomeMesh\client.toml`. Put the Gateway address and public key there, and add the device key that the client prints to the Gateway registry. Another settings directory can be passed as an argument.
