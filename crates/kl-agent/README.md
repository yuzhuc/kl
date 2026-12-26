# kl-agent

The provider-neutral agent loop. It sees one neutral chat request/stream and
one neutral tool-call type, so provider names and wire protocols never appear
here.

## Responsibilities

- Drive a turn: stream assistant/reasoning events, dispatch approved tool
  calls, activate deferred tools through `tool_search`, and enforce iteration,
  tool-call, output, timeout and token limits.
- Gate every tool call through policy and the approval gate before execution,
  and hide/refuse `requires_vision` tools when the route lacks `vision`.
  Multi-resource tools evaluate every request, fail the whole call on any
  `deny`, and send one gate request containing every resource that needs approval.
- Expose `PermissionGate` to `request_permissions` only for full-access turns;
  read-only and verify stages fail closed without interactive permission
  requests.
- Persist image-bearing tool results through `AttachmentSink` and turn them into
  neutral tool messages with image parts for the next provider request.
- Forward bounded tool-hook prompt fragments from `ToolOutcome` as typed
  `CoreEvent::HookPrompt` records after the matching `ToolCompleted` event.
- Forward local hosted-search opt-in only when the route advertises `search_tool`;
  otherwise the local `web_fetch` path remains authoritative. Map provider
  `ChatEvent::WebSearch` lifecycle events to `CoreEvent::WebSearch` so Core can
  persist and project search progress without suppressing answer text.
- Emit `CoreEvent::PlanUpdated` for successful `update_plan` control outcomes,
  inject compact planning guidance when the tool is registered, and fail the
  call without a Plan event when the turn is in Plan mode. In Plan mode, parse
  standalone `<proposed_plan>` lines incrementally, stream their contents as
  `CoreEvent::PlanDelta`, keep visible text separate, and retain the raw tagged
  assistant message in model history while returning visible text to callers.
- Compact history when old rounds must be dropped: bounded provider summary
  with a mechanical fallback.
- Retry transient provider failures with exponential backoff. A stream that
  already delivered a delta is not retried.
- Build bounded workspace/home instructions from `AGENTS.override.md`,
  `AGENTS.md` and ordered fallback filenames. Project root markers, fallback
  filenames and the total byte budget are configurable; invalid path-like
  fallback entries are ignored. Expose usage and turn status.

## Key API

`Agent`, `AgentConfig`, `TurnResult`, `TurnStatus`, `CompactionResult`,
`ApprovalRequest`, `EventSink`, `AttachmentSink`, `AttachmentLoader`,
`ApprovalGate`, `AgentError`;
`Agent::run_turn`, `Agent::compact_history` and
`Agent::with_discovered_tools`, `Agent::with_permission_gate`,
`PermissionGate`, `PermissionRequest`, `PermissionResponse`,
`project_instruction_sources_with`, `DEFAULT_PROJECT_DOC_MAX_BYTES` and
`DEFAULT_PROJECT_ROOT_MARKERS`.
`home_instructions` reads bounded home guidance, preferring
`AGENTS.override.md` over `AGENTS.md`.

## Boundaries

- No provider-specific request shaping (that is `kl-provider`).
- No policy decision of its own; it calls `kl-policy` and `kl-tools`.
- No sandbox implementation; tools execute through `kl-sandbox`.
- No session or audit persistence; events and records are handed to sinks.

## Tests

`cargo test -p kl-agent` runs the loop, policy/approval, compaction and
violation suites in `src/tests.rs` and `src/violation_tests.rs`.

## Related

- [`../kl-provider/README.md`](../kl-provider/README.md),
  [`../kl-tools/README.md`](../kl-tools/README.md),
  [`../kl-policy/README.md`](../kl-policy/README.md)
- [`../../docs/architecture/overview.md`](../../docs/architecture/overview.md)
