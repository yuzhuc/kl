# ADR 0004: bundled release layout

- Status: accepted; native Rust TUI layout updated 2026-12-15
- Date: 2026-10-17

## Context

The client and core are separate processes with separate toolchains. Shipping
them independently makes version skew likely.

## Decision

Ship a bundle containing:

```text
kl(.exe)            native Rust TUI, self-contained
kl-core(.exe)       Rust release binary for the same runtime identifier
kl-sandbox-runner   sandbox helper for the same runtime identifier
schemas/            protocol schemas for tooling/diagnostics
```

Build steps:

1. `cargo build --release -p kl-core`
2. `cargo build --release -p kl-tui` and copy `kl(.exe)` to the bundle root
3. `cargo build --release -p kl-sandbox --bin kl-sandbox-runner`
4. copy `target/<rust-target>/release/kl-core(.exe)` and `kl-sandbox-runner(.exe)` next to the TUI
5. when `--gui` is requested, run the Tauri build and copy the Tauri executable,
   `kl-core` and `kl-sandbox-runner` under `gui/` (Windows and macOS RIDs only,
   per ADR 0011)

The TUI prefers `kl-core` next to itself and verifies the protocol version with
the handshake. A mismatched bundle fails early with a clear error.

The archive root holds the bundle entries directly, without a `./` prefix.
Diagnostic-only files are trimmed from packaged output. The legacy `gui/`
Avalonia project is not included in the official bundle.

## Consequences

- The standalone TUI/Core bundle has no shared native library and no .NET
  runtime dependency.
- When the optional GUI is bundled, it is the Tauri executable with its Rust
  backend using `kl-sdk` and `kl-core` staged next to it.
- The core can be upgraded independently of the TUI as long as the protocol
  versions intersect.