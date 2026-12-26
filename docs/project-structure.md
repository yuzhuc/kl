# KL project structure

## Top level

```text
crates/       Rust core and capability crates
tui/          native Rust Ratatui terminal client crate
gui/    official Tauri 3 (CEF) + React/Vite desktop GUI
sdk/          Rust client SDK (rlib + cdylib) split into modules
schemas/      protocol and plugin schemas
scripts/      Python build, validation, benchmark and demo tooling
docs/         architecture, security, plugin and ADR docs
docs/plan/    product overview, GUI/Codex migration plans and the hot-update draft
tests/        protocol, provider and TLS fixtures
tests/benchmarks/  acceptance tasks and fixtures
tests/examples/    demo task templates for the scripted demos
plugins/      plugin examples
```

Cargo caches stay in `target/` and `gui/src-tauri/target/`;
`python scripts/build.py` stages final GUI/TUI files in `bin/`. Local-only
directories such as `.codex/` and `tools/` are gitignored.

Per-crate documentation lives in [`../crates/README.md`](../crates/README.md),
SDK documentation in [`../sdk/README.md`](../sdk/README.md), TUI documentation
in [`../tui/README.md`](../tui/README.md), and script documentation in
[`../scripts/README.md`](../scripts/README.md).

## Rust crates

| Crate | Responsibility |
|---|---|
| `kl-protocol` | Stable protocol DTOs, methods, errors and event schema |
| `kl-core` | stdio/local-socket server, sessions, agent orchestration and extension wiring |
| `kl-agent` | Agent loop, tool dispatch, retries and context compaction |
| `kl-provider` | Provider adapters, catalog metadata and streaming/usage handling |
| `kl-tools` | Built-in tools, tool metadata and the unified execution contract |
| `kl-policy` | Action/resource policy and stage-scoped access |
| `kl-sandbox` | OS sandbox backends and the sandbox runner |
| `kl-store` | Session metadata, state and event persistence |
| `kl-audit` | Audit JSONL and SQLite index |
| `kl-review` | Local and optional model review pipeline |
| `kl-index` | Shallow repository index and test selection |
| `kl-plugin-host` | Sidecar/WASM plugin host and integrity checks |
| `kl-exec` | Process spawning, timeout, cancellation and bounded output |
| `kl-sdk` (`sdk/`) | Rust transport, handshake, session lifecycle, reconnect client and C ABI |
| `kl-tui` | Native Ratatui terminal UI over `kl-sdk` |

The `kl-sdk` workspace member lives at `sdk/` and `kl-tui` at `tui/` in the
repository root.

## SDK layout

| Path | Responsibility |
|---|---|
| `sdk/src/lib.rs` | Public module exports |
| `sdk/src/protocol.rs` | Re-export of `kl-protocol` plus client identity and error constants |
| `sdk/src/client/` | Core discovery, connection, transport, TLS, JSON-RPC and handshake; split into `mod.rs`, `rpc.rs`, `transport.rs`, `discovery.rs`, `connection.rs` and `tests.rs` |
| `sdk/src/session/` | Session lifecycle, reconnect, writer lease, event de-duplication, turns, approvals, user input and attachments; split into `mod.rs`, `types.rs`, `connection.rs`, `lease.rs`, `events.rs` and `turns.rs` |
| `sdk/src/ffi/` | C ABI boundary split into `mod.rs`, `handles.rs`, `options.rs`, `events.rs`, `core.rs`, `session.rs` and `tests.rs` |

## Tauri GUI

`gui/` is the official desktop GUI. It is a Tauri 3 application using the
bundled CEF/Chromium runtime (`tauri-runtime-cef`) with a
React/Vite frontend in `gui/src/` and a Rust backend in
`gui/src-tauri/src/`:

| Path | Responsibility |
|---|---|
| `gui/src/App.tsx` | Main React shell: pages, composer, settings, session events and panels |
| `gui/src/core.ts` | Typed Tauri command/event bridge for Core, state, files, browser and terminal |
| `gui/src-tauri/src/core.rs` | Connects to `kl-core` through `kl-sdk`, forwards RPCs and emits `core-event` |
| `gui/src-tauri/src/files.rs` | App state, filesystem, Git, import and PR commands |
| `gui/src-tauri/src/terminal.rs` | portable-pty terminal sessions |
| `gui/src-tauri/src/browser.rs` | Embedded browser webview commands |

The Tauri GUI connects to Core through `kl-sdk`; it does not implement an agent
loop, provider client, policy engine or sandbox. Session state, provider
calls, tool execution, approvals, audit and persistence stay inside `kl-core`.

## Legacy GUI reference

The previous C# Avalonia implementation (and the `Kl.SdkBridge` P/Invoke
bridge) was removed after the Tauri GUI reached parity. Design and behavior
references remain in `docs/gui/` (`mvp-spec.md`, `tauri-parity.md`).

## Protocol and fixtures

- `schemas/protocol/v1/`: envelope, event and method schemas.
- `schemas/plugin/manifest-v1.schema.json`: plugin manifest.
- `schemas/protocol/v1/fixtures/`: shared protocol contract fixtures.
- `tests/fixtures/providers/`: live-smoke status and recorded fixtures.
- `tests/fixtures/tls/`: throwaway certificate for the TLS transport test only.
- `tests/benchmarks/fixtures/`: self-contained task workspaces.
- `tests/examples/`: demo task workspaces copied by the scripted demos.

## Build and release

- Rust: `cargo build --release -p kl-core`.
- SDK: `cargo build -p kl-sdk`.
- TUI: `cargo build -p kl-tui`.
- GUI: `cd gui; npm ci; npm test; npm run tauri -- build --no-bundle`.
- Build: `python scripts/build.py` publishes final GUI/TUI files to `bin/`
  and stages `kl-core` and `kl-sandbox-runner` next to each client.
- Packaging: `python scripts/package.py --rid <rid> --rust-target <target>`
  builds a release archive; `--gui` adds the Tauri GUI under `gui/` on Windows
  and macOS RIDs.
- Release: manual `workflow_dispatch` only, tag `v<version>-rcN`, archives only.
