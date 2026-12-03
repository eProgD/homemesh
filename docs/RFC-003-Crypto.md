# RFC-003: Crypto Engine

**Status:** Draft 0.1  
**Date:** 2026-12-03  
**Language:** Rust

## 1. Abstract

This document defines the cryptographic architecture for HomeMesh. The `snow` crate performs the Noise handshake and encrypts traffic. HMP implements no cryptographic primitives.

## 2. Cryptographic Suite

Proposed Noise protocol name:

`Noise_IK_25519_ChaChaPoly_SHA256`

Library: `snow`, pinned to 0.10.3 or a later reviewed version. Versions before 0.10.1 cannot authenticate the HMP header, and 0.10.2 fixes a nonce-reuse vulnerability. `snow` has not received a formal audit.

Primitive mapping:

| Purpose | Primitive |
|---|---|
| DH | X25519 |
| Hash | SHA-256 |
| HKDF | HKDF-SHA-256, internal to Noise |
| AEAD | ChaCha20-Poly1305-IETF |
| Randomness | Operating-system CSPRNG via vetted library |
| Identity | Static X25519 key pair |

Use a maintained Noise implementation with test vectors and independent review. Do not hand-roll Noise message processing.

## 3. Identity and Trust

Each device has a long-term static identity key pair.

### Client
- Stores its private identity key securely.
- Pins the expected Gateway public key.
- Authenticates the Gateway during Noise IK.
- Does not accept an unrecognized Gateway key silently.

### Gateway
- Stores its static identity private key.
- Maintains an authorized device registry.
- Maps client public keys to Device IDs, virtual IPs, and permissions.
- Rejects unknown and revoked devices.

### Procedures
- **Enrollment:** the client generates its key on first start and shows the public part. The administrator adds it to the Gateway registry. The Gateway public key is copied to the client configuration manually.
- **Key format:** public keys are shown and stored as 64 hexadecimal digits.
- **Revocation:** the device is marked revoked and its sessions are closed immediately.
- **Client key rotation:** add the new key, then revoke the old one.
- **Gateway key rotation:** during the transition the client holds two trusted keys and tries them in turn.
- **Backup:** only the Gateway key, encrypted and offline. A client that loses its key enrolls again.

## 4. Key Storage

### Linux Gateway
- Dedicated service account.
- Private key files readable only by the service account.
- Restrictive filesystem permissions, typically `0600`.
- Consider TPM2-backed storage where available.
- Backups must be encrypted and access-controlled.

### Windows Client
- Use Windows DPAPI for protecting locally stored private key material.
- Consider TPM-backed protection where available.
- Do not store private keys in source code, configuration repositories, or logs.

Memory locking is best-effort and platform-dependent. Use secure zeroization for secret buffers where supported. Do not assume ordinary `Vec` copies of secrets are safe.

## 5. Noise Handshake

Initiator: Windows client.  
Responder: Linux Gateway.

Pattern:

```text
-> e, es, s, ss
<- e, ee, se
```

The client must know and pin the Gateway static public key. The Gateway authenticates the client's static public key against its device registry.

The prologue and the frame bodies are specified in RFC-002 section 4.

## 6. Session Key Derivation

The two directional keys produced by Noise `Split()` protect control and data frames directly, through `StatelessTransportState` in `snow`. Keys do not leave the library. HMP has no key derivation of its own.

## 7. AEAD

ChaCha20-Poly1305 as used by Noise:

- Authentication tag: 16 bytes.
- The entire HMP header is associated data.
- Nonce: four zero bytes followed by the Packet Number as little-endian 64-bit.
- Each direction has one key and one counter, shared by data and control frames.
- A key/nonce pair must never be reused.

## 8. Key Epoch and Rekeying

Key Epoch is always 0. Instead of rekeying, the client replaces the session with a new one, as specified in RFC-002 section 6.2.

## 9. Other Cryptographic Operations

- Random numbers come from the operating system.
- The handshake cookie uses a vetted HMAC-SHA-256 implementation.
- Secret buffers owned by HMP are erased when dropped. `snow` 0.10.3 does not erase its own copies of keys.

## 10. Error Handling

Use `Result` for recoverable failures.

Invalid data from the network is dropped without an error, whatever the reason (RFC-002 section 12).

Do not expose secret-dependent details in logs or remote error messages.

## 11. Testing

Required tests:

- Noise implementation test vectors.
- Correct client/Gateway identity authentication.
- Wrong Gateway key rejection.
- Unknown and revoked client rejection.
- Modified-header and modified-ciphertext rejection.
- Replay and reordering behavior.
- Concurrent session isolation.
- Counter boundary behavior.
- Cross-platform interoperability.
- Memory cleanup and secret-lifetime tests.
- Fuzzing of parsers and handshake framing.
- Sanitizers where supported.

## 12. Security Requirements

- Never implement custom cryptographic primitives.
- Never reuse an AEAD nonce under the same key.
- Never log private or session keys.
- Authenticate before delivering plaintext.
- Validate all lengths before allocation.
- Keep cryptographic APIs independent of transport implementations.
- Obtain independent cryptographic review before production deployment.

## 13. Open Questions

None block the first version. An independent cryptographic review is still required before production deployment.
