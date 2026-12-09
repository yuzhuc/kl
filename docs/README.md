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
| [`gui/mvp-spec.md`](gui/mvp-spec.md) | GUI architecture, Codex-style interaction contract, event mapping and release checks |
| [`ui/cc-switch-settings-page-reference.md`](ui/cc-switch-settings-page-reference.md) | External settings-page reference |

## Component guides

| Document | Purpose |
|---|---|
| [`../crates/README.md`](../crates/README.md) | Crate index; each `crates/kl-*/README.md` documents one crate |
| [`../gui/README.md`](../gui/README.md) | GUI entry point and launch commands |
| [`../gui/Kl.Gui/README.md`](../gui/Kl.Gui/README.md) | Avalonia client architecture, Codex-style branding and code boundaries |
| [`../sdk/README.md`](../sdk/README.md) | Shared C# client: transports, sessions and presenter contract |
| [`../plugins/examples/README.md`](../plugins/examples/README.md) | Example plugin manifests and entrypoints |

## Operations and verification

| Document | Purpose |
|---|---|
| [`../benchmarks/README.md`](../benchmarks/README.md) | Acceptance task format, fixtures and verification |
| [`../scripts/README.md`](../scripts/README.md) | Build, packaging, check and demo scripts |
| [`../tests/fixtures/providers/README.md`](../tests/fixtures/providers/README.md) | Native provider live-smoke fixtures |
| [`../tests/fixtures/tls/README.md`](../tests/fixtures/tls/README.md) | Throwaway TLS test certificates (never for real servers) |

## Documentation site

| Document | Purpose |
|---|---|
| [`../docs-site/README.md`](../docs-site/README.md) | Astro Starlight site: development, build and deployment |
| [`../docs-site/src/content/docs/`](../docs-site/src/content/docs/) | Published pages in `en/`, `zh/` and `zh-tw/` |

## Plans

Plans are design input, not current-state documentation.

| Plan | Scope |
|---|---|
| [`../plan/KL方案.md`](../plan/KL方案.md) | Product, phase, release and risk plan |
| [`../plan/gui方案.md`](../plan/gui方案.md) | Primary GUI product/design specification, aligned to Codex Desktop |
| [`../plan/UI方案.md`](../plan/UI方案.md) | Visual system, layout, interaction and UI acceptance plan |
| [`../plan/up.md`](../plan/up.md) | Hot update: incremental download, core hot restart, plugin reload |
| [`../plan/memory.md`](../plan/memory.md) | Project handoff and orientation note |

## Architecture decisions

- [`adr/`](adr/) — historical architecture decision records 0001–0012.

## Agent instructions

- [`../AGENTS.md`](../AGENTS.md) — repository-wide agent rules.
- [`../docs-site/AGENTS.md`](../docs-site/AGENTS.md) — documentation-site agent rules.

## Current state

The GUI is a Core-backed Avalonia desktop client with a Codex-style rail,
resizable session/project sidebar, activity rows, Shell panels, Markdown code
blocks, a model chip with per-turn model/reasoning-effort selection, full
settings/project pages, a right-hand browser/terminal panel and shared `~/.kl`
data. The local core runs detached as `kl-core --daemon`; closing the window
hides the GUI to the tray, tray clicks toggle or raise it, and the tray quit
action stops the core through `kl.shutdown`. Login startup is available on
Windows, Linux and macOS.

Test suites live next to the code: `gui/Kl.Gui.Tests` (view-model and service),
`gui/Kl.Gui.HeadlessTests` (Avalonia headless UI) and `tui/Kl.Tui.Tests`.
Real Provider/MCP live smoke remains open (it needs credentials or a running
local MCP server).

## Checks

- `python scripts/check_docs.py` — verifies the documentation claims asserted in
  [`../scripts/check_docs.py`](../scripts/check_docs.py).
- `python scripts/check_i18n.py` — checks the zh/en catalog against the XAML.
- `python scripts/benchmark.py --verify-only` — checks that each fixture's
  solution passes and its initial state fails.