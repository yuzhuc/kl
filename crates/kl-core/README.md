# kl-core

The trusted core process. It is the only component that executes tools, calls
providers, evaluates policy, starts sandboxes, writes sessions and audit
records. The native Rust TUI (`tui/`) and the Tauri GUI backend
(`gui/src-tauri/`) use the Rust `kl-sdk`; neither runs any of that logic
itself. The legacy `gui/` project remains a reference only.

## Process model

- `src/main.rs` is the CLI entry. Without a server flag it serves
  newline-delimited JSON-RPC 2.0 on stdio.
- Flags: `--config`, `--home`, `--serve`, `--socket`, `--listen`, `--token`,
  `--tls-cert`, `--tls-key` and `--version`.
- `--serve` exposes a local named pipe (Windows) or filesystem UDS.
- `--listen host:port` serves TCP; beyond loopback it requires `--token`, and
  TLS requires a certificate and key pair. See
  [`../../docs/remote-core.md`](../../docs/remote-core.md).
- Turn work runs on its own thread so cancellation and approval responses keep
  being served while a turn is active.
- A tool call may evaluate several policy resources as one approval. Core keeps
  `resource` as the legacy primary value, emits the full `resources` list,
  fails closed on any `Deny`, and keys session approval on the tool plus its
  exact sorted resource set.
- `request_permissions` is brokered by `PermissionBroker`: Core emits
  `permissions.requested`, waits for `permissions.request.respond`, intersects
  the client response with the request so it cannot widen access, applies the
  grant to the live policy, persists session-scoped grants in the rollout, and
  cancels pending requests with the Turn. Subagent and side-conversation turns
  do not receive interactive permission grants.
- Core owns a shared `ProcessManager` persisted at `~/.kl/processes.json`. It
  backs the model `job` tool and `process.list/spawn/read/write/resize/terminate/clean`
  RPCs. `process.read` accepts `tail` for recent-output capture; the manager
  listener emits transient `process.event` notifications (`ProcessEventParams`)
  through the existing emitter without persisting process output into session
  rollouts. Spawn uses the active sandbox launcher when it supports PTYs and
  falls back to a sandboxed pipe (`pty=false`); RPC spawn fails closed unless
  policy returns `Allow`; clean requires an explicit `session_id`; previously
  running entries reload as `lost` after a Core restart.
- `session.search` searches visible conversation text across live in-memory
  sessions and persisted rollouts with cursor pagination and optional
  `session_id`, `workspace` and `archived` filters. Matching is
  case-insensitive literal text with UTF-8 byte ranges in bounded snippets;
  internal, tool and system messages are excluded, and unrelated corrupt
  rollouts do not fail the whole search. A persisted content index at
  `~/.kl/session_search_index.json` caches unchanged persisted sessions and is
  rebuilt automatically when rollouts, archive state or the index itself
  change; index write failures never block search or session recovery.
- `session.item.list` and `session.item.read` expose typed history items built
  from the rollout projection and live events, including stable item IDs,
  status, timestamps, revisions, typed payloads, hook prompts, image views, MCP
  tool calls,
  proposed plans, Plan updates and exact item-ID cursors.
  Active turns can be queried before a final snapshot exists, and
  `session.history` remains as the legacy role/text view.
- Live `event` notifications keep the raw `CoreEvent` and include additive
  `params.items` (`item.started` / `item.updated` / `item.completed`) for
  transcript, hook-prompt, tool, image-view, MCP-tool, diff, Plan,
  proposed-plan, compaction and subagent lifecycles. The projector is
  cached per session, hydrates from rollout after a Core restart, resets on
  rewind, and `session.attach` replays the same typed lifecycle alongside each
  source event; older clients ignore the field and continue using raw events.
  Successful `update_plan` calls persist `plan.updated`; Plan mode rejects the
  control tool, streams `<proposed_plan>` blocks as `plan.delta` events and
  projects them into stable proposed-plan Items, while its generic tool trace
  is omitted from typed history.
- `session.context` reports the active model window, full-history counts,
  effective token budget, used/remaining tokens and traced context sources.
  `session.new_context` advances the persisted `context_start` without deleting
  messages or rollout history; turns emit `context.sources`, and resets emit
  `context.window_reset`.

## Modules

| Module | Responsibility |
|---|---|
| `server` | stdio, local socket, TCP/TLS transports, leases, replay and queues |
| `config` | `config.toml`, provider files/catalog, agent presets, credentials |
| `agents` | built-in and `~/.kl/agents` agent profiles |
| `goal` | persisted Session Goal state, `goal` tool, budgets, cancellation and idle continuation |
| `history` | stored session history, typed Item projection and rewind validation |
| `hooks` | ordered lifecycle hooks with JSON input/output, deny and context injection |
| `mcp` | Sandboxed stdio and Streamable HTTP MCP clients, tools/resources/templates/prompts, subscriptions and event streams, status, hot reload and context injection |
| `skills` | skill discovery, extra roots, persistent enable/disable and on-demand bodies |
| `subagent` | synchronous read-only subagent tool wiring |
| `subagent_sessions` | persistent child sessions, parent links, message/wait/interrupt/close/resume RPCs |
| `message_board` | session-tree-scoped persisted agent channels, threads, search, subscriptions and notification delivery |
| `side_sessions` | persistent side conversations, reference-only fork boundary and lifecycle RPCs |

Provider routes expose an additive capability matrix through `provider.list`,
the CLI provider list and the TUI model overlay. Capabilities are derived from
the native protocol adapter, narrowed by built-in catalog metadata and may be
replaced explicitly by a model file `capabilities` table. `provider.models`
queries a provider's protocol endpoint for model IDs, and
`provider.model.upsert` writes one discovered model into the existing provider
file while preserving sibling models and unknown/capability fields. Core
validates the updated provider file and registers the refreshed route in the
live router, so the same process can list and use the added model without a
restart. Image attachments are
rejected before a turn, queued item or steer is accepted unless the selected
route advertises `vision`; Agent execution also refuses vision/tool use when the
resolved route lacks those capabilities. Core supplies the session attachment
store to the Agent so `view_image` results persist and hydrate into the next
model request without exposing host paths. A `turn.start.output_schema` must be
a JSON object, and Deep mode rejects it. When the route advertises
`structured_output`, Core returns `native` and forwards the schema to the Agent
and provider; otherwise Core returns `prompt` and appends the schema plus a
JSON-only instruction to the system prompt. When a route advertises
`prompt_cache`, Core resolves the session's `PromptCacheKeyPolicy`: by default
it derives the key from the root/session ID, `omit` suppresses it, and
`custom` sends an explicit key. Fork, side and subagent sessions inherit that
policy; OpenAI adapters serialize the resolved key and Anthropic rejects it. A per-turn
`prompt_cache_ttl` is accepted only for OpenAI Responses routes that advertise
`prompt_cache` and is forwarded through the turn and its Deep stages; other
routes fail closed. When a route advertises
`reasoning_summary` or `output_verbosity`, Core forwards the configured values
as native provider controls and omits the corresponding prompt fallback;
unsupported routes keep the prompt blocks. Hosted `web_search` is enabled only
when the agent config permits web search and network access and the selected
route advertises `search_tool`; it is forwarded through normal Turns, Deep
stages and synchronous subagents. Responses `web_search_call` lifecycles are
projected through `CoreEvent::WebSearch` into typed `SessionItem`s with stable
call-derived IDs, exposing in-progress/completed/failed state to history and
clients; still-open searches settle when the Turn completes or fails. Audio,
Realtime and code mode remain unadvertised rather than being reported as
available.

Persistent reasoning mode is enabled only when a model advertises `persistent`
in `reasoning_efforts`. Matching turns add `<persistent_mode>` instructions,
survive internal Goal continuations, and leave provider wire normalization to
the adapter (`disabled` for OpenAI Chat/Responses).

`hooks.toml` supports `session_start`, `user_prompt_submit`, `pre_tool`,
`post_tool`, `stop` and `subagent_stop` (with Codex-style PascalCase aliases).
Hooks run in declaration order with a 5-second timeout, receive JSON on stdin
plus legacy `KL_*` environment variables, and may return JSON with a blocking
`decision`/`reason` or bounded `additionalContext`. Denials fail closed; added
context is exported as `ContextSourceKind::Hook` and injected into later model
requests. Each accepted fragment is also persisted as `CoreEvent::HookPrompt`
with a generated per-run ID; tool hooks flow back through `ToolOutcome`, while
session-start, user-prompt and stop hooks are recorded by Core for session and
subagent/side lifecycles. `hook.list` exposes configured hooks for CLI and TUI
browsing.

MCP servers are started lazily per Session workspace through `SandboxManager`
with `mcp.toml`; Streamable HTTP uses `transport = "http"` (aliases
`streamable_http`/`streamable-http`) or a `url` with `headers`. Each Session
owns an `McpRuntime` containing its own clients, catalogs and MCP tool registry;
turn tools, context injection, `mcp.inspect/list`, resource/template/prompt
reads and subscriptions all route through the active Session runtime.
`session.cd`, archive and delete release that runtime, while fork and resume
reconnect on demand. Only queries with no selected Session lazily load a
Core-workspace fallback runtime. HTTP Sessions carry `Mcp-Session-Id` and the
negotiated `MCP-Protocol-Version`, accept JSON or SSE responses, reject
redirects and bound response bodies. Core records capabilities and per-server
connection/error state and exposes discovered resources, resource templates and
prompts through `mcp.inspect`; `mcp.resource.read` and `mcp.prompt.get` proxy
bounded reads, while `mcp.reload` re-reads the file without restarting Core and
rebuilds only the active Session runtime when one is selected. A server may
list `context_resources = ["uri", ...]`; readable text is capped at 16KB per
resource and 64KB total and injected into model context with
`ContextSourceKind::McpResource`. Resource blob reads are capped at 64KB.
Configured context resources are subscribed when the server advertises
`resources.subscribe`; `mcp.resource.subscribe` / `mcp.resource.unsubscribe`
manage explicit URIs and `mcp.inspect` reports active subscriptions. Stdio
notifications are dispatched continuously, Streamable HTTP listens on a GET
SSE stream after the first subscription, and `mcp.event` transient
notifications carry `resource_updated`, `resources_list_changed`,
`tools_list_changed` or `prompts_list_changed` without writing session rollout.
List-change notifications queue a per-server refresh; the next Core dispatch
re-lists the supported catalogs for every active runtime, updates
`mcp.inspect`, replaces only that server's tools, and preserves lifecycle hook
wrapping when a Session tool registry is assembled. `resource_updated`
notifications matching a configured `context_resources` binding queue a context
re-read; the next dispatch rebuilds the bounded 16KB-per-resource /
64KB-total prompt context and retains the previous value when a refresh read
fails.
Persistent subagents are stored Sessions with `kind = subagent` and a
`parent_session_id`. `subagent.spawn/list/get/message/wait/interrupt/close/resume`
back CLI `kl subagent` and TUI `/subagent` / `/subagents`. Child sessions reuse
the turn, event, queue and rollout pipeline but are capped to read-only tools,
cannot call `subagent`, and deny interactive approval and user-input requests.
`subagent.wait` yields at most 250ms per RPC call so the daemon stays
responsive; CLI clients poll until their requested overall timeout.
Explicit permission grants are local-environment only in this migration:
environment ids are carried through the event but KL does not yet run multiple
execution environments or Guardian auto-review.

Subagent lifecycle activity uses `subagent.activity` (`started`, `interacted`, `interrupted`, `completed`) with a stable event ID, child session ID, optional turn/model/effort, and timestamp. Events are written to the parent rollout, projected as typed `SessionItem` history, exposed by `kl exec --json` as `item.completed`, and shown live in CLI/TUI; an open `/subagents` overlay refreshes on activity.

Agent message boards are Core-owned coordination state scoped to a main session tree and persisted at `message_board.json`; ephemeral trees stay in memory. Eleven deferred model tools cover channel creation/upsert, channel/thread listing, bounded Unicode post search and reads, subscriptions, discussion posts, and silent appends. Agent names, IDs, `root`, and tree-relative paths resolve only inside the caller tree; side conversations are rejected. Posts notify channel/thread subscribers plus explicitly named recipients (never the author), using a steer mailbox for active turns or a persisted queue entry for idle sessions. `append` never subscribes or notifies. Request IDs deduplicate retries and reject conflicting reuse.

Side conversations are stored Sessions with `kind = side` and a
`parent_session_id`. `session.side.start/list/close` fork the main session's
messages and approval rules without copying its Goal, append a hidden
reference-only boundary, and run turns with the side policy plus a filtered
tool registry that cannot use `subagent`. Side turns default to the `build`
profile, allow explicit user-requested mutations, reject `session.rename` and
Goal mutation, and survive Core restarts. The parent remains selected while
listing sides; starting a side selects it, and closing an idle side returns
Core's selected session to its parent. CLI `kl side` and TUI `/side` / `/btw`
reuse the same API.

Agent Command Center controls are also Core-backed: `session.pin` and
`session.hide` persist through `kl-store`, `session.list` hides hidden sessions
unless `include_hidden` is set, and `session.stop` cancels the selected session's
active Turn. TUI `/agents`, CLI `kl agents ...` and the SDK helpers share these
RPCs; `/presets` and `kl agents presets` remain the separate preset listing.

Ephemeral sessions reuse the normal turn and replay pipeline in memory.
`session.create` and `session.fork` accept `ephemeral`, no rollout or
attachment files are written, and deleting the active ephemeral session clears
the Core selection.

Project trust is persisted by `workspace.trust` (CLI `--trust`) in
`config.toml` under `[projects."<path>"] trust_level = "trusted"`, keyed by the
canonical git project root. Policy construction appends user
`$KL_HOME/rules/*.rules` first, then the trusted project's
`<git root>/.kl/rules/*.rules` through each nested ancestor down to the active
workspace. Untrusted projects contribute no project rules; an explicit
`untrusted` entry stops loading and makes `workspace.trust` fail with
`POLICY_DENIED` instead of overwriting that decision. `workspace.trust.get`
returns the canonical workspace, Git project root and effective
`ProjectTrustState` (`trusted`, `unset`, or `untrusted`) for clients that need
to decide whether to prompt. Project instruction discovery uses the same
`[agent] project_root_markers` (default `[".git"]`) and
`project_doc_fallback_filenames`; project payloads are bounded by
`project_doc_max_bytes` (default 32KB, `0` disables project instructions).
Home instructions prefer `AGENTS.override.md` over `AGENTS.md`.

## Public surface

`FEATURES`, `Emitter`, `ServerContext`, `Config`, `ProviderCatalog`,
`AgentProfile`, `kl_home`, `run_server`, `run_tcp_server`, `run_with_io` and
`run_with_io_args`. `mcp` is a public module.

## Tests

- `cargo test -p kl-core` runs the unit suites under each module.
- `tests/server_transport.rs`, `tests/tcp_transport.rs` and
  `tests/tls_transport.rs` cover the transports and TLS pinning;
  `tests/session_resume.rs` covers replay and resume.
- `src/bin/fake_mcp_server.rs` is a stdio test helper, not a product binary;
  `src/mcp/tests.rs` also covers Streamable HTTP session/SSE behavior with an
  in-process HTTP fixture.

## Related

- [`../kl-agent/README.md`](../kl-agent/README.md),
  [`../kl-store/README.md`](../kl-store/README.md),
  [`../kl-sandbox/README.md`](../kl-sandbox/README.md)
- [`../../docs/architecture/overview.md`](../../docs/architecture/overview.md),
  [`../../docs/remote-core.md`](../../docs/remote-core.md),
  [`../../docs/security/policy.md`](../../docs/security/policy.md)
