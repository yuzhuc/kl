# KL documentation

Reference documentation and product plans for the repository. The project
entry point is [`../README.md`](../README.md); every documentation file in the
repository is indexed below (test fixtures are excluded).

## Start here

| Document | Purpose |
|---|---|
| [`../README.md`](../README.md) | Project overview, capabilities, build and quick start |
| [`getting-started.md`](getting-started.md) | Prerequisites, source build, TUI/GUI launch and component checks |
| [`deployment.md`](deployment.md) | Release bundles, remote Core, TLS, upgrade and rollback |

## Architecture and reference

| Document | Purpose |
|---|---|
| [`architecture/overview.md`](architecture/overview.md) | Process model, transports, protocol, sessions and boundaries |
| [`project-structure.md`](project-structure.md) | Repository layout and crate/project responsibilities |
| [`remote-core.md`](remote-core.md) | Remote Core over TCP/TLS: endpoints, tokens, pinning and client config |
| [`security/policy.md`](security/policy.md) | Policy, approvals, memory, network and sandbox security |
| [`plugin-api/README.md`](plugin-api/README.md) | Manifest, sidecar, WASM and integrity contract |
| [`gui/mvp-spec.md`](gui/mvp-spec.md) | Tauri GUI architecture, interaction contract, event mapping and release checks |
| [`ui/cc-switch-settings-page-reference.md`](ui/cc-switch-settings-page-reference.md) | External settings-page reference |

## Component guides

| Document | Purpose |
|---|---|
| [`../crates/README.md`](../crates/README.md) | Crate index; each `crates/kl-*/README.md` documents one crate |
| [`../tui/README.md`](../tui/README.md) | Native Ratatui TUI entry point and commands |
| [`../gui/README.md`](../gui/README.md) | Official Tauri 3 (CEF) + React/Vite desktop GUI |
| [`../sdk/README.md`](../sdk/README.md) | Rust client SDK used by the TUI and Tauri backend: transports, sessions, events and C ABI |
| [`../plugins/examples/README.md`](../plugins/examples/README.md) | Example plugin manifests and entrypoints |

## Operations and verification

| Document | Purpose |
|---|---|
| [`../tests/benchmarks/README.md`](../tests/benchmarks/README.md) | Acceptance task format, fixtures and verification |
| [`../scripts/README.md`](../scripts/README.md) | Build, packaging, check and demo scripts |
| [`../tests/fixtures/providers/README.md`](../tests/fixtures/providers/README.md) | Native provider live-smoke fixtures |
| [`../tests/fixtures/tls/README.md`](../tests/fixtures/tls/README.md) | Throwaway TLS test certificates (never for real servers) |
| [`../schemas/README.md`](../schemas/README.md) | Protocol and plugin JSON schemas, shared contract fixtures and the sync checks that keep them with the Rust types |

## Documentation site

| Document | Purpose |
|---|---|
| [`../docs-site/README.md`](../docs-site/README.md) | Astro Starlight site: development, build and deployment |
| [`../docs-site/src/content/docs/`](../docs-site/src/content/docs/) | Published pages in `en/`, `zh/` and `zh-tw/` |

## Plans

Plans are design input, not current-state documentation.

| Plan | Scope |
|---|---|
| [`plan/KL方案.md`](plan/KL方案.md) | Product, engineering, priority and handoff overview |
| [`plan/gui方案.md`](plan/gui方案.md) | Codex Desktop-aligned GUI design spec and evidence baseline |
| [`plan/gui-tauri迁移与剩余差异.md`](plan/gui-tauri迁移与剩余差异.md) | Tauri GUI migration record, verification snapshot and remaining differences |
| [`plan/codex全量迁移方案.md`](plan/codex全量迁移方案.md) | Codex Core/CLI/TUI migration baseline and progress |
| [`plan/up.md`](plan/up.md) | Hot update draft: incremental download, core hot restart, plugin reload |

## Architecture decisions

- [`adr/`](adr/): historical architecture decision records 0001-0012.

## Agent instructions

- [`../AGENTS.md`](../AGENTS.md): repository-wide agent rules.
- [`../docs-site/AGENTS.md`](../docs-site/AGENTS.md): documentation-site agent rules.

## Current state

The official GUI is the Tauri 3 (CEF) application in `gui/`. Its React/Vite
frontend renders the Codex-style rail, session/project sidebar, chat transcript,
activity rows, composer, settings, browser and terminal panels; the Rust backend
in `gui/src-tauri/` connects to Core through the Rust `kl-sdk` and exposes
commands/events to the frontend. The legacy Avalonia implementation in `gui/` is
kept as a reference only and is not part of the official build or release path.

Test suites live next to the code: `gui` frontend tests (`npm test`),
Tauri Rust tests (`cargo test --manifest-path
gui/src-tauri/Cargo.toml`), and the Root Rust workspace tests
(`cargo test --workspace`). Real provider/MCP live smoke remains open (it needs
credentials or a running local MCP server).

## Checks

- `python scripts/check_docs.py`: verifies the documentation claims asserted in
  [`../scripts/check_docs.py`](../scripts/check_docs.py).
- `python scripts/check_protocol.py`: checks Rust protocol constants against
  the JSON schema.
- `python scripts/benchmark.py --verify-only`: checks that each fixture's
  solution passes and its initial state fails.
