# HomeMesh

Personal VPN that connects Windows clients to a Linux Gateway in the home network.

**Status:** early development, there is no working VPN yet.

| Module | State |
|---|---|
| `protocol`: frames and control messages | done |
| `crypto`: Noise handshake and encryption | done |
| `session`: client and Gateway sessions | done, tested in memory |
| `transport`: UDP | client side only |
| `client`: console program for Windows | works with a test Gateway on the same computer |
| Gateway program, TUN on Linux, routing, Windows service | not started |

## Next steps
1. Gateway program on Linux: a UDP socket for many clients around `session::Gateway`, key storage and a device registry file.
2. TUN on Linux, with an MTU of `protocol::MAX_PACKET_SIZE`.
3. Access to the home LAN, then full-tunnel mode (RFC-001 section 6).

## Documents
- `docs/RFC-001-Architecture.md`: system architecture and module boundaries.
- `docs/RFC-002-Protocol.md`: HMP wire protocol.
- `docs/RFC-003-Crypto.md`: cryptographic architecture and key management.
- `docs/RFC-004-Transport.md`: transport abstractions and failover.
- `docs/PROPOSAL-001-Protocol-Decisions.md`: why the protocol decisions were made (in Russian).
- `docs/GATEWAY-SETUP.md`: preparing a Raspberry Pi and a Mac for Gateway development (in Russian).

All RFCs are Draft 0.1. Obtain an independent cryptographic and protocol review before deploying outside a controlled test environment.

## Build and test

Requires Rust 1.87 or later.

```sh
cargo test
```

## Windows client

The client needs `wintun.dll` next to `client.exe` (in `target/debug` after a build). Take the `amd64` file from the archive on [wintun.net](https://www.wintun.net). Run the client as administrator:

```sh
cargo run --bin client
```

The first start creates the device key and `%APPDATA%\HomeMesh\client.toml`. Put the Gateway address and public key there, and add the device key that the client prints to the Gateway registry. Another settings directory can be passed as an argument.

### Installer

Needs [Inno Setup 6](https://jrsoftware.org/isinfo.php), and `wintun.dll` with its `LICENSE.txt` in `third_party/wintun`. The result is `target/HomeMesh-Setup.exe`:

```sh
cargo build --release --bin client
ISCC installer/homemesh.iss
```

### Test Gateway

To test the client without a real Gateway, start one on the same computer. It prints the settings for `client.toml` and answers pings to `10.77.0.1` and to an imaginary home LAN, `192.168.77.0/24`:

```sh
cargo run --example test_gateway -- <device public key>
```
