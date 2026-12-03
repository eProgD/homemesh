# RFC-003: Crypto Engine

**Status:** Draft 0.1  
**Date:** 2026-12-03  
**Language:** C++23

## 1. Abstract

This document defines the cryptographic architecture for HomeMesh. It selects libsodium for supported primitives and a separate, vetted Noise Protocol Framework implementation for the Noise handshake.

libsodium does not implement the complete Noise Protocol Framework. `crypto_kx` is not a substitute for Noise IK.

## 2. Cryptographic Suite

Proposed Noise protocol name:

`Noise_IK_25519_ChaChaPoly_SHA256`

Primitive mapping:

| Purpose | Primitive |
|---|---|
| DH | X25519 |
| Hash | SHA-256 |
| HKDF | HKDF-SHA-256 |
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

Key rotation and device revocation require explicit operational procedures.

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

Memory locking is best-effort and platform-dependent. Use secure zeroization for secret buffers where supported. Do not assume ordinary `std::vector` copies of secrets are safe.

## 5. Noise Handshake

Initiator: Windows client.  
Responder: Linux Gateway.

Pattern:

```text
-> e, es, s, ss
<- e, ee, se
```

The client must know and pin the Gateway static public key. The Gateway authenticates the client's static public key against its device registry.

Noise prologue must bind a canonical encoding of:
- HMP protocol identifier;
- protocol version;
- session context / Session ID;
- any other negotiated context that must be transcript-bound.

Canonical serialization is mandatory. Both peers must construct identical bytes.

## 6. Session Key Derivation

Noise implementations expose handshake hash and transport CipherStates through the Noise API. The HMP design must use the library's documented outputs correctly.

Two possible designs require a final decision and cryptographic review:

### Option A — Noise Split outputs

Use the two directional CipherStates produced by Noise `Split()` directly for protected control/data transport, if their API and nonce semantics meet HMP requirements.

### Option B — HMP-specific derived keys

Derive HMP-specific directional keys from appropriate Noise output key material using HKDF-SHA-256, with the handshake hash as context and explicit domain separation.

If a fresh random session seed is transmitted inside an authenticated Noise transport message, it must be bound to the transcript and its derivation/use must be specified precisely.

Do not combine these approaches casually. The final protocol must state exactly:
- HKDF Extract salt and IKM;
- HKDF Expand info bytes;
- output lengths;
- direction labels;
- Session ID and protocol context binding;
- packet-number/nonce scope;
- key epoch semantics.

### HKDF implementation

If HKDF-SHA-256 is implemented using libsodium primitives, use HMAC-SHA-256 APIs for HKDF Extract/Expand. libsodium `crypto_kdf` is based on BLAKE2 and is not HKDF-SHA-256.

Prefer a vetted HKDF implementation if available and appropriate.

## 7. AEAD

Proposed AEAD: ChaCha20-Poly1305-IETF.

- Nonce length: 12 bytes.
- Authentication tag: 16 bytes.
- Entire HMP header is associated data.
- Directional keys must be distinct.
- A key/nonce pair must never be reused.

Proposed nonce encoding for a single packet-number namespace:

`0x00000000 || packet_number_be64`

If multiple independent keys are used, define separate nonce namespaces/counters or ensure key separation makes reuse impossible. Do not use the same key and nonce for data and control frames.

## 8. Key Epoch and Rekeying

MVP may start with Key Epoch 0 and no in-session rekey, provided:
- sessions have bounded lifetime/usage;
- packet counters cannot wrap;
- reconnect establishes a fresh Noise handshake and fresh keys;
- implementation closes the session before cryptographic usage limits are exceeded.

A production rekey protocol is required before long-lived deployments. Key epoch transitions must define overlap, acknowledgement, replay-window behavior, and retirement of old keys.

## 9. C++ API Sketch

```cpp
namespace hmp::crypto {

template<class T>
using Result = std::expected<T, CryptoError>;

class CryptoRuntime {
public:
    static Result<void> initialize();
};

class IdentityManager {
public:
    Result<PublicKey> derivePublicKey(
        const SecretKey& privateKey
    );

    Result<IdentityKeyPair> generateIdentity();
};

class KeyDerivation {
public:
    Result<SecureBuffer> hkdfSha256(
        std::span<const std::byte> ikm,
        std::span<const std::byte> salt,
        std::span<const std::byte> info,
        std::size_t outputSize
    );
};

class Aead {
public:
    Result<Buffer> encrypt(
        const Key& key,
        const Nonce& nonce,
        std::span<const std::byte> aad,
        std::span<const std::byte> plaintext
    );

    Result<SecureBuffer> decrypt(
        const Key& key,
        const Nonce& nonce,
        std::span<const std::byte> aad,
        std::span<const std::byte> ciphertext
    );
};

}
```

This is an API sketch, not a finalized ABI. Secret-bearing types should be move-only where practical and should minimize copies.

## 10. Error Handling

Use `std::expected<T, CryptoError>` for recoverable failures.

Errors should distinguish:
- invalid key material;
- authentication failure;
- malformed input;
- unsupported operation;
- initialization failure;
- resource failure.

Do not expose secret-dependent details in logs or remote error messages.

## 11. Testing

Required tests:

- HKDF RFC 5869 test vectors.
- Noise implementation test vectors.
- AEAD known-answer test vectors.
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
- ASAN, UBSAN, and TSAN where supported.

## 12. Security Requirements

- Never implement custom cryptographic primitives.
- Never substitute `crypto_kx` for Noise.
- Never reuse an AEAD nonce under the same key.
- Never log private or session keys.
- Authenticate before delivering plaintext.
- Validate all lengths before allocation.
- Keep cryptographic APIs independent of transport implementations.
- Obtain independent cryptographic review before production deployment.

## 13. Open Questions

1. Select and pin the Noise library and version.
2. Finalize the use of Noise `Split()` outputs versus HKDF-derived HMP keys.
3. Specify exact HKDF inputs, labels, and output sizes.
4. Specify control/data key and nonce namespaces.
5. Define rekeying and key-epoch transitions.
6. Define identity enrollment, rotation, backup, and revocation procedures.
