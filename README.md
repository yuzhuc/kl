# KL

KL is a local-first AI coding agent with a Rust trusted core, a native Rust
TUI, and a Tauri 3 desktop GUI with a bundled CEF/Chromium runtime.

- **Core:** Rust, JSON-RPC 2.0 over stdio, a local named-pipe/UDS server, or
  optional TCP/TLS.
- **TUI:** native Rust + Ratatui client in `tui/`; `kl` opens a Codex-style
  single-screen chat (transcript, composer, status line) with slash commands
  for status, approvals, memory and recent sessions.
- **SDK:** `sdk/` (`kl-sdk`), the only client SDK. It is split into `client/`,
  `session/`, `protocol` and `ffi/` modules with focused submodules, and is used
  directly by both the TUI and the Tauri Rust backend.
- **GUI:** Tauri 3 + CEF/Chromium + React/Vite desktop client in `gui/`. Its Rust backend
  connects to Core through `kl-sdk` and exposes commands/events to the web UI.
- **Legacy reference:** `gui/` contains the old Avalonia implementation and C#
  bridge. It is kept for reference only and is not part of the official build or
  release path.

The project is designed around local execution, explicit approvals, bounded
context, auditable tool calls and provider neutrality. Python is allowed for
development tooling, but product binaries and runtime do not depend on Python.

## Status

Core, TUI, security, context/memory tools, local multi-client transport and
release packaging are implemented. The official desktop shell is `gui/`:
it renders sessions, streaming events, tool activity, approvals, settings,
history, files, Git/PR views, browser tabs and local terminal tabs, while
sessions, providers, tools, policy, sandboxing and audit stay inside
`kl-core`. The Tauri backend currently connects to a local Core over stdio; the
legacy tray/background-daemon/login-startup flows remain in the `gui/`
reference project and are not yet ported. Real provider/MCP live smoke is still
open; it needs credentials or a configured local server.

## Architecture

```text
TUI (tui/)        GUI (gui/)        Headless / CI
    \                  /                       |
     +-------- kl-sdk (Rust) ------------------+
                     |
        JSON-RPC 2.0 / stdio / local socket
          (optional TCP/TLS remote Core)
                     |
              Rust Core (kl-core)
       Protocol / Sessions / Events / Audit
       Agent / Tools / Policy / Sandbox
       Providers / Skills / Hooks / MCP / Plugins
                     |
       Provider APIs (OpenAI-compatible, Anthropic, ...)
```

Core owns sessions, events, policy, sandboxing, audit, provider calls and tool
execution. The TUI uses `kl-sdk` directly, and the Tauri Rust backend uses the
same `kl-sdk` client primitives; clients never execute tools or call providers
directly. See [`docs/architecture/overview.md`](docs/architecture/overview.md).

## Repository layout

| Path | Purpose |
|---|---|
| [`tui/`](tui/README.md) | native Rust Ratatui terminal client over `kl-sdk` |
| [`crates/`](crates/README.md) | Rust core and capability crates |
| [`sdk/`](sdk/README.md) | Rust JSON-RPC/session SDK (`rlib` + `cdylib` FFI), used by the TUI and Tauri backend |
| [`gui/`](gui/) | official Tauri 3 (CEF) + React/Vite desktop GUI |
| `schemas/` | protocol and plugin JSON schemas |
| `tests/benchmarks/` | acceptance tasks and fixtures |
| `tests/` | protocol, provider and TLS fixtures |
| `tests/examples/` | demo task templates for the scripted demos |
| `plugins/` | plugin examples and host fixtures |
| [`scripts/`](scripts/README.md) | Python build, package, validation, benchmark and demo scripts |
| `docs/` | architecture, security, ADR and API docs |
| [docs-site/](docs-site/README.md) | Astro documentation website |
| `docs/plan/` | product overview, GUI/Codex migration plans and the hot-update draft |

Cargo intermediates remain under `target/`; Tauri build caches stay under
`gui/src-tauri/target/`. Final local builds are staged in `bin/`.

## Prerequisites

- Rust stable (see `rust-toolchain.toml`)
- Node.js 22+ for building the Tauri GUI
- CMake, Ninja and C/C++ build tools for the CEF runtime (first GUI build downloads CEF)
- Python 3.11+ for development tooling only
- Git

Release bundles include the native TUI, Core and Tauri GUI where supported;
users need no Rust, Node or Python toolchain.
Source builds need Rust and Node (the latter only for `gui/`).

## Build and run

```powershell
python scripts/build.py
```

The build script runs Rust checks and frontend tests, builds `kl-core`,
`kl-sandbox-runner`, the TUI and the Tauri GUI, then publishes to:

```text
Caches:        D:\kl\target, gui/src-tauri/target
Final outputs: D:\kl\bin\gui, D:\kl\bin\tui
```

The Tauri GUI embeds its frontend assets and runs on the bundled CEF runtime;
on Windows/Linux the CEF runtime files and `kl-core`/`kl-sandbox-runner` are
staged next to the GUI executable, while macOS ships them inside `gui/kl.app`. On Windows the script also
creates `.bat`/`.vbs` launchers; on Linux and macOS it creates `.sh` launchers.

For GUI-only development:

```powershell
cd gui
npm ci
npm test
npm run build
npm run tauri -- build --no-bundle
cargo test --manifest-path src-tauri/Cargo.toml
```

For component-level checks:

```powershell
cargo check --workspace
cargo build -p kl-sandbox --bins
cargo test --workspace
```

Common TUI commands:

```powershell
cargo run -p kl-tui -- doctor
cargo run -p kl-tui -- run "fix the failing test" --workspace . --yes
cargo run -p kl-tui -- chat --workspace .
cargo run -p kl-tui -- resume
cargo run -p kl-tui -- review --workspace .
cargo run -p kl-tui -- serve
```

After `python scripts/build.py`, start the desktop GUI with:

```powershell
D:\kl\bin\run-gui.vbs
```

The build stages `kl-core` and `kl-sandbox-runner` next to each app, and the
clients discover Core automatically. When running a component build, point
`KL_CORE_PATH` at a built `kl-core` binary or keep the `target/` directory next
to the executable.

## Main capabilities

- Provider-neutral agent loop with `build`, `plan`, `explore`, `review`,
  `verify` and `deep` presets.
- Built-in file, search, shell, git, worktree, job, subagent, memory, todo,
  `update_plan`, ask_user, `view_image`, Codex-style `apply_patch` and
  allowlisted `web_fetch` tools; OpenAI Responses routes can also enable hosted
  `web_search`.
  `request_permissions` adds explicit turn/session filesystem, glob-deny and
  network grants without bypassing hard safety or sensitive-path rules.
- Unified tool pipeline: validation, hooks, policy, approval, sandbox,
  execution, result bounds, audit and events.
- Codex-compatible `execpolicy` prefix rules (`allow` / `prompt` / `forbidden`)
  with strictest-match precedence, `host_executable` path declarations,
  `match`/`not_match` examples, and `kl execpolicy check` JSON output. Project
  `.kl/rules/*.rules` load from the git root through each ancestor only after
  explicit trust with `kl --trust` (`workspace.trust`); untrusted projects are
  ignored and explicitly `untrusted` entries cannot be overridden. The TUI
  checks `workspace.trust.get` at startup, session switch and `/cd`, prompting
  once to persist trust for unset projects while leaving explicit `untrusted`
  decisions silent and enforced.
- Windows AppContainer, Linux `bubblewrap` and macOS Seatbelt sandboxes.
- MCP server processes start through the active `SandboxManager`. Stdio
  servers and Streamable HTTP servers expose tools, resources, resource
  templates and prompts; HTTP uses `url` + optional `headers` in `mcp.toml`
  with `Mcp-Session-Id`, protocol-version headers, JSON or SSE responses, no
  redirects and bounded bodies. Configured `context_resources` are injected as
  bounded `mcp_resource` context, and `mcp.inspect` / `mcp.reload` /
  `mcp.resource.read` / `mcp.prompt.get` back CLI `kl mcp
  list|inspect|reload|read|prompt` and TUI `/mcp` (`r` reload).
  `mcp.resource.subscribe` / `mcp.resource.unsubscribe` track subscriptions in
  `mcp.inspect`, consume stdio notifications and Streamable HTTP GET SSE
  streams, and emit transient `mcp.event` notifications (`resource_updated`,
  `resources_list_changed`, `tools_list_changed`, `prompts_list_changed`)
  without writing session rollout. List-change notifications mark MCP catalogs
  dirty; the next Core dispatch re-lists tools/resources/templates/prompts,
  updates `mcp.inspect`, and re-registers tools (including hook wrappers)
  without `mcp.reload`. `resource_updated` notifications for configured
  `context_resources` re-read those URIs on the next dispatch and rebuild the
  bounded 16KB/64KB `mcp_resource` prompt context. CLI adds
  `kl mcp subscribe|unsubscribe|watch` and TUI `/mcp` toggles subscriptions
  with `s` and refreshes on list changes.
- Persistent sessions with event projection, resume, fork and approval rules.
- Persistent read-only subagent sessions with parent links, isolated events,
  continuation/steering, wait/interrupt/close/resume, CLI `kl subagent ...` and
  TUI `/subagent` / `/subagents`; child sessions cannot spawn subagents and do
  not receive interactive approval or user-input prompts.
- Persistent side conversations with `kind = side` and `parent_session_id`.
  Forks inherit transcript context but inject a hidden reference-only boundary
  and side policy, omit the parent Goal, filter the `subagent` tool, block
  rename/goal mutation and support `session.side.start/list/close`, CLI
  `kl side list|start|close`, and TUI `/side` / `/btw` with Ctrl+C or Ctrl+/
  return/toggle behavior.
- Persistent Agent Command Center backed by `session.pin`, `session.hide`,
  `session.stop` and hidden-aware `session.list`: pinned/hidden metadata
  survives restarts, stopping cancels an active Turn, and TUI `/agents` shows
  parent/child sessions with Workspace/Status/Kind/Model groupings, Pinned and
  Archived sections, search/filter, new task, new worktree, fork, rename,
  stop, archive, delete, hide, pin and resume actions. CLI `kl agents` opens the
  same center in a TTY or prints grouped sessions when piped, while
  `kl agents presets` keeps the preset listing.
- Persistent Session Goals with budgets, automatic continuation, a `goal` tool,
  CLI/TUI management and `goal.updated` events; model-advertised Persistent
  reasoning mode is carried into OpenAI requests as `disabled`.
- Optional local server with attach/replay, sequence de-duplication, reconnect,
  one-writer session leases and read-only observer clients.
- Remote Core over TCP or TLS (`kl-core --serve --listen host:port --token ...`,
  optional `--tls-cert` / `--tls-key` with a pinned fingerprint); SDK and TUI
  clients connect with `KL_CORE_ENDPOINT` / `KL_CORE_TOKEN` /
  `KL_CORE_TLS_FINGERPRINT` (see `docs/remote-core.md`).
- Tauri desktop GUI with session history, streaming assistant/reasoning events,
  tool cards and diffs, `allow` / `allow_session` / `deny` approvals, cancel,
  model/provider/agent settings, project and library pages, browser tabs and
  local terminal tabs.
- Read-only observer sessions when another client holds the write lease.
- Automatic model-summary context compaction with mechanical fallback, explicit
  `/compact`, and a 23-task acceptance harness.
- Context inspection through `session.context`, explicit `session.new_context`
  window resets that preserve full history, and traced `context.sources` /
  `context.window_reset` events; CLI `kl context` / `kl new-context` and TUI
  `/context` / `/new-context` expose the same Core operations.
- Ordered lifecycle hooks for `session_start`, `user_prompt_submit`, `pre_tool`,
  `post_tool`, `stop` and `subagent_stop`: JSON on stdin, explicit deny/reason
  and bounded additional-context JSON output, 5-second timeout, `hook.list`,
  CLI `kl hooks` and TUI `/hooks`. Additional context is also emitted as typed
  `hook.prompt` / `HookPrompt` Items with per-run IDs for CLI JSONL, Core
  history, attach replay and TUI `hook prompt:` cells.
- Workspace and user memory injection with bounded prompt size and `/memory`.
- Shell commands support `tty=true`; `tty=true` uses portable-pty where the
  sandbox backend supports it.
- Core-managed background processes share a persisted registry between the
  model `job` tool and `process.*` RPCs, with sandboxed PTY or pipe fallback;
  TUI `/ps` lists the current session and Enter opens a vt100 terminal pane with
  bounded scrollback, ANSI/truecolor attributes, alternate-screen support,
  immediate raw key/paste forwarding (including application cursor and function
  keys), resize and reconnect resync. `Ctrl+]` detaches, `Ctrl+R` resizes,
  `Ctrl+T` stops, Shift+arrows/PageUp/PageDown scroll history, and `/stop`
  cleans the current session's processes.
- Cross-session conversation search scans live sessions and persisted rollouts
  through Core `session.search`, with pagination, workspace/session/archived
  filters and case-insensitive UTF-8-safe snippets; a persisted, automatically
  rebuilt content index avoids rescanning unchanged rollouts, and CLI `kl
  search` / TUI `/search` share the same Core operation.
- Core exposes stable typed session items through `session.item.list` and
  `session.item.read`: user/assistant messages, reasoning, command/tool
  executions, image views, MCP tool calls, file changes (including diffs),
  errors, context compactions, proposed plans and Plan updates carry stable IDs,
  status, timestamps and revisions. Exact item-ID cursor
  pagination covers active in-progress turns as well as persisted history, and
  the TUI transcript/replay/preview paths consume this contract directly while
  `session.history` remains compatible.
- Live `event` notifications keep raw `CoreEvent` compatibility and add
  optional typed `items` (`item.started` / `item.updated` / `item.completed`)
  projected by Core for streaming messages, tools, file changes, searches,
  image views, MCP tool calls, checklist Plan updates, proposed-plan streams,
  compaction, errors and subagent activity; successful `update_plan` calls emit `plan.updated` and are
  hidden from generic tool cards, while Plan mode rejects the control tool and
  streams standalone `<proposed_plan>` blocks through `plan.delta` as stable
  `plan` Items. The TUI prefers those Items and falls back to raw events with
  older Core builds.
- Configurable terminal chrome: TUI `/statusline` and `/title` toggle and persist
  `[ui] status_line` / `terminal_title` items in `tui.toml`, update the OSC
  terminal title live, clear it on exit, and support `--no-alt-screen` inline
  viewport launches on the primary terminal screen. `/tui` saves the next-launch
  `Fullscreen` or `Scrollback` preference as `[ui] fullscreen_transcript` without
  changing the running terminal; explicit launch flags still override it.
- `--no-alt-screen` commits completed transcript cells into native terminal
  scrollback while keeping streaming responses and running tools in the inline
  viewport; `[ui] raw_output_mode` and `/raw` select copy-friendly raw output.
- Local terminal notifications emit OSC 9, OSC 777, or BEL for completed turns,
  approvals, and user questions with focus filtering, custom event selection,
  tmux passthrough, Ghostty byte limits, and UTF-8-safe sanitization.
- A bounded first-run host screen-reader probe (Windows Narrator/SPI, macOS
  VoiceOver, Linux AT-SPI/Orca) defaults motion to reduced unless animations
  were explicitly configured, persists its one-time marker, and preserves
  surrounding `tui.toml` content.
- Transcript rendering incrementally caches settled cells, re-renders only the
  active streaming/tool tail each frame, and clones only the visible viewport;
  the settled-line cache is bounded to 4096 lines, rehydrates older viewports
  on demand, and invalidates on session, width, theme, raw/verbose mode, and
  inline commits.
- TUI transcript character/word/line selection via keyboard (`Ctrl+Space` or
  shared `leader [`; Shift/word/line motions; `v`/`V`) and mouse (click,
  double/triple click, Shift-click, drag), with Unicode grapheme/display-width
  highlighting, cross-line copy, and anchor relocation across history paging;
  Agent Command Center (`leader a`), main-composer focus (`leader c`, also
  returning from side conversations), agent-preset picker (`leader p`), retained
  warnings (`F2`), latest-activity focus (`F4`) with inline disclosure
  (`Enter`/`Left`/`Right` collapse or expand, arrows/`PageUp`/`PageDown`/`Home`/
  `End` browse), live transcript-overlay refresh across Core/RPC updates and
  reconnects preserving cursor, selection, search and marked blocks, the
  togglable `?` shortcut guide, and remappable list left/right actions run
  through the same
  configurable keymap and restore selection state on `Esc`. The shared leader
  defaults to `Ctrl+X`, supports safe multi-prefix remapping, and lets implicit
  Codex defaults yield to explicitly configured shortcuts. A dedicated `chat`
  context evaluates `Alt+,`/`Alt+.` effort changes, `Shift+Left/Right` queue
  and question navigation, `Ctrl+]` question skip, configurable unbound
  previous/next permission-mode stepping, one-row `scroll_up`/`scroll_down`,
  and an `interrupt_turn` close/cancel alias before composer fallback; legacy
  composer aliases remain accepted under `[keymap.chat]`. A separate `editor`
  context owns Codex editing actions after `composer` and before `global` (popups
  remain first): Enter submits, Shift+Enter/Ctrl+J inserts a newline, Unicode word
  motion and `Ctrl+A`/`Ctrl+E` line-edge crossing apply, `Ctrl+K`/`Ctrl+U` kills and
  Vim share one register, `Ctrl+Y` yanks it, `kill_whole_line` is configurable, and
  legacy `[keymap.composer]` edit keys are routed to `editor`. `Ctrl+O` copies the
  last response. Pager navigation
  distinguishes full-page (`PageUp`/`PageDown`, `Ctrl+B`/`Ctrl+F`) from
  half-page (`Ctrl+U`/`Ctrl+D`), and accepts Codex `scroll_up/down`,
  `jump_top/bottom`, and `close_transcript` aliases. `ui_snapshots` freezes all
  35 overlay kinds at 96x24 under reduced motion; detail-only overlays use the
  full body width without an empty-list message or stray divider. Pending image
  attachments decode within a 32 MiB budget and render side-by-side 6x3
  thumbnails with Kitty graphics, iTerm2 OSC 1337, or 64-color Sixel; other
  terminals keep the path and metadata label, and Sixel without window pixel
  metrics falls back to the label. Transcript Markdown images (resolved only
  inside the session workspace) and successful `view_image` tool results use
  the same protocol encoders with stable IDs, reserve up to 32x8 rows, follow
  transcript scrolling/viewport clipping, and keep the textual placeholder
  when rendering is unavailable; raw output never emits image placements.
- Approval modals support full-screen inspection (`Ctrl+A`) with PgUp/PgDn over
  long arguments plus `o` to open the matching tool record and return to the
  pending approval without losing it. `y` allows once, `p` allows a proposed
  prefix, `a`/`s` allows for the session, `d` declines while the turn continues,
  and `n`/`c`/`Esc` cancel the active turn while clearing its queued decisions;
  permission requests use the same full-screen scroll path but deny only the
  current permission request. Structured questions preserve per-question
  answers while moving backward/forward through the question stack; `Ctrl+]`
  skips the focused question and omits it from the submitted answer map
  (submitting remaining answers, or an empty map if all were skipped).
- TUI transcript Markdown renders tables and language-tagged code blocks with
  basic comment/string/keyword highlighting, nested/task lists, nested
  blockquotes, emphasis/strikethrough, escapes, inline links, autolinks, and image
  links with local workspace raster previews or visible fallbacks; transcript selection also supports Markdown
  table cells with `m`, cell-by-cell keyboard movement, triple-click cells,
  rectangular drag, escaped pipes, and Markdown table copy; the composer Vim mode supports
  `d/c/y` operators, numeric counts, cross-line word motions, line-local
  `f/F/t/T` find/till motions, `iw/aw/iW/aW` and paired quote/bracket text
  objects, `r/R/s/S` replace/substitute modes, `/`/`?`/`n`/`N` search with
  operator support and highlighting, semantic `.` repeat for edits/motions in
  insert and operator commands, yank/paste registers and grouped undo.
- `kl exec --json` emits a Codex-style JSONL stream (`thread.started`, turn and
  item lifecycle events, approvals/user input, and a `kl.result` compatibility
  record) while keeping diagnostics on stderr. Prompts come from argv or stdin,
  `--output-schema` validates the final JSON object, and `kl features` /
  `kl debug` (both with `--json`) expose handshake features and redacted
  diagnostics. `kl exec resume|fork|review`, top-level `resume|fork`,
  `--last`, `--all`, and `--ephemeral` are supported; ephemeral sessions keep
  events and attachments in Core memory and leave no session files. Review
  accepts `--uncommitted`, `--base`, `--commit`, `--title`, and JSON output.
- Transient provider retry with exponential backoff and cancellation.
- Built-in model catalog and per-turn/cumulative token usage with `/cost`.

## Configuration

Core reads user configuration from `~/.kl/`:

- `config.toml` — providers, models, agent, policy, sandbox and review settings.
- `credentials/<provider>.key` — provider API keys, managed by Core.
- `agents/*.toml` — custom agent presets.
- `skills/` — user-level skills.
- `hooks.toml` — trusted lifecycle hook commands.
- `mcp.toml` — enabled MCP stdio and Streamable HTTP servers.
- `sessions/` — Core-owned sessions, messages and events.
- `plugins/` — shared local plugin directory used by the GUI and Core.
- `processes.json` — Core-managed background process registry; stale running
  entries are marked `lost` after restart.

The Tauri GUI stores its own UI state (`state.json`) in the platform app-data
directory managed by Tauri. Provider, model and credential changes are written
through Core RPCs; the GUI never reads `credentials/*.key` and only shows whether
a key is configured.

Workspace-level `AGENTS.md`, `.kl/memory/` and project skills are discovered.
Project instruction discovery defaults to the `.git` root-to-workspace
`AGENTS.override.md`/`AGENTS.md` chain; `[agent] project_root_markers` changes
the stopping markers, `project_doc_fallback_filenames` adds ordered fallback
filenames, and `project_doc_max_bytes` caps the combined project instruction
budget (empty markers or a zero budget disable that part). Home discovery
prefers `AGENTS.override.md` before `AGENTS.md`; the same markers bound trust
and trusted project `.kl/rules` discovery.
See [`docs/security/policy.md`](docs/security/policy.md) for the permission
model. Permission modes include `ask`, `plan`, `acceptEdits`, `dontAsk`, `auto`
and `read-only`; unknown model prices are never invented.

`[policy] execpolicy_rules = ["rules/default.rules"]` loads one or more
Codex-style rule files relative to `config.toml`; `resolve_host_executables`
opts into declaration-gated basename fallback for absolute command paths.
`kl --trust` persists the canonical git project root under
`[projects."<path>"] trust_level = "trusted"` so later TUI/CLI launches load
that project's `.kl/rules/*.rules` from the repository root down to the active
workspace directory. Interactive TUI clients show the disclosure and confirm
prompt when a project is unset; cancelling never writes the trust decision.

## Sandbox and security

- `strict` is the default sandbox mode. It requires a real OS backend and fails closed when unavailable.
- Windows uses AppContainer with filesystem, child-process and loopback network
  isolation.
- Linux uses `bubblewrap` with read-only host mounts, writable workspace roots
  and an isolated network namespace when network access is denied.
- macOS uses a deny-by-default Seatbelt profile through `sandbox-exec`.
- Shell commands and MCP stdio servers run through the same sandbox boundary;
  Streamable HTTP servers connect only to explicit http(s) URLs and do not
  follow redirects.
- The GUI's integrated local terminal is a user-owned interactive shell outside
  Core, so it is not sandboxed, approval-gated or audited by KL.
- High-risk actions require approval. A decision can be `allow`, `deny`, or
  `allow for this session` (`allow_session`), or `allow_prefix` for a Core
  proposed shell prefix. Prefix approvals append a deduplicated `prefix_rule`
  to `~/.kl/rules/default.rules` and update the active policy; session rules
  are persisted in session state. Project rules are never loaded from an
  untrusted repository.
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

- Real provider/MCP live smoke requires credentials or a local MCP server.
- A packaged `kl serve` smoke test is still pending; Windows bundles include
  `kl-sandbox-runner.exe`.
- The Tauri GUI ships in Windows/macOS release bundles, but packaged smoke is
  not yet run on real release runners. Linux bundles ship the TUI only.
- Tauri GUI tray/background-daemon/login-startup behavior and saved remote Core
  connections have not yet been ported from the legacy `gui/` reference.
- Provider prompt caching is not complete. Session rewind is available through
  `turn.start` (`rewind_from_seq`); it hides the old event interval from history
  and attach replay, but does not undo tool side effects. Forked sessions copy
  messages without their events, so rewind/regenerate is unavailable there.
- MCP startup connections use the Core launch workspace; `mcp.reload` switches
  to the current session workspace, while per-session MCP client lifecycles
  remain pending.
- OAuth/login flows for MCP are deliberately excluded.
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
- [`docs/gui/mvp-spec.md`](docs/gui/mvp-spec.md) — Tauri GUI architecture and
  interaction contract
- [`docs/plan/`](docs/plan/) — product overview, GUI/Codex migration plans and the
  hot-update draft
