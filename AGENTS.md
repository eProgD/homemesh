# HomeMesh — Project Instructions

## 1. Project Overview

HomeMesh is a personal cross-platform VPN and virtual networking system.

Primary architecture:
- Linux Gateway hosted in France.
- Windows clients.
- Centralized star topology.
- Private virtual network: 10.77.0.0/24.
- Access to home LAN and full-tunnel internet routing.

Primary language: C++23.

Platforms:
- Windows
- Linux

Build system: CMake.

## 2. Architecture

The project consists of independent modules:

- Core — protocol logic and common types.
- Crypto Engine — identity, authentication, key derivation and encryption.
- Session Manager — session lifecycle and handshake coordination.
- Transport Layer — UDP, TCP/TLS, QUIC and Relay.
- Network Layer — TUN/Wintun interfaces and IP packet handling.
- Gateway — forwarding, NAT and access control.

Read the relevant RFC documents in `docs/` before modifying architecture or implementing a module.

## 3. Architecture Rules

- Follow RFC documents as the primary architecture reference.
- Do not combine independent modules without explicit justification.
- Do not duplicate cryptographic functionality.
- Do not implement custom cryptographic primitives.
- Use libsodium for approved cryptographic primitives.
- Use a vetted Noise Protocol implementation for Noise IK.
- Keep transport independent of cryptographic implementation.
- Use asynchronous I/O for networking.
- Use explicit ownership and lifetime management.
- Avoid unbounded queues and buffers.
- Use RAII.
- Prefer `std::expected` for recoverable errors.

## 4. Coding Standards

- C++23.
- Modern C++ practices.
- Clear separation of headers and implementation files.
- Prefer composition over inheritance where appropriate.
- Use namespaces under `hmp::`.
- Avoid unnecessary dependencies.
- Keep public APIs minimal.
- Document non-obvious design decisions.
- No placeholder implementations presented as production-ready.

## 5. Security Requirements

- Never invent cryptographic algorithms.
- Never reuse an AEAD nonce with the same key.
- Never log private keys, session keys or plaintext VPN traffic.
- Validate all network input.
- Enforce packet and buffer size limits.
- Authenticate peers before accepting VPN traffic.
- Preserve replay protection.
- Do not weaken certificate validation.
- Treat all external network input as untrusted.

## 6. Development Workflow

Before implementing a feature:

1. Read the relevant RFC.
2. Inspect existing code.
3. Identify affected modules.
4. Explain the proposed implementation.
5. Identify unresolved design questions.
6. Implement in small, reviewable steps.

After implementation:

1. Build the affected targets.
2. Run relevant unit tests.
3. Run integration tests when available.
4. Check for memory and concurrency issues.
5. Summarize changed files and test results.

Do not silently change established protocol formats or cryptographic behavior.

If an RFC contains ambiguity or contradictions, stop and report them before implementing the affected functionality.

## 7. Engineering Priorities

Priority order:

1. Correctness.
2. Security.
3. Reliability.
4. Maintainability.
5. Performance.

Do not prematurely optimize.

## 8. Documentation

Any architectural change must be reflected in the relevant RFC.

Keep implementation documentation synchronized with actual code.

Do not silently modify RFC requirements while implementing a feature.

## 9. Git

- Work in small logical changes.
- Do not overwrite unrelated user changes.
- Do not commit without explicit permission.
- Explain significant changes before finalizing.
