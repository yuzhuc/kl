# KL

KL is a local-first AI coding agent with a Rust trusted core and C# clients.

- **Core:** Rust, JSON-RPC 2.0 over stdio or a local named-pipe/UDS server.
- **TUI:** C# Terminal.Gui v2 client in `tui/Kl.Tui`; `kl` opens a Codex-style
  single-screen chat (transcript, composer, status line) with slash commands
  for status, approvals, memory and recent sessions.
- **GUI:** Avalonia 12.1.4 desktop client in `gui/Kl.Gui`.
- **Shared client:** `sdk/Kl.Client`, used by both the TUI and the GUI.

The project is designed around local execution, explicit approvals, bounded
context, auditable tool calls and provider neutrality. Python is allowed for
development tooling, but product binaries and runtime do not depend on Python.

## Status

Core, TUI, security, context/memory tools, local multi-client transport and
release packaging are implemented. The GUI is a `Kl.Client` protocol client:
sessions, streaming events, tool activity, approvals, cancellation, history and
automation all run inside `kl-core`, and provider/model/API-key configuration is
managed by Core. The local core runs as a detached `kl-core --daemon` process:
closing the window hides the GUI to the tray while the core keeps serving other
clients, and the tray's quit action stops both. Login startup (Windows, Linux
and macOS) launches `kl.exe --tray`. The release bundle ships the GUI under
`gui/` on Windows and macOS RIDs. Real provider/MCP live smoke is still open; it
needs credentials or a configured local server.

## Architecture

```text
TUI (tui/Kl.Tui)     Headless/CI          kl GUI (gui/Kl.Gui)
        \                  |                  /
         \                 |                 /
          +----------- Kl.Client -----------+
                             |
            JSON-RPC 2.0 / stdio or local socket
                             |
                      Rust Core (kl-core)
              Protocol / Session / Events / Audit
              Agent / Tools / Policy / Sandbox
              Provider adapters / Skills / Hooks / MCP / Plugins
                             |
             Provider APIs (OpenAI-compatible, Anthropic, ...)
```

The Core owns sessions, events, policy, sandboxing, audit, provider calls and
tool execution. TUI, GUI and headless clients access it through `Kl.Client` and
never execute tools or call providers directly. See
[`docs/architecture/overview.md`](docs/architecture/overview.md).

## Repository layout

| Path | Purpose |
|---|---|
| [`crates/`](crates/README.md) | Rust core and capability crates |
| `tui/Kl.Tui` | C# terminal client |
| `tui/Kl.Tui.Tests` | TUI, protocol and core integration tests |
| `gui/Kl.Gui` | Avalonia desktop client over `Kl.Client` |
| `gui/Kl.Gui.Tests` | GUI view-model and service tests |
| `gui/Kl.Gui.HeadlessTests` | Avalonia headless window and interaction tests |
| [`sdk/Kl.Client`](sdk/README.md) | reusable C# JSON-RPC/session client |
| `schemas/` | protocol and plugin JSON schemas |
| `benchmarks/` | acceptance tasks and fixtures |
| `tests/` | cross-language contract, provider and TLS fixtures |
| `plugins/` | plugin examples and host fixtures |
| [`scripts/`](scripts/README.md) | Python build, package, validation, benchmark and demo scripts |
| `docs/` | architecture, security, ADR and API docs |
| [docs-site/](docs-site/README.md) | Bun/Astro documentation website |
| `plan/` | product, UI, hot-update plans and the project handoff note |

Cargo and .NET intermediates remain in repository cache directories. Final local builds are staged to `D:\kl\bin`.

## Prerequisites

- Rust stable (see `rust-toolchain.toml`)
- .NET 10 SDK
- Python 3.11+ for development tooling only
- Git

Release bundles are self-contained or use the bundled runtime; users do not
need a local Rust toolchain. Source builds need Rust and .NET.

## Build and run

```powershell
python scripts/build.py
```

The build script keeps Cargo and .NET caches inside the repository and publishes
the final GUI/TUI files to the `bin` directory under the repository root:

```text
Caches:        D:\kl\target, project bin/obj directories
Final outputs: D:\kl\bin\gui, D:\kl\bin\tui
```

Local builds are self-contained by default and include the .NET 10 runtime, so
the output runs without a separate runtime install. Pass `--framework-dependent`
for a smaller lean build that requires the .NET 10 Runtime on the target machine
(on Windows, the .NET 10 Desktop Runtime includes it). Pass `--single-file` to
embed the runtime and dependencies into `kl.exe`, leaving only `kl.exe`,
`kl-core.exe` and `kl-sandbox-runner.exe` in each app directory. The script
detects the current OS/architecture automatically and creates `.bat` launchers
on Windows or `.sh` launchers on Linux/macOS. On Windows, the Rust binaries link
the C runtime statically, so they do not need the Visual C++ Redistributable.

For component-level development:

```powershell
cargo check --workspace
cargo test --workspace --lib
dotnet build kl.sln
dotnet test kl.sln --no-build --no-restore -m:4
```

The `-m:4` test command runs the independent GUI, TUI and headless test
projects in parallel. Use the project-specific `dotnet test ... --filter`
commands when iterating on one area.

Common TUI commands:

```powershell
dotnet run --project tui/Kl.Tui -- doctor
dotnet run --project tui/Kl.Tui -- run "fix the failing test" --workspace . --yes
dotnet run --project tui/Kl.Tui -- chat --workspace .
dotnet run --project tui/Kl.Tui -- resume
dotnet run --project tui/Kl.Tui -- review --workspace .
dotnet run --project tui/Kl.Tui -- serve
```

After `python scripts/build.py`, the desktop GUI can be started with:

```powershell
D:\kl\bin\run-gui.bat
```

Closing the window hides it to the tray; `kl.exe --tray` starts hidden for login
startup. The tray icon toggles the window (bringing it forward when covered) and
its quit action sends `kl.shutdown` to the local core before exiting.

The build stages `kl-core.exe` and `kl-sandbox-runner.exe` next to each app, and
the clients find Core automatically. When running from a component build, point
`KL_CORE_PATH` at a built `kl-core` binary or keep the `target/` directory next
to the executable.

## Main capabilities

- Provider-neutral agent loop with `build`, `plan`, `explore`, `review`,
  `verify` and `deep` presets.
- Built-in file, search, shell, git, worktree, job, subagent, memory, todo,
  ask_user and allowlisted web_fetch tools.
- Unified tool pipeline: validation, hooks, policy, approval, sandbox,
  execution, result bounds, audit and events.
- Windows AppContainer, Linux `bubblewrap` and macOS Seatbelt sandboxes.
- MCP server processes start through the active `SandboxManager`.
- Persistent sessions with event projection, resume, fork and approval rules.
- Optional local server with attach/replay, sequence de-duplication, reconnect,
  one-writer session leases and read-only observer clients.
- Remote Core over TCP or TLS (`kl-core --serve --listen host:port --token ...`,
  optional `--tls-cert` / `--tls-key` with a pinned fingerprint); GUI, TUI and
  CLI clients connect with `KL_CORE_ENDPOINT` / `KL_CORE_TOKEN` /
  `KL_CORE_TLS_FINGERPRINT` (see `docs/remote-core.md`).
- Avalonia desktop GUI over `Kl.Client`: session list and rich history,
  streaming assistant/reasoning events, tool cards with diffs, `allow` /
  `allow_session` / `deny` approvals, cancel, Core status with retry,
  read-only observer sessions when another client holds the write lease,
  and a Codex-style right-hand panel with WebView2 browser tabs and local
  terminal tabs.
- GUI surfaces backed by Core RPCs: per-turn agent preset, quality mode, model
  and reasoning effort (tiers from the model's `reasoning_efforts`, choice
  remembered per model), the audit log, skill bodies, approval-mode sync and
  plugin reload.
- Remote Core mode disables local-only Git/worktree/import actions and accepts
  server-side workspace paths.
- Automatic model-summary context compaction with mechanical fallback, explicit
  `/compact`, and a 23-task acceptance harness.
- Workspace and user memory injection with bounded prompt size and `/memory`.
- Shell commands support `tty=true`; `tty=true` uses portable-pty where the
  sandbox backend supports it.
- Transient provider retry with exponential backoff and cancellation.
- Built-in model catalog and per-turn/cumulative token usage with `/cost`.

## Configuration

KL reads user configuration from `~/.kl/`:

- `config.toml` — providers, models, agent, policy, sandbox and review settings.
- `credentials/<provider>.key` — provider API keys, managed by Core.
- `agents/*.toml` — custom agent presets.
- `skills/` — user-level skills.
- `mcp.toml` — enabled MCP stdio servers.
- `gui/state.json` — desktop GUI UI state (workspaces, layout, automations,
  per-model reasoning effort);
  sessions, messages and events are owned by Core under `sessions/`.
- `plugins/` — shared local plugin directory used by the GUI and Core.

The GUI settings page reads Core runtime information (version, protocol,
provider/model, API-key configured flag, Core path and KL home). Provider,
model and credential changes are written through Core RPCs; the GUI never reads
`credentials/*.key` and only shows whether a key is configured. The GUI
automatically migrates legacy `%LOCALAPPDATA%\DeepSeekHarnessGui` data into
`~/.kl/gui` and removes the old directory.

Workspace-level `AGENTS.md`, `.kl/memory/` and project skills are discovered.
See [`docs/security/policy.md`](docs/security/policy.md) for the permission
model. Permission modes include `ask`, `plan`, `acceptEdits`, `dontAsk`, `auto`
and `read-only`; unknown model prices are never invented.

## Sandbox and security

- `strict` is the default sandbox mode. It requires a real OS backend and fails closed when unavailable.
- Windows uses AppContainer with filesystem, child-process and loopback network
  isolation.
- Linux uses `bubblewrap` with read-only host mounts, writable workspace roots
  and an isolated network namespace when network access is denied.
- macOS uses a deny-by-default Seatbelt profile through `sandbox-exec`.
- Shell commands and MCP servers run through the same sandbox boundary.
- The GUI's integrated local terminal is a user-owned interactive shell outside
  Core, so it is not sandboxed, approval-gated or audited by KL.
- High-risk actions require approval. A decision can be `allow`, `deny`, or
  `allow for this session` (`allow_session`); session rules are persisted in
  session state.
- `web_fetch` requires a configured allowlist, revalidates every redirect and
  rejects loopback, private, link-local, multicast and userinfo URLs.

## Release

Releases run only when the `release` workflow is started manually from GitHub
Actions (`workflow_dispatch`). It reads the workspace version, creates
`v<version>-rc1` and then `-rc2`, `-rc3`, and so on. It retains
only the current `v<major>.<minor>.` series and publishes archives without `.sha256` files.

The current release matrix is:

```text
Windows: win-x64, win-arm64
Linux:   linux-x64, linux-arm64
macOS:   osx-arm64
```

The RID list is final: adding or removing a RID requires an ADR. See
[`docs/adr/0011-release-rid-matrix.md`](docs/adr/0011-release-rid-matrix.md)
and the release matrix in
[`docs/architecture/overview.md`](docs/architecture/overview.md).

## Known gaps

- Real Provider/MCP live smoke requires credentials or a local MCP server.
- A packaged `kl serve` smoke test is still pending; Windows bundles now include
  `kl-sandbox-runner.exe`.
- The GUI is a Core client and ships in Windows/macOS release bundles, but the
  packaged app has not been launched on real release runners. Linux bundles
  still ship the TUI only. The tray is verified on Windows; login startup has
  not been verified on any platform, and the Linux/macOS tray path is untested.
- Provider prompt caching is not complete. Session rewind is available through
  `turn.start` (`rewind_from_seq`); it hides the old event interval from history
  and attach replay, but does not undo tool side effects. Forked sessions copy
  messages without their events, so rewind/regenerate is unavailable there.
- MCP servers start in the Core startup workspace, not a per-session workspace.
- PTY under Windows AppContainer fails closed because that backend cannot be
  wrapped by an external PTY runner.
- The repository split into GUI/SDK/plugin repositories has not started.

## Documentation

[`docs/README.md`](docs/README.md) is the documentation index. Main entry
points:

- [`docs/getting-started.md`](docs/getting-started.md) — prerequisites,
  source build, run commands and component checks
- [`docs/deployment.md`](docs/deployment.md) — release bundles, remote Core,
  TLS, upgrade and rollback
- [`docs/architecture/overview.md`](docs/architecture/overview.md) — process
  model, transports, protocol, sessions and boundaries
- [`docs/project-structure.md`](docs/project-structure.md) — repository layout
  and crate/project responsibilities
- [`docs/security/policy.md`](docs/security/policy.md) — policy, approvals,
  memory, network and sandbox security
- [`docs/gui/mvp-spec.md`](docs/gui/mvp-spec.md) — GUI architecture and
  interaction contract
- [`plan/`](plan/) — product, GUI, UI and hot-update plans plus the project
  handoff note
