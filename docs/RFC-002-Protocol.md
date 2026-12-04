# RFC-002: HomeMesh Protocol (HMP)

**Status:** Draft 0.1  
**Date:** 2026-12-03  
**Byte order:** Big Endian

## 1. Abstract

HMP defines the framing and encrypted data/control exchange between HomeMesh peers. The data plane carries raw IPv4 packets. The control plane carries bounded, versioned control messages.

This document is a draft.

## 2. Frame Header

Proposed fixed header size: 40 bytes.

| Offset | Size | Field | Description |
|---:|---:|---|---|
| 0 | 2 | Magic | `0x484D` (`HM`) |
| 2 | 1 | Major | Protocol major version |
| 3 | 1 | Minor | Protocol minor version |
| 4 | 1 | Packet Type | Frame type |
| 5 | 1 | Flags | No flags defined; must be zero |
| 6 | 2 | Header Length | Header size, initially 40 |
| 8 | 2 | Body Length | Body length in bytes |
| 10 | 2 | Reserved | Must be zero in this version |
| 12 | 16 | Session ID | Session identifier |
| 28 | 8 | Packet Number | Directional packet number |
| 36 | 4 | Key Epoch | Must be zero in this version |

All multi-byte integer fields use network byte order.

### Field values

The current version is Major 0, Minor 1. Before version 1.0 both must match exactly.

The client chooses the Session ID: 16 random bytes, new for every connection attempt. In handshake frames Packet Number must also be zero.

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

The Noise protocol is `Noise_IK_25519_ChaChaPoly_SHA256`.

Roles:
- Initiator: Windows client.
- Responder: Linux Gateway.

Pattern:

```text
-> e, es, s, ss
<- e, ee, se
```

The client pins the Gateway static public key. The Gateway checks the client's static public key against its device registry and does not answer unknown or revoked devices.

### 4.1 Frame bodies

| Frame | Body | Body size | Frame size |
|---|---|---:|---:|
| HANDSHAKE_INIT | cookie (32) + Noise message 1 (96) | 128 | 168 |
| HANDSHAKE_RESP | Noise message 2 (48) | 48 | 88 |
| HANDSHAKE_RETRY | cookie (32) | 32 | 72 |

Both Noise payloads are empty. An INIT without a cookie carries 32 zero bytes. Replies are smaller than the INIT, so the Gateway cannot amplify traffic.

### 4.2 Prologue

The Noise prologue is exactly 30 bytes:

| Offset | Size | Value |
|---:|---:|---|
| 0 | 12 | ASCII `HomeMesh-HMP` |
| 12 | 1 | Major |
| 13 | 1 | Minor |
| 14 | 16 | Session ID |

### 4.3 Retransmission

The client resends an identical Noise message after 1 second, doubling the delay every time. After 10 seconds it starts a new attempt with a new Session ID. `SESSION_FINISH` is resent in the same way. The Gateway answers a repeated INIT with the stored RESP and drops a different INIT that uses an occupied Session ID.

Pending handshakes expire after 10 seconds. Their number is bounded; when the limit is reached, the oldest is removed.

### 4.4 Retry

Under load the Gateway answers an INIT without a valid cookie with HANDSHAKE_RETRY and stores nothing. The client includes the received cookie in its next retransmission. It does not answer a RETRY immediately, because a forged one must not cause traffic.

`cookie = HMAC-SHA256(secret, Session ID || client IP (16 bytes) || client port (2 bytes))`

IPv4 addresses are encoded as IPv4-mapped IPv6. The secret is random and replaced every 2 minutes; the previous one is still accepted.

## 5. Session Confirmation

1. After the Noise handshake the client sends `SESSION_FINISH` and repeats it until it receives `SESSION_ACCEPT`.
2. The Gateway activates the session only after a valid `SESSION_FINISH`. Until then the device's previous session is unaffected. Activation discards the device's other pending handshakes, so that a late `SESSION_FINISH` of an abandoned attempt cannot take over. This is mandatory because Noise IK message 1 can be replayed.
3. `SESSION_ACCEPT` carries the client's virtual IP address, routes and DNS settings. Data frames are sent and accepted only after it.

## 6. Encrypted Data Frames

For encrypted frames:
- The whole header is authenticated as AEAD associated data.
- Body contains ciphertext followed by the 16-byte authentication tag.
- Each direction has its own key, taken from Noise `Split()` (RFC-003).
- Data and control frames share one key and one packet counter per direction.

The Packet Number is the Noise nonce counter. Noise encodes it as little-endian inside the AEAD nonce; the header field itself is big-endian.

The counter starts at 0 and increases by one for every frame sent. A retransmitted message gets a new Packet Number. The sender closes the session at 2^48; the counter never wraps.

### 6.1 Health checks

The client sends `PING` every 10 seconds, which also keeps NAT mappings open. The Gateway answers with `PONG`. A client that receives no authenticated frame for 30 seconds closes the session and connects again.

The Gateway sends to the address from which it last received an authenticated frame of the session, so a client may change networks without a new handshake.

### 6.2 Session lifetime

There is no in-session rekey. The client replaces the session instead:
- After 60 minutes it starts a new handshake while the old session keeps working.
- After `SESSION_ACCEPT` both sides send on the new session. The old one accepts frames for another 30 seconds, then its keys are erased.
- A session is closed after 75 minutes in any case.

## 7. Replay Protection

Receiver maintains a replay window of 1024 packet numbers per session and direction.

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

Control payloads use Protocol Buffers. Maximum control payload: 1136 bytes, so that a message always fits in one frame.

Bit 0 of Flags marks a message as mandatory. The other bits must be zero.

All control messages must be versioned, length-checked, and validated. An unknown mandatory message closes the session; other unknown messages are ignored.

| Type | Message | Sender | Payload |
|---:|---|---|---|
| 1 | SESSION_FINISH | client | empty |
| 2 | SESSION_ACCEPT | Gateway | `SessionAccept` |
| 3 | PING | client | empty |
| 4 | PONG | Gateway | empty |

All of them have version 1 and are mandatory. IPv4 addresses are 32-bit numbers.

```proto
message SessionAccept {
  fixed32 virtual_ip = 1;
  repeated Route routes = 2;
  repeated fixed32 dns_servers = 3;
}

message Route {
  fixed32 network = 1;
  uint32 prefix_length = 2;
}
```

## 9. Data Plane

The data plane carries raw IPv4 packets. IPv6 is not supported in this version (section 10).

The Gateway validates that a client's inner source address matches its assigned virtual address, and that the destination is the Gateway itself or belongs to the routes sent to that client.

Malformed, oversized, or unauthorized packets are dropped.

## 10. MTU and Fragmentation

An HMP frame is at most 1200 bytes on every transport, header and authentication tag included. Changing the transport therefore does not change the MTU.

| Item | Bytes |
|---|---:|
| HMP frame | 1200 |
| Header and tag | 56 |
| Virtual interface MTU | 1144 |

IPv6 requires an MTU of at least 1280, so the first version carries IPv4 only.

HMP-level fragmentation is out of scope for MVP.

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

| Situation | Action |
|---|---|
| Invalid magic, version, length, flags or packet type | drop silently |
| Unknown Session ID | drop silently |
| Authentication failure or replay | drop silently, keep the session |

A version mismatch looks like a missing reply, so the client's error message should suggest checking versions.

## 13. Open Questions

1. Limit the handshake rate per client address. Cookies stop spoofed addresses, but not a flood from a real one.
