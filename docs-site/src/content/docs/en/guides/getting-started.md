---
title: Getting Started
description: Build, run, and verify KL from source.
sidebar:
  order: 1
---

KL is a local-first AI coding agent. The Rust Core (`kl-core`) owns sessions,
providers, tools, policy, sandboxing and audit. The native Rust TUI and the
official Tauri GUI (`gui/`) both use `kl-sdk` to access Core over the
same protocol.

## Prerequisites

- Rust stable, pinned by `rust-toolchain.toml`
- Node.js 22+ for building the Tauri GUI
- Python 3.11+ for development tooling only
- Git

Release bundles include their runtime. Source builds require Rust and Node (the
latter only for `gui/`).

## Build from source

From the repository root:

```powershell
python scripts/build.py
```

The script writes user-facing builds to:

```text
bin/gui
bin/tui
```

Useful options:

- `--skip-checks`: skip validation for a faster packaging loop.

For GUI-only development:

```powershell
cd gui
npm ci
npm test
npm run build
npm run tauri -- build --no-bundle
cargo test --manifest-path src-tauri/Cargo.toml
```

## Run KL

The TUI provides diagnostics, chat, one-shot runs and review commands:

```powershell
cargo run -p kl-tui -- doctor
cargo run -p kl-tui -- chat --workspace .
cargo run -p kl-tui -- run "fix the failing test" --workspace . --yes
cargo run -p kl-tui -- review --workspace .
```

After a source build, start the desktop GUI with:

```powershell
bin/run-gui.bat
```

The Tauri GUI currently connects to a local Core over stdio. The older tray,
background-daemon and login-startup flows remain in the legacy `gui/` reference
project and have not yet been ported.

## Component checks

```powershell
cargo check --workspace
cargo build -p kl-sandbox --bins
cargo test --workspace
cargo test --manifest-path gui/src-tauri/Cargo.toml
(Set-Location gui; npm test; npm run build)
```

## Configuration

KL stores Core-owned local state under `~/.kl/`:

- `config.toml`: providers, models, policy, sandbox and review settings
- `credentials/<provider>.key`: provider keys managed by Core
- `sessions/`: Core-owned sessions and events
- `mcp.toml`: enabled MCP servers

The Tauri GUI stores its UI state in the platform app-data directory managed by
Tauri. For component builds, point `KL_CORE_PATH` at a built `kl-core` binary or
keep the Core binary under `target/`.

## Next steps

- Read the [architecture overview](/en/reference/architecture/).
- Review the [security model](/en/reference/security/).
- See the repository `docs/` directory for protocol, plugin and GUI contracts.