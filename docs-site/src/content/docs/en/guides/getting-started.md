---
title: Getting Started
description: Build, run, and verify KL from source.
sidebar:
  order: 1
---

KL is a local-first AI coding agent. The Rust Core (`kl-core`) owns sessions,
providers, tools, policy, sandboxing and audit. The TUI and GUI are C# clients
that access Core through the shared `Kl.Client` protocol library.

## Prerequisites

- Rust stable, pinned by `rust-toolchain.toml`
- .NET 10 SDK
- Python 3.11+ for development tooling only
- Git

Release bundles include their runtime. Source builds require Rust and .NET.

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

- `--framework-dependent`: smaller builds that require the .NET 10 Runtime.
- `--single-file`: embed the runtime and dependencies in the client executable.
- `--skip-checks`: skip validation for a faster packaging loop.

## Run KL

The TUI provides diagnostics, chat, one-shot runs and review commands:

```powershell
dotnet run --project tui/Kl.Tui -- doctor
dotnet run --project tui/Kl.Tui -- chat --workspace .
dotnet run --project tui/Kl.Tui -- run "fix the failing test" --workspace . --yes
dotnet run --project tui/Kl.Tui -- review --workspace .
```

After a source build, start the desktop GUI with:

```powershell
bin/run-gui.bat
```

Closing the GUI hides it to the tray. The local Core keeps running so other
clients can reuse it; the tray quit action stops Core.

## Component checks

```powershell
cargo check --workspace
cargo test --workspace --lib
dotnet build kl.sln
dotnet test kl.sln --no-build --no-restore -m:4
```

## Configuration

KL stores local state under `~/.kl/`:

- `config.toml`: providers, models, policy, sandbox and review settings
- `credentials/<provider>.key`: provider keys managed by Core
- `sessions/`: Core-owned sessions and events
- `gui/state.json`: GUI layout and workspace state
- `mcp.toml`: enabled MCP servers

For component builds, point `KL_CORE_PATH` at a built `kl-core` binary or keep
the Core binary under `target/`.

## Next steps

- Read the [architecture overview](/en/reference/architecture/).
- Review the [security model](/en/reference/security/).
- See the repository `docs/` directory for protocol, plugin and GUI contracts.
