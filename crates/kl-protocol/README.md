# kl-protocol

The wire contract: JSON-RPC 2.0 envelopes, version negotiation, stable error
codes, shared request/response payloads and core events. Rust and C# clients
consume the same definitions and fixtures.

## Responsibilities

- Define the protocol version (`PROTOCOL_VERSION`), the oldest supported
  version and the canonical core name/version.
- Host method and error-code constants (`methods`, `error_codes`).
- Validate envelopes and build success/failure/notification messages.
- Negotiate versions through `kl.handshake` and describe `kl.ping`,
  `kl.doctor`, `server.info` and session/provider DTOs.
- Carry `CoreEvent` notifications with per-session `seq`.

## Key API

`RequestId`, `RpcError`, `IncomingMessage`, `validate_envelope`, `success`,
`failure`, `notification`, `negotiate`, `HandshakeParams`/`HandshakeResult`,
`DoctorResult`, `ProviderListResult` and `CoreEvent`.

## Contract checks

The JSON Schema lives in `schemas/protocol/v1`; shared fixtures are under
`tests/fixtures/protocol`. `python scripts/check_protocol.py` keeps Rust,
schema and C# constants in sync, and `tests/contract.rs` checks the fixtures.

## Tests

`cargo test -p kl-protocol` plus `tests/contract.rs`.

## Related

- [`../../docs/architecture/overview.md`](../../docs/architecture/overview.md) — transports and protocol
- [`../kl-core/README.md`](../kl-core/README.md) — the server side
