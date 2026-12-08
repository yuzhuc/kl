# KL documentation

Reference documentation and product plans for the repository. The project
entry point is [`../README.md`](../README.md).

## Start here

| Document | Purpose |
|---|---|
| [`getting-started.md`](getting-started.md) | Prerequisites, source build, TUI/GUI launch and component checks |
| [`deployment.md`](deployment.md) | Release bundles, remote Core, TLS, upgrade and rollback |

## Reference

| Document | Purpose |
|---|---|
| [`architecture/overview.md`](architecture/overview.md) | Process model, transports, protocol, sessions and boundaries |
| [`project-structure.md`](project-structure.md) | Repository layout and crate/project responsibilities |
| [`../crates/README.md`](../crates/README.md) | Crate index with per-crate responsibilities |
| [`../sdk/README.md`](../sdk/README.md) | Shared C# client: transports, sessions and presenter contract |
| [`remote-core.md`](remote-core.md) | Remote Core over TCP/TLS: endpoints, tokens, pinning and client config |
| [`security/policy.md`](security/policy.md) | Policy, approvals, memory, network and sandbox security |
| [`plugin-api/README.md`](plugin-api/README.md) | Manifest, sidecar, WASM and integrity contract |
| [`gui/mvp-spec.md`](gui/mvp-spec.md) | GUI architecture, Codex-style interaction contract, event mapping and release checks |
| [`../benchmarks/README.md`](../benchmarks/README.md) | Acceptance task format, fixtures and verification |
| [`../scripts/README.md`](../scripts/README.md) | Build, packaging, check and demo scripts |
| [`adr/`](adr/) | Historical architecture decisions |
| [`ui/cc-switch-settings-page-reference.md`](ui/cc-switch-settings-page-reference.md) | External settings-page reference |

## Plans

Plans are design input, not current-state documentation.

| Plan | Scope |
|---|---|
| [`../plan/KL方案.md`](../plan/KL方案.md) | Product, phase, release and risk plan |
| [`../plan/gui方案.md`](../plan/gui方案.md) | Primary GUI product/design specification, aligned to Codex Desktop |
| [`../plan/UI方案.md`](../plan/UI方案.md) | Visual system, layout, interaction and UI acceptance plan |
| [`../plan/up.md`](../plan/up.md) | Hot update: incremental download, core hot restart, plugin reload |
| [`../plan/memory.md`](../plan/memory.md) | Project handoff and orientation note |

## Current state

The GUI is a Core-backed Avalonia desktop client with a Codex-style rail,
resizable session/project sidebar, activity rows, Shell panels, Markdown code
blocks, conversation ruler, a model chip with per-turn model/reasoning-effort
selection, full settings/project pages, a right-hand browser/terminal panel and
shared `~/.kl` data. The local core runs detached as `kl-core --daemon`; closing
the window hides the GUI to the tray, tray clicks toggle or raise it, and the
tray quit action stops the core through `kl.shutdown`. Login startup is
available on Windows, Linux and macOS. The GUI test projects are green at 390
tests (322 view-model/service, 68 Avalonia headless) and the TUI project at 55.

Real Provider/MCP live smoke remains open (it needs credentials or a running
local MCP server).

## Checks

- `python scripts/check_docs.py` — verifies the documentation claims asserted in
  [`../scripts/check_docs.py`](../scripts/check_docs.py).
- `python scripts/check_i18n.py` — checks the zh/en catalog against the XAML.
- `python scripts/benchmark.py --verify-only` — checks that each fixture's
  solution passes and its initial state fails.

## Related

- [`../README.md`](../README.md) — project overview, build and capabilities
- [`../gui/README.md`](../gui/README.md) — GUI entry point and commands
