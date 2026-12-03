# RFC-002: HomeMesh Protocol (HMP)

**Status:** Draft 0.1  
**Date:** 2026-12-03  
**Byte order:** Big Endian

## 1. Abstract

HMP defines the framing and encrypted data/control exchange between HomeMesh peers. The data plane carries raw IPv4/IPv6 packets. The control plane carries bounded, versioned control messages.

This document is a draft. Header semantics for handshake frames and exact handshake framing require resolution before interoperability testing.

## 2. Frame Header

Proposed fixed header size: 40 bytes.

| Offset | Size | Field | Description |
|---:|---:|---|---|
| 0 | 2 | Magic | `0x484D` (`HM`) |
| 2 | 1 | Major | Protocol major version |
| 3 | 1 | Minor | Protocol minor version |
| 4 | 1 | Packet Type | Frame type |
| 5 | 1 | Flags | Defined flags; unknown critical flags rejected |
| 6 | 2 | Header Length | Header size, initially 40 |
| 8 | 2 | Body Length | Body length in bytes |
| 10 | 2 | Reserved | Must be zero in this version |
| 12 | 16 | Session ID | Session identifier |
| 28 | 8 | Packet Number | Directional packet number |
| 36 | 4 | Key Epoch | Key epoch |

All multi-byte integer fields use network byte order.

### Important design issue

The fixed header currently includes Session ID, Packet Number, and Key Epoch for handshake frames as well as encrypted frames. The exact values and validation rules for handshake packets must be specified. Do not assume these fields have meaningful encrypted-data semantics during the initial handshake.

## 3. Packet Types

| Value | Name | Purpose |
|---:|---|---|
| `0x01` | HANDSHAKE_INIT | Initiator handshake message |
| `0x02` | HANDSHAKE_RESP | Responder handshake message |
| `0x03` | HANDSHAKE_RETRY | Stateless retry/cookie challenge |
| `0x10` | ENCRYPTED_DATA | Encrypted IP packet |
| `0x11` | ENCRYPTED_CONTROL | Encrypted control message |

Additional packet types require a protocol revision or an explicitly negotiated extension.

## 4. Handshake

The proposed Noise pattern is:

`Noise_IK_25519_ChaChaPoly_SHA256`

Roles:
- Initiator: Windows client.
- Responder: Linux Gateway.

Pattern:

```text
-> e, es, s, ss
<- e, ee, se
```

The Noise prologue binds the protocol identifier, protocol version, and session context. Exact encoding must be canonical and byte-for-byte specified.

The client pins the Gateway static public key. The Gateway checks the client's static public key against its device registry.

A stateless cookie/retry mechanism may be used before allocating expensive per-session state. Cookie construction and validation must be specified separately and reviewed for DoS resistance.

## 5. Session Confirmation

After Noise handshake completion, the peers exchange encrypted session-confirmation control messages.

Proposed messages:
- `SESSION_FINISH`
- `SESSION_ACCEPT`

These messages confirm that both sides derived matching handshake state and are ready to use the data plane.

The exact use of Noise transport CipherStates versus derived HMP data-plane keys is specified in RFC-003 and must remain consistent with it.

## 6. Encrypted Data Frames

For encrypted frames:
- Header is authenticated as AEAD associated data.
- Body contains ciphertext followed by the authentication tag.
- ChaCha20-Poly1305-IETF uses a 12-byte nonce and 16-byte tag.
- Directional keys are distinct.
- Packet numbers must never repeat under the same key/nonce construction.

Proposed nonce encoding:

`0x00000000 || packet_number_be64`

The packet number is monotonically increasing per sending direction and key context. Counter exhaustion requires session termination or a correctly specified rekey procedure; counters must never wrap.

## 7. Replay Protection

Receiver maintains a replay window of 1024 packet numbers per relevant key context.

Processing order:
1. Parse and validate bounded header fields.
2. Check whether packet number is plausibly within the replay window without committing it.
3. Authenticate/decrypt.
4. Atomically update replay state only after successful authentication.
5. Deliver plaintext to the appropriate upper layer.

Concurrent packet processing must not allow replay-state races.

## 8. Control Plane

Control envelope:

| Field | Size |
|---|---:|
| Message Type | 2 bytes |
| Version | 1 byte |
| Flags | 1 byte |
| Payload Length | 4 bytes |
| Payload | Variable |

Control payloads use Protocol Buffers. Maximum control payload: 16 KiB.

All control messages must be versioned, length-checked, and validated. Unknown mandatory message types are rejected.

## 9. Data Plane

The data plane carries raw IPv4 or IPv6 packets.

The Gateway validates that a client's inner source address matches its assigned virtual address and permitted prefixes.

Malformed, oversized, or unauthorized packets are dropped.

## 10. MTU and Fragmentation

Initial conservative UDP datagram target: 1200 bytes, including HMP framing and authentication overhead.

HMP-level fragmentation is out of scope for MVP. Implementations should avoid relying on IP fragmentation and should account for transport overhead when configuring the virtual interface MTU.

The maximum body length in the current header is 65535 bytes. Exact maximum frame sizes per transport must be defined and enforced.

## 11. Transport Mapping

- UDP: one HMP frame per datagram.
- TCP/TLS: length-prefixed HMP frames; TCP read boundaries are not message boundaries.
- QUIC: HMP frames over QUIC Datagram or length-framed QUIC Streams.
- Relay: opaque forwarding of HMP frames.

Transport changes must not alter HMP cryptographic state or packet-number semantics.

## 12. Validation Requirements

- Magic and version validation.
- Header length validation.
- Reserved-bit validation.
- Body length and total frame-size limits.
- Packet-type-specific field validation.
- Session ID validation.
- Authentication before plaintext delivery.
- Replay protection.
- Per-device source-address authorization.

## 13. Open Questions / Required Corrections

1. Define exact handshake frame body formats and header-field values.
2. Define canonical Noise prologue serialization.
3. Resolve whether Noise `Split()` output keys or a separately delivered session seed feed HMP data-key derivation.
4. Define packet-number scope if control and data use different keys. Never reuse a key/nonce pair across independent streams.
5. Define rekey protocol and key-epoch transition before production use.
6. Define maximum frame size and transport-specific limits.
7. Define exact error handling for unknown versions, flags, and packet types.

**This draft is not yet a complete interoperable wire specification.**
