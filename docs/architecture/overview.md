# KL architecture

## Process model

```text
TUI (tui/)       GUI (gui/)       Headless/CI
    \                  /                      |
     +-------- kl-sdk (Rust) -----------------+
                     |
        JSON-RPC 2.0 / stdio or local socket
          (optional TCP/TLS remote Core)
                     |
              Rust Core (kl-core)
      Emitter + JSON-RPC request handling
      ProviderRouter + Agent runtime
      SessionStore + EventHub
      PolicyEngine + SandboxManager
      ToolRegistry + AuditLog
      Provider adapters / Skills / Hooks / MCP / Plugins
                     |
     Provider APIs (OpenAI-compatible, Anthropic, ...)
```

The Rust Core is the only process that executes tools, calls providers, writes
sessions or evaluates policy for protocol clients. The TUI uses `kl-sdk`
directly. The official Tauri GUI (`gui/`) has a Rust backend that uses
`kl-sdk` to connect to `kl-core`, emit Core events to the React web UI and
expose Tauri commands; headless clients use `kl-sdk` directly as well. The GUI
is a protocol client only and never executes a tool, calls a provider or
evaluates policy itself. The integrated local terminal is the exception: it
launches a user-owned interactive shell directly on the client machine and is
not covered by Core sandboxing, approval or audit.

The legacy `gui/` directory keeps the previous Avalonia GUI and C# P/Invoke
bridge for reference. It is not part of the official build or release path.

## Repository boundaries

| Layer | Responsibility |
|---|---|
| `kl-protocol` | Wire envelopes, events, errors, DTOs and stable constants |
| `kl-core` | stdio/local server, sessions, agent orchestration and extension wiring |
| `kl-agent` | Provider-neutral turn loop, tool dispatch, compaction and retries |
| `kl-provider` | OpenAI Chat, Anthropic, Responses and scripted/plugin routes |
| `kl-tools` | Built-in tools, metadata, policies and the unified tool pipeline |
| `kl-policy` | Action/resource evaluation and stage-scoped access |
| `kl-sandbox` | OS sandbox backends, probing and launch helpers |
| `kl-store` | Session metadata, state projection and event log |
| `kl-audit` | Rotated JSONL audit plus SQLite query index |
| `kl-review` | Diff, security and optional LLM review pipeline |
| `kl-index` | Shallow repository symbols and test selection hints |
| `kl-plugin-host` | Sidecar/WASM plugin supervision and integrity checks |
| `kl-sdk` (`sdk/`) | Rust client SDK split into `client`, `session`, `protocol` and `ffi` modules |
| `kl-tui` | Ratatui terminal client and approval presentation over `kl-sdk` |
| `gui/` | Official Tauri 3 (CEF/Chromium) + React/Vite GUI with a Rust backend over `kl-sdk` |
| `gui/` | Legacy Avalonia GUI and C# bridge kept as reference only |

## Protocol and transports

- One JSON-RPC 2.0 message per line over stdio or a local socket.
- `kl.handshake` negotiates the protocol version before session/turn methods.
- `kl.ping` and `kl.doctor` work before the handshake for diagnostics.
- `kl serve` uses a Windows named pipe or a Unix/macOS filesystem UDS.
- `kl-core --serve --listen host:port` serves the same protocol over TCP,
  optionally with TLS and a pinned certificate fingerprint, for remote
  clients (see [`../remote-core.md`](../remote-core.md)).
- The Tauri GUI currently starts a local `kl-core` child over stdio through
  `kl-sdk`. The `kl-sdk` connection layer also supports connecting to a detached
  local server or remote TCP/TLS Core. The legacy tray, background-daemon and
  login-startup flows lived in the removed Avalonia GUI and have not yet been
  ported to `gui/`.
- `server.info` exposes the endpoint and transport.
- `session.attach` replays stored events after `after_seq` and subscribes the
  connection to live events. Clients that load history through the protocol can
  skip the initial replay while still recording `last_seq`.
- `session.lease` enforces one writer per session; a second client remains
  attached as a read-only observer. `session.detach` releases the subscription
  and lease. Rename, delete, archive and compact are rejected while another
  client holds the lease; sessions nobody has leased can still be managed from
  the history list. `session.fork` only reads its source and stays available.
- Core events are notifications with `method: "event"` and a per-session,
  monotonically increasing `seq`. Clients de-duplicate by `session_id + seq`.
- `schemas/protocol/v1` is the contract; Rust method and event constants are
  checked against the schema by `scripts/check_protocol.py`.
- Shared fixtures live under `schemas/protocol/v1/fixtures`.
- The TUI and Tauri backend consume the same session/event contract through
  `kl-sdk`; transport selection (stdio child process, discovered local server
  or TCP/TLS endpoint) lives in the Rust SDK, not in client views.

Representative methods include `session.create`, `session.resume`,
`session.history`, `session.item.list`, `session.item.read`, `session.attach`,
`session.lease`, `turn.start`,
`turn.cancel`, `tool.approval.respond`, `memory.*`, `provider.*`, `skill.*`,
`hook.list`, `mcp.list`, `mcp.inspect`, `mcp.reload`, `mcp.resource.read`,
`mcp.resource.subscribe`, `mcp.resource.unsubscribe`, `mcp.prompt.get`,
`plugin.*`, `review.run` and `audit.tail`. MCP subscription activity is pushed
through transient `mcp.event` notifications rather than rollout events.

`turn.start` may override the provider/model, agent preset, quality mode and
`reasoning_effort` for that turn only. The effort is validated against the
model's advertised `reasoning_efforts` and never rewrites configuration.

## Sessions, replay and reconnect

- Each session is a rollout file under `sessions/YYYY/MM/DD/`: a meta line,
  event lines and checkpoint meta/state lines holding the latest projection.
  `session_index.jsonl` and `history.jsonl` sit at the home root.
- The state line supports exact resume; the event log is used for replay,
  audit and a best-effort projection when state is missing.
- Legacy per-session `session.json`, `events.jsonl` and `state.json`
  directories are migrated when the store opens.
- The event projection rebuilds valid assistant tool calls and paired tool
  results, and restores compaction summaries. Exact compacted tails still rely
  on the persisted state line.
- Sessions support resume, fork, rename, delete and history queries.
  `session.search` searches visible user/assistant text across live sessions
  and persisted rollouts with snippet ranges, cursor pagination and optional
  session, workspace and archived filters; internal/tool/system rows stay out
  of results and corrupt unrelated rollouts are skipped.
- Local-server attach replays the rollout event log by sequence, permits multiple
  subscribers and enforces a single write lease.
- Core also projects stable typed `SessionItem`s from snapshots, projected
  messages and live events. `session.item.list` orders them oldest-to-newest
  and returns the newest page with an exact item-ID `next_cursor`;
  `session.item.read` resolves one item. Payloads cover user/agent messages,
  reasoning, command/tool execution, file changes and diffs, errors and context
  compaction, including in-progress turns before a final snapshot exists.
- The Rust `SessionClient` (and the legacy C# bridge when used) consumes replay,
  drops stale sequences, records the last sequence and can reconnect from it.
  `session.history` carries reasoning, tool output and diff metadata so clients
  do not read Core files directly.
- Reconnect re-sends `session.resume` before `session.attach`, so a client can
  recover a session from disk after the Core process restarted; `turn.start`
  also loads a persisted session on demand.
- Presenter events expose ordering and correlation fields (`Seq`, `TurnId`,
  `CallId`) plus bounded tool output. A dropped Core connection completes the
  session with an `Error` event and fails the active turn instead of hanging.
- Approval `allow_session` rules are stored with the session and survive reload.

## Context and memory

- Automatic turn compaction and `/compact` both ask the active provider for a
  bounded summary when old rounds must be dropped, with a mechanical fallback
  on failure.
- Mechanical compaction prunes large tool results and old rounds while
  preserving complete tool-call/result pairs.
- `context.compacted` records `turn.auto` or `session.compact`, the omitted
  count, estimated tokens, summary status and summary content in the event log.
- `session.context` reports the active window, full-history counts, effective
  budget, remaining tokens and context sources. `session.new_context` persists
  a new `context_start` and emits `context.window_reset` without deleting any
  stored messages; each turn emits `context.sources` before provider work.
- Workspace memory lives under `.kl/memory`; user memory under `~/.kl/memory`.
- Memory injection is bounded, workspace-first and audited. `/memory` supports
  list, read, write and delete through protocol methods.

## Tool pipeline

Every tool call follows the same path:

```text
validate -> pre-hook -> policy -> approval
  -> sandbox -> execute -> post-hook
  -> bounded result -> audit -> event
```

Tool metadata includes read-only/destructive flags, concurrency safety,
interrupt behavior, result limits, defer hints and source. `should_defer`,
`destructive` and concurrency hints are internal scheduling metadata; they are
not serialized into provider-visible tool descriptions. Read-only calls may run
in parallel; mutating calls remain ordered. Result bodies are bounded before
they enter session history.

Built-in tools include file operations, grep/glob, shell, git, worktree, jobs,
memory, todo, `ask_user` and allowlisted `web_fetch`. `ask_user` uses the normal
approval channel. `web_fetch` requires a non-empty policy allowlist, revalidates
every redirect and rejects private or special network destinations.

## Sandbox

`sandbox.mode = "policy"` is the default. `strict` requires a real OS backend
and fails closed if it is unavailable.

| Platform | Backend | Main controls |
|---|---|---|
| Windows | AppContainer | workspace grants, child-process Job Object, loopback network isolation |
| Linux | bubblewrap | read-only host, writable roots, user/PID/IPC/UTS and optional network namespaces |
| macOS | Seatbelt | deny-by-default profile, granted roots, network policy |

Shell PTY is implemented through portable-pty where an external PTY can wrap
the backend; Windows AppContainer fails closed. MCP stdio servers and shell
commands use the same sandbox manager.

## Extensions

- **Skills:** discovered from trusted home/workspace roots; summaries are
  injected, bodies load on demand.
- **Hooks:** trusted lifecycle commands for `session_start`,
  `user_prompt_submit`, `pre_tool`, `post_tool`, `stop` and `subagent_stop` run
  in order with a 5-second timeout. JSON stdin/output supports fail-closed deny
  reasons and bounded additional context that is injected into system prompts
  and traced as `ContextSourceKind::Hook`; `hook.list` backs CLI `kl hooks` and
  TUI `/hooks`.
- **MCP:** sandboxed stdio and Streamable HTTP clients with tool registration
  and `isError` mapping, capability/status inspection,
  tool/resource/template/prompt discovery, session/SSE handling, bounded
  resource reads and prompt retrieval, configuration hot reload in the active
  session workspace, resource subscribe/unsubscribe with stdio notification
  dispatch and Streamable HTTP GET SSE listeners, list-change catalog refresh
  with automatic tool re-registration on the next Core dispatch,
  `resource_updated` re-read of configured `context_resources`, and bounded
  injection traced as `ContextSourceKind::McpResource`; `mcp.*` backs CLI
  `kl mcp` and TUI `/mcp`.
- **Subagents:** persistent read-only child sessions linked by
  `parent_session_id`, with independent replay and turn state. `subagent.*`
  backs CLI `kl subagent` and TUI `/subagent` / `/subagents`; child turns
  cannot recurse, modify files, or request interactive approval/user input.
- **Side conversations:** persistent `kind = side` sessions linked by
  `parent_session_id`. `session.side.start/list/close` forks the parent's
  reference context, injects a hidden boundary and side policy, omits the
  parent Goal, filters `subagent`, and blocks rename/goal mutation. CLI
  `kl side` and TUI `/side` / `/btw` share the same lifecycle; Ctrl+C or
  `/side` returns to the parent, `Ctrl+/` toggles, and `/side close` confirms
  deletion when idle.
- **Agent Command Center:** Core exposes `session.pin/hide/stop` and hidden
  filtering through `session.list`, with pinned/hidden metadata persisted in
  the session store and stop cancelling an active Turn. TUI `/agents` groups
  parent/child sessions under Pinned/Archived and Workspace/Status/Kind/Model,
  with search, status filtering, grouping, resume, new task, new worktree,
  fork, rename, stop, archive, delete, hide and pin actions; CLI `kl agents`
  provides the same center and lifecycle commands while `kl agents presets`
  keeps preset listing.
- **Plugins:** manifest v1 sidecar and WASM tools, optional Ed25519 integrity
  checks and hot reload.
- **Review/deep:** reviewer and verifier use stage-scoped tool access and a
  workspace fingerprint guard.

## Client SDK reuse

`sdk/` is the only client SDK and owns the Rust protocol connection, transport
discovery, session state and event API used by both clients. It is split into
`client/` (discovery, connection, RPC and transport), `session/` (sessions, turns,
approvals, leases and replay), `protocol` (re-exported wire contract) and `ffi/`
(C ABI for non-Rust embedders). The TUI and Tauri Rust backend use it directly;
the legacy C# `Kl.SdkBridge` P/Invoke wrapper was removed with the Avalonia GUI.
The TUI adds Ratatui rendering and input; the Tauri GUI adds React/Vite views
and a thin Rust command layer. Neither owns an agent loop, policy engine,
sandbox or tool execution.

The Tauri boundary lives in `gui/src-tauri/src/core.rs` (Core connection,
handshake, request forwarding and event emission), `files.rs` (state, files,
Git, import and PR commands), `terminal.rs` (portable-pty terminal commands)
and `browser.rs` (embedded browser commands). The React frontend calls those
commands through `gui/src/core.ts`. Provider, model, credential and
policy changes are written through Core RPCs; the GUI never reads
`credentials/*.key` and only shows whether a key is configured.

## Release

Releases run only from a manual `workflow_dispatch` of the `release` workflow and
are tagged `v<version>-rcN`. Windows and macOS bundles include the Tauri GUI
under `gui/`; Linux bundles ship the TUI and core only.
The runtime identifier matrix is final:

| Platform | RIDs |
|---|---|
| Windows | win-x64, win-arm64 |
| Linux | linux-x64, linux-arm64 |
| macOS | osx-arm64 |

`scripts/package_format.py` accepts only these RIDs and verifies that the
packaged binaries really match them. Adding or removing a RID requires an ADR
([`../adr/0011-release-rid-matrix.md`](../adr/0011-release-rid-matrix.md)).

## Known gaps

- The Tauri GUI connects over stdio today; tray, background-daemon reuse,
  login startup and saved remote Core connections still need to be ported from
  the legacy `gui/` reference.
- GUI packaging smoke on real Windows/macOS release runners: the bundle includes
  the Tauri GUI with `kl-core` under `gui/`, but the packaged app has not been
  launched in CI.
- Packaged `kl serve` smoke coverage is still pending; Windows bundles include
  `kl-sandbox-runner.exe`.
- Real provider/MCP live smoke with credentials.
- Provider prompt caching.
- Per-session MCP client lifecycles (OAuth is intentionally out of scope).
  Session rewind exists (`turn.start.rewind_from_seq`) as a
  marked event interval; it hides the old branch from history and attach replay
  but does not undo tool side effects. Forked sessions copy messages without
  events, so their history has no rewind targets.
- Repository split.
