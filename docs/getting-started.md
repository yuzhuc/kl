# Getting started

KL is a local-first AI coding agent with a Rust Core and C# clients. This page
covers the source build and the shortest path to running the TUI and GUI.

## Prerequisites

- Rust stable, pinned by `rust-toolchain.toml`
- .NET 10 SDK
- Python 3.11+ for development tooling only
- Git

Release bundles include their runtime. Source builds require Rust and .NET.

## Build

From the repository root:

```powershell
python scripts/build.py
```

The build writes the user-facing applications to:

```text
bin/gui
bin/tui
```

The default build is self-contained. Use `--framework-dependent` for smaller
packages that require the .NET 10 Runtime, or `--single-file` to embed the
runtime and dependencies in the client executable.

## Run

TUI commands:

```powershell
dotnet run --project tui/Kl.Tui -- doctor
dotnet run --project tui/Kl.Tui -- chat --workspace .
dotnet run --project tui/Kl.Tui -- run "fix the failing test" --workspace . --yes
dotnet run --project tui/Kl.Tui -- review --workspace .
```

Desktop GUI:

```powershell
bin/run-gui.bat
```

Closing the GUI window hides it to the tray while the local Core keeps running.
Clients in the same KL home reuse that Core, with one writer lease per session.

## Component checks

```powershell
cargo check --workspace
cargo test --workspace --lib
dotnet build kl.sln
dotnet test kl.sln --no-build --no-restore -m:4
```

## Configuration

KL stores local state under `~/.kl/`:

- `config.toml`: providers, models, agent, policy, sandbox and review settings
- `credentials/<provider>.key`: provider keys managed by Core
- `sessions/`: Core-owned session data and events
- `gui/state.json`: GUI layout and workspace state
- `mcp.toml`: enabled MCP servers

Clients never read provider key files directly. The GUI sends provider and model
changes through Core RPCs and only displays whether a key is configured.

For component builds, set `KL_CORE_PATH` to a built `kl-core` binary or keep a
Core binary under `target/`.

## Related

- [`architecture/overview.md`](architecture/overview.md): process model and
  protocol
- [`security/policy.md`](security/policy.md): approvals and sandboxing
- [`project-structure.md`](project-structure.md): repository layout
- [`../README.md`](../README.md): project overview