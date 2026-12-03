# HomeMesh — RFC Pack

This archive contains the initial architecture and protocol specifications for HomeMesh.

## Documents
- `docs/RFC-001-Architecture.md` — system architecture and module boundaries.
- `docs/RFC-002-Protocol.md` — HMP wire protocol.
- `docs/RFC-003-Crypto.md` — cryptographic architecture and key management.
- `docs/RFC-004-Transport.md` — transport abstractions and failover.

## Status
All documents are Draft 0.1. They are design baselines, not production-ready protocol standards. Resolve all open questions and obtain an independent cryptographic/protocol review before deploying outside a controlled test environment.

## Suggested repository layout
```text
HomeMesh/
├── AGENTS.md
├── README.md
├── CMakeLists.txt
├── docs/
│   ├── RFC-001-Architecture.md
│   ├── RFC-002-Protocol.md
│   ├── RFC-003-Crypto.md
│   └── RFC-004-Transport.md
├── src/
├── apps/
└── tests/
```
