# Getting started

KL is a local-first AI coding agent with a Rust Core, a native Rust TUI and a
Tauri 3 desktop GUI (bundled CEF/Chromium runtime). This page covers the source build and the shortest path to
running the TUI and GUI.

## Prerequisites

- Rust stable, pinned by `rust-toolchain.toml`
- Node.js 22+ for building the Tauri GUI
- Python 3.11+ for development tooling only
- Git

Release bundles include their runtime. Source builds require Rust and Node (the
latter only for `gui/`).

## Build

From the repository root:

```powershell
python scripts/build.py
```

The build runs Rust checks and frontend tests, builds `kl-core`,
`kl-sandbox-runner`, `kl-tui` and `gui`, then writes:

```text
bin/gui
bin/tui
```

The Tauri GUI embeds its web frontend; `kl-core` and `kl-sandbox-runner` are
staged next to each client. For GUI-only development:

```powershell
cd gui
npm ci
npm test
npm run build
npm run tauri -- build --no-bundle
cargo test --manifest-path src-tauri/Cargo.toml
```

## Run

TUI commands:

```powershell
cargo run -p kl-tui -- doctor
cargo run -p kl-tui -- chat --workspace .
cargo run -p kl-tui -- run "fix the failing test" --workspace . --yes
cargo run -p kl-tui -- review --workspace .
```

Desktop GUI:

```powershell
bin/run-gui.bat
```

The Tauri GUI currently connects to a local `kl-core` over stdio. The legacy
`gui/` Avalonia project keeps the earlier tray/background-daemon reference; it
is not part of the official build.

## Component checks

```powershell
cargo check --workspace
cargo build -p kl-sandbox --bins
cargo test --workspace
cargo test --manifest-path gui/src-tauri/Cargo.toml
(Set-Location gui; npm test)
```

`cargo build -p kl-sandbox --bins` is required before the full Core test suite
because the sandbox integration tests expect `kl-sandbox-runner` beside the test
binaries.

## Configuration

KL stores Core-owned local state under `~/.kl/`:

- `config.toml`: providers, models, agent, policy, sandbox and review settings
- `credentials/<provider>.key`: provider keys managed by Core
- `sessions/`: Core-owned session data and events
- `mcp.toml`: enabled MCP servers

The Tauri GUI stores its UI state (`state.json`) in the platform app-data
directory managed by Tauri. Clients never read provider key files directly. The
GUI sends provider, model and credential changes through Core RPCs and only
displays whether a key is configured.

For component builds, set `KL_CORE_PATH` to a built `kl-core` binary or keep a
Core binary under `target/`.

## Related

- [`architecture/overview.md`](architecture/overview.md): process model and
  protocol
- [`security/policy.md`](security/policy.md): approvals and sandboxing
- [`project-structure.md`](project-structure.md): repository layout
- [`../README.md`](../README.md): project overview