# kl-core

The trusted core process. It is the only component that executes tools, calls
providers, evaluates policy, starts sandboxes, writes sessions and audit
records. The TUI, GUI and headless clients talk to it through `Kl.Client` and
never run any of that logic themselves.

## Process model

- `src/main.rs` is the CLI entry. Without a server flag it serves
  newline-delimited JSON-RPC 2.0 on stdio.
- Flags: `--config`, `--home`, `--serve`, `--socket`, `--listen`, `--token`,
  `--tls-cert`, `--tls-key` and `--version`.
- `--serve` exposes a local named pipe (Windows) or filesystem UDS.
- `--listen host:port` serves TCP; beyond loopback it requires `--token`, and
  TLS requires a certificate and key pair. See
  [`../../docs/remote-core.md`](../../docs/remote-core.md).
- Turn work runs on its own thread so cancellation and approval responses keep
  being served while a turn is active.

## Modules

| Module | Responsibility |
|---|---|
| `server` | stdio, local socket, TCP/TLS transports, leases, replay and queues |
| `config` | `config.toml`, provider files/catalog, agent presets, credentials |
| `agents` | built-in and `~/.kl/agents` agent profiles |
| `history` | stored session history and rewind projection |
| `hooks` | trusted pre/post tool hooks |
| `mcp` | MCP stdio servers started through the sandbox |
| `skills` | skill discovery and on-demand bodies |
| `subagent` | subagent tool wiring |

## Public surface

`FEATURES`, `Emitter`, `ServerContext`, `Config`, `ProviderCatalog`,
`AgentProfile`, `kl_home`, `run_server`, `run_tcp_server`, `run_with_io` and
`run_with_io_args`. `mcp` is a public module.

## Tests

- `cargo test -p kl-core` runs the unit suites under each module.
- `tests/server_transport.rs`, `tests/tcp_transport.rs` and
  `tests/tls_transport.rs` cover the transports and TLS pinning;
  `tests/session_resume.rs` covers replay and resume.
- `src/bin/fake_mcp_server.rs` is a test helper, not a product binary.

## Related

- [`../kl-agent/README.md`](../kl-agent/README.md),
  [`../kl-store/README.md`](../kl-store/README.md),
  [`../kl-sandbox/README.md`](../kl-sandbox/README.md)
- [`../../docs/architecture/overview.md`](../../docs/architecture/overview.md),
  [`../../docs/remote-core.md`](../../docs/remote-core.md),
  [`../../docs/security/policy.md`](../../docs/security/policy.md)
