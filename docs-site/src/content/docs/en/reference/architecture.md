---
title: Architecture
description: How KL separates the Rust Core from its SDK clients and provider adapters.
sidebar:
  order: 1
---

## Process model

```text
TUI (tui/)       GUI (gui/)       Headless / CI
    \                  /                      |
     +-------- kl-sdk (Rust) -----------------+
                    |
        JSON-RPC 2.0 over stdio or local socket
          (optional TCP/TLS remote Core)
                    |
              Rust Core (kl-core)
   sessions / agent / tools / policy / sandbox / audit
                    |
       provider APIs, MCP servers and plugins
```

The Rust Core is the trusted execution boundary. It is the only process that
executes tools, calls providers, writes sessions or evaluates policy for
protocol clients. The native Rust TUI and the Tauri GUI Rust backend both use
`kl-sdk`; headless clients use `kl-sdk` directly to request work and render the
resulting events.

The Tauri GUI is the official desktop shell in `gui/`. It uses a React/Vite
frontend and a Rust backend that connects to Core through `kl-sdk`. The older
Avalonia implementation in `gui/` is retained as reference only and is not part
of the official build or release path.

The GUI's integrated terminal is the exception: it is a user-owned interactive
shell launched by the client and is not sandboxed, approval-gated or audited by
KL.

## Rust layers

| Layer | Responsibility |
|---|---|
| `kl-protocol` | JSON-RPC envelopes, events, errors and DTOs |
| `kl-core` | Server, sessions, orchestration and extension wiring |
| `kl-agent` | Provider-neutral turn loop, tool dispatch and compaction |
| `kl-provider` | OpenAI-compatible, Anthropic and Responses adapters |
| `kl-tools` | Built-in tools and the unified execution pipeline |
| `kl-policy` | Path, command, plugin and approval decisions |
| `kl-sandbox` | Windows AppContainer, Linux bubblewrap and macOS Seatbelt |
| `kl-store` | Session metadata, event log and projection |
| `kl-audit` | Append-only JSONL audit and SQLite query index |
| `kl-plugin-host` | Sidecar/WASM supervision and integrity checks |
| `kl-exec` | Command specifications and execution backends used by tools |
| `kl-review` | Review modes, severity levels and findings |
| `kl-index` | Repository symbol index and indexed files |
| `sdk/` (`kl-sdk`) | Rust transport, handshake, session lifecycle, reconnect and C ABI |
| `kl-tui` | Native Ratatui terminal UI over `kl-sdk` |

## Clients

- `kl-sdk` provides the native Rust transports, request/response handling,
  session state and event streaming. Its code is split into `client`, `session`,
  `protocol` and `ffi` modules.
- `kl-tui` provides the Ratatui terminal chat interface, approvals and slash
  commands.
- `gui/` is the official Tauri 3 (CEF/Chromium) + React/Vite desktop client. Its Rust
  backend in `gui/src-tauri/src/` uses `kl-sdk` to connect to Core and
  emits events to the frontend.
- `gui/` is the legacy Avalonia + C# bridge reference project.

## Protocol and sessions

- One JSON-RPC 2.0 message per line over stdio or a local named-pipe/UDS.
- `kl.handshake` negotiates the protocol version before session methods.
- Core emits ordered event notifications with a per-session `seq`; clients
  de-duplicate by `session_id + seq`.
- `session.attach` replays stored events and subscribes to live events.
- A session lease allows one writer; additional clients attach as read-only
  observers.
- TCP/TLS remote Core is optional and uses endpoint, token and certificate
  fingerprint configuration.

## Further reading

- [Security model](/en/reference/security/)
- Repository documentation in `docs/architecture/overview.md`
- Crate responsibilities in `crates/README.md`