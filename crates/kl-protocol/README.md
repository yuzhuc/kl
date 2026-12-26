# kl-protocol

The wire contract: JSON-RPC 2.0 envelopes, version negotiation, stable error
codes, shared request/response payloads and core events. Core and the Rust
`kl-sdk` consume the same definitions and fixtures; the legacy C# bridge keeps
its own compatibility wrappers only as reference material.

## Responsibilities

- Define the protocol version (`PROTOCOL_VERSION`), the oldest supported
  version and the canonical core name/version.
- Host method and error-code constants (`methods`, `error_codes`).
- Validate envelopes and build success/failure/notification messages.
- Negotiate versions through `kl.handshake` and describe `kl.ping`,
  `kl.doctor`, `server.info` and session/provider DTOs.
- Carry `CoreEvent` notifications with per-session `seq`.

## Key API

`RequestId`, `RpcError`, `IncomingMessage`, `validate_envelope`, `success`,
`failure`, `notification`, `negotiate`, `HandshakeParams`/`HandshakeResult`,
`DoctorResult`, `ProviderListResult` and `CoreEvent`.
Session Goal methods/results (`session.goal.get/set/clear`), `GoalUpdated`
events, `SessionGoal`/`GoalStatus`, and `ReasoningEffort::Persistent` are part
of the shared v1 contract.

Context inspection uses `session.context` (`SessionContextResult`) with budget,
used/remaining token counts, active-window and full-history counts, and
`ContextSource` records. `session.new_context` returns
`SessionNewContextResult` while preserving history. Turn and reset events use
`context.sources` and `context.window_reset`, and `SessionStatusResult` includes
`context_remaining_tokens` and `effective_context_budget_tokens`.

Hook inspection uses `hook.list` with an optional `event` filter and returns
`HookListResult` / `HookInfo` entries (`event`, `index`, `command`). Hook
additional context is reported through `ContextSourceKind::Hook` and typed
`CoreEvent::HookPrompt` (`hook.prompt`, optional `turn_id`, and
`HookPromptFragment { text, hook_run_id }`) records. `TurnItemDetails::HookPrompt`
projects them as stable `item_{seq}_hook_prompt` started/completed Items.

MCP inspection uses `mcp.inspect` / `mcp.reload` (`McpInspectResult`) to report
server connection state, capabilities, counts, tools, resources, resource
templates, prompts and active resource subscriptions. `mcp.resource.subscribe`
and `mcp.resource.unsubscribe` (`McpResourceSubscribeParams` /
`McpResourceSubscribeResult`, `McpResourceUnsubscribeParams` /
`McpResourceUnsubscribeResult`) manage per-URI subscriptions. The transient
`mcp.event` notification (`McpEventNotification` / `McpEventParams`) carries
`server`, `kind` (`resource_updated`, `resources_list_changed`,
`tools_list_changed`, `prompts_list_changed`) and an optional `uri`; it is not a
rollout event. `mcp.resource.read` (`McpResourceReadParams` /
`McpResourceReadResult`) and `mcp.prompt.get` (`McpPromptGetParams` /
`McpPromptGetResult`) return bounded resource contents and prompt messages;
configured resource context is traced through
`ContextSourceKind::McpResource`.

Persistent subagent sessions use `SessionKind` and `parent_session_id` on
`SessionInfo`, plus `subagent.spawn/list/get/message/wait/interrupt/close/resume`.
`SubagentInfo` reports status, active turn, message count and last message;
`SubagentMessageResult` distinguishes steering from a new turn, and
`SubagentWaitResult` reports `done` / `timed_out` for bounded polling.

Core session events keep the raw `CoreEvent` in `EventParams.event` and add an optional `items` array of Codex-style `item.started` / `item.updated` / `item.completed` records (`exec::ItemEvent`, carrying a stable `TurnItem` id and typed `TurnItemDetails`). The field is omitted when empty, so legacy clients keep reading the raw event; newer clients use the typed lifecycle without re-assembling streaming text, tools, diffs, compaction or subagent activity.

Parent sessions observe child lifecycle through the additive subagent.activity event and SubagentActivity payload (started, interacted, interrupted, completed), carrying a stable vent_id, child session ID and optional turn/model/effort metadata. TurnItemDetails::SubagentActivity projects the event into kl exec --json item.completed records and typed SessionItem history.

Side conversations use `SessionKind::Side` plus
`session.side.start/list/close` (`SessionSideStartParams/Result`,
`SessionSideListParams/Result`, `SessionSideCloseParams/Result`). List entries
reuse `SessionInfo`, carrying `kind` and `parent_session_id`; start reports
whether an existing side was reused, and close returns the parent session id.

Session center controls use `session.pin` / `session.hide` / `session.stop`
(`SessionPinParams/Result`, `SessionHideParams/Result`,
`SessionStopParams/Result`). `SessionInfo` includes durable `pinned` and
`hidden` flags, `SessionListParams.include_hidden` controls hidden filtering,
and `session.stop` cancels an active Turn for the selected session.

Ephemeral sessions are requested through `SessionCreateParams.ephemeral` or
`SessionForkParams.ephemeral`. They keep the same turn, replay and attachment
semantics in Core memory but are not persisted and do not appear in saved
session listings.

Approval responses use `ApprovalDecision` (`allow`, `allow_session`,
`allow_prefix`, `deny`). `tool.approval.requested` keeps the legacy primary
`resource` and may include `resources: Vec<String>` for one call that reaches
several files; clients fall back to `[resource]` when the list is absent. It
may also include `proposed_execpolicy_amendment: Vec<String>` to describe the
exact shell prefix that `allow_prefix` will persist. The amendment is omitted
when no safe simple-command prefix can be proposed.

Additional permissions use `permissions.request.respond` with
`PermissionsRequestRespondParams` (`session_id`, `request_id`, `permissions`,
`scope: turn|session`, optional `strict_auto_review`). Core emits
`permissions.requested` and `permissions.resolved`; `RequestPermissionProfile`
accepts Codex legacy `file_system.read/write` arrays and canonical
`entries`/`glob_scan_max_depth`, plus optional `network.enabled`. `kl exec
--json` projects these as `permissions.required` and `permissions.resolved`.

Project execpolicy trust uses `workspace.trust` with optional
`WorkspaceTrustParams.workspace` and returns `WorkspaceTrustResult`
(`workspace`, canonical `project_root`, `trusted`). Core persists the trust
entry in `config.toml`; clients never write project policy trust directly.
`workspace.trust.get` is the read-only counterpart and returns
`WorkspaceTrustGetResult` with `workspace`, `project_root` and
`ProjectTrustState` (`trusted`, `unset`, or `untrusted`).

Conversation search uses `session.search` with `SessionSearchParams`
(query, optional session/workspace filters, archived flag, cursor/limit) and
`SessionSearchResult`/`SessionSearchMatch` (snippet plus UTF-8 byte match
range, role, message index and session metadata).

Process methods/results (`process.list/spawn/read/write/resize/terminate/clean`),
`ProcessInfo`, `ProcessStatus` and the corresponding params/result DTOs are part
of v1. `process.clean` requires `session_id` so cleanup cannot accidentally
target other sessions. `process.read` accepts an optional `tail` flag for
recent-output capture. `ProcessEventNotification` uses the transient
`process.event` method with `ProcessEventParams` (session/process snapshot,
cursor range, output chunk and truncation flag); it is deliberately separate
from persisted `event` notifications.

Typed session history uses `session.item.list` (`SessionItemListParams` /
`SessionItemListResult`) and `session.item.read` (`SessionItemReadParams` /
`SessionItemReadResult`). Each `SessionItem` carries `item_id`, `session_id`,
optional `turn_id`/`seq`, lifecycle `status`, timestamps, `revision` and a
tagged payload covering user messages, agent messages, reasoning, command
execution, hook prompts, tool calls, image views, MCP tool calls, file changes
with optional diffs, errors, hosted web search, proposed plans, Plan updates
and context compaction. `next_cursor` is the exact first
item ID of the returned page, so
clients can request older items without splitting equal-sequence items.

Hosted search progress uses `CoreEvent::WebSearch` (`turn_id`, `call_id`,
`status`, optional `query`). `TurnItemProjector` emits Codex-style
`item.started` / `item.updated` / `item.completed` records through
`TurnItemDetails::WebSearch` (`WebSearchItem` / `WebSearchStatus`) and settles
still-open searches when a turn completes or fails. Typed history projects the
same payload into `SessionItem`s with stable call-derived IDs and
in-progress/completed/failed status.

Task checklist updates use `CoreEvent::PlanUpdated` (`turn_id`, optional
`explanation`, `plan: Vec<PlanItemArg>`) with `UpdatePlanArgs` / `StepStatus`
(`pending`, `in_progress`, `completed`). `TurnItemProjector` emits
`TurnItemDetails::PlanUpdate` and a stable `item_{seq}_plan_update` live/history
ID while suppressing the generic `update_plan` tool lifecycle item. Successful
`view_image` calls project `TurnItemDetails::ImageView`; `mcp__server__tool`
calls project `TurnItemDetails::McpToolCall` (`McpToolCallItem`,
`McpToolCallStatus`, `McpToolCallError`) with stable tool-call IDs, arguments,
structured result/error and failed fallback. Plan-mode
`CoreEvent::PlanDelta` (`plan.delta`) streams standalone `<proposed_plan>`
blocks through `TurnItemDetails::Plan` / `ProposedPlanItem` with stable
`item_plan_{turn_token}` IDs and completion on turn finish.

`turn.start` accepts an optional object-valued `output_schema` and returns
`structured_output_mode` from `TurnStartResult` (`native` or `prompt`). Native
mode forwards the schema to OpenAI Chat/Responses `json_schema` formats; prompt
mode injects the schema into Core's system instructions. `turn.start` also
accepts an additive `prompt_cache_ttl` (`30m` or `12h`) for OpenAI Responses
routes that advertise `prompt_cache`; older clients may omit or ignore these
fields. `session.create` accepts an optional `prompt_cache_key` policy:
`"session_derived"` (the default), `"omit"`, or `{"custom":"..."}`. The policy
is persisted with the session and inherited by fork, side and subagent
sessions.

`provider.list` model summaries carry an additive `capabilities` array for
end-to-end route features such as `tools`, `parallel_tools`, `vision`,
`prompt_cache`, `reasoning_effort` and `structured_output`. Missing or empty
arrays decode as no advertised capabilities, preserving compatibility with
older fixtures; Core uses the same capability source to fail closed on
unsupported image or tool use and to choose native versus prompt structured
output.

Provider management uses `provider.list`, `provider.upsert`,
`provider.model.upsert`, `provider.delete`, `provider.set_api_key` and
`provider.set_enabled`. `provider.models` returns model IDs discovered from a
provider endpoint; `provider.model.upsert` (`ProviderModelUpsertParams` /
`ProviderModelUpsertResult`) adds or updates exactly one model in the existing
provider file and reports whether it was created without replacing sibling
models.

## Contract checks

The JSON Schema lives in `schemas/protocol/v1`; shared fixtures are under
`schemas/protocol/v1/fixtures`. `python scripts/check_protocol.py` keeps Rust methods and events in sync with the
JSON Schema, and `tests/contract.rs` checks the fixtures.

## Tests

`cargo test -p kl-protocol` plus `tests/contract.rs`.

## Related

- [`../../docs/architecture/overview.md`](../../docs/architecture/overview.md) — transports and protocol
- [`../kl-core/README.md`](../kl-core/README.md) — the server side
