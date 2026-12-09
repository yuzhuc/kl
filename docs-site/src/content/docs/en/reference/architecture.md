---
title: Architecture
description: How KL separates the Rust Core from C# clients and provider adapters.
sidebar:
  order: 1
---

## Process model

```text
TUI (C#)       GUI (C#)       Headless / CI
    \              |              /
     +--------- Kl.Client -------+
                    |
        JSON-RPC 2.0 over stdio or local socket
                    |
              Rust Core (kl-core)
   sessions / agent / tools / policy / sandbox / audit
                    |
       provider APIs, MCP servers and plugins
```

The Rust Core is the trusted execution boundary. It is the only process that
executes tools, calls providers, writes sessions or evaluates policy for
protocol clients. The C# TUI, GUI and headless clients request work through
`Kl.Client` and render the resulting events.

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

## C# clients

- `Kl.Client` provides transports, request/response handling, session state and
  event streaming.
- `Kl.Tui` provides a Terminal.Gui v2 chat interface, approvals and slash
  commands.
- `Kl.Gui` is an Avalonia desktop client with sessions, tool activity, model
  controls, settings, a browser panel and local terminal tabs.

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
