# HomeMesh

Personal VPN that connects Windows clients to a Linux Gateway in the home network.

**Status:** early development. Only the UDP transport is implemented; there is no working VPN yet.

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
