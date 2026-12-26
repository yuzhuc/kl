# ADR 0001: Rust core and Rust client SDK

- Status: accepted; client implementation updated 2026-12-15
- Date: 2026-10-17

## Context

KL needs one trusted execution core that owns agent state, tools, policy and
audit, plus terminal and desktop clients that are good at interactive rendering
and approval workflows. Python is allowed for development tooling, but product
binaries and runtime must not depend on Python.

## Decision

- The Rust workspace under `crates/` is the only execution core.
- The `kl-core` binary speaks JSON-RPC 2.0 over stdio.
- The native Rust TUI crate at `tui/` uses the Rust SDK in `sdk/`.
  It starts or connects to `kl-core`, performs the version handshake, streams
  events and sends approval decisions. It never calls a model or executes a tool
  directly.
- The Rust crate in `sdk/` is the only client SDK. It builds as an `rlib` and a
  `cdylib` with a C ABI (`ffi`). The official GUI in `gui/` uses the SDK
  directly from its Rust backend; the legacy `gui/` Avalonia project and its
  `gui/Kl.SdkBridge` P/Invoke wrapper are kept as reference only.
- The shared wire types live in `crates/kl-protocol`; Core, `kl-sdk` and the
  protocol checks consume the same fixtures under `tests/fixtures/protocol`.
- Build, packaging, documentation and protocol checks may use Python scripts, but
  those scripts are not shipped and are never invoked by the product runtime.

## Consequences

- Tool and policy changes are centralized in the trusted core.
- TUI and GUI can evolve independently as long as they speak the same protocol.
- Packaging must ship `kl-core` next to the TUI; `kl doctor` diagnoses a missing
  or incompatible binary.
- A protocol version handshake is mandatory, so the two sides can evolve
  independently.