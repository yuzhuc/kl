# KL Rust crates

The Rust side of KL. `kl-core` is the trusted execution engine: it owns
sessions, the agent loop, tools, policy, sandboxing, providers, audit and
persistence. The remaining crates are capability layers used by `kl-core`,
client SDK/TUI crates, or both. The native terminal client lives at
[`../tui/`](../tui/README.md).

## Layering

```text
kl-protocol        shared Rust wire contract
    |
kl-provider  kl-policy  kl-store  kl-exec
    |
kl-sandbox  kl-tools  kl-plugin-host  kl-audit  kl-index  kl-review
    \_______________  |  _______________/
                  kl-agent
                     |
                  kl-core
```

Client side:

```text
tui/ (kl-tui)        -> sdk/ (kl-sdk) -> kl-protocol
gui/ backend   -> sdk/ (kl-sdk) -> kl-protocol
```

## Crates

| Crate | Responsibility |
|---|---|
| [`kl-core`](kl-core/README.md) | Trusted process: CLI, JSON-RPC server, sessions and wiring |
| [`kl-agent`](kl-agent/README.md) | Provider-neutral turn loop, tool dispatch, approvals and compaction |
| [`kl-protocol`](kl-protocol/README.md) | JSON-RPC envelopes, method constants, DTOs and core events |
| [`kl-provider`](kl-provider/README.md) | Neutral chat types, model catalog and provider adapters |
| [`kl-tools`](kl-tools/README.md) | Built-in tools and the unified tool contract |
| [`kl-policy`](kl-policy/README.md) | Path, command, plugin and approval policy |
| [`kl-sandbox`](kl-sandbox/README.md) | OS sandbox backends, probing and strict-mode enforcement |
| [`kl-exec`](kl-exec/README.md) | Process execution with timeout, cancellation and output bounds |
| [`kl-store`](kl-store/README.md) | Session rollout files, event log, message projection and text search |
| [`kl-audit`](kl-audit/README.md) | Append-only JSONL audit plus the SQLite query index |
| [`kl-review`](kl-review/README.md) | Deterministic diff/security review with optional model findings |
| [`kl-index`](kl-index/README.md) | Shallow repository index and test selection |
| [`kl-plugin-host`](kl-plugin-host/README.md) | Manifest v1, sidecar/WASM supervision and integrity checks |
| [`sdk/`](../sdk/README.md) (`kl-sdk`) | Native Rust client SDK split into `client`, `session`, `protocol` and `ffi` modules |
| [`kl-tui`](../tui/README.md) | Native Ratatui terminal client over `kl-sdk` |

## Build and test

```powershell
cargo build --release -p kl-core
cargo test -p kl-store
cargo test --workspace
```

The workspace uses edition 2024 and declares MSRV 1.86; `rust-toolchain.toml`
pins the stable channel.

## Related

- [`../docs/architecture/overview.md`](../docs/architecture/overview.md) — process model and boundaries
- [`../docs/security/policy.md`](../docs/security/policy.md) — policy, approvals and sandbox security
- [`../docs/plugin-api/README.md`](../docs/plugin-api/README.md) — plugin contract
- [`../docs/project-structure.md`](../docs/project-structure.md) — repository-wide layout
