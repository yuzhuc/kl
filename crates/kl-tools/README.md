# kl-tools

Built-in tools and the unified tool contract. Tools evaluate policy again
before touching the filesystem, so a direct call cannot bypass the agent's
approval gate.

## Tools

File reads/writes/edits, Codex-style multi-file `apply_patch` (add, update, delete, move, `@@` chunks and end-of-file anchors), grep and glob search, shell and git, worktree,
Core-backed jobs/processes, memory, todo, Codex-compatible `update_plan`,
`ask_user`, allowlisted `web_fetch` and `view_image` (bounded PNG/JPEG/GIF/WebP input returned as structured image
attachments). Dynamic MCP/plugin tools can mark themselves deferred; the
registry exposes matching definitions through `tool_search` only after a query
activates them. PTY-backed shells and jobs use `portable-pty` where the sandbox
backend supports it.
`request_permissions` normalizes literal, special and glob-deny paths, waits
for a client grant through `PermissionGate`, clamps the response to the
requested subset, and fails closed when no interactive gate is available.

## Key API

`Tool` (the registry contract), `ToolRegistry`, `ToolContext`, `PolicyRequest`,
`ToolOutcome` (including structured `plan_update` and `hook_prompts`), `PlanTool`, `ToolImage`,
`ToolError`, `InterruptBehavior`, `ToolSource`, `MemoryStore`,
`MemoryScope`, `ProcessManager`, `ManagedJobTool`, `ProcessError`, `ApplyPatchTool`,
`ViewImageTool`, `unified_diff`, `ToolSearchTool`, `tool_search_definition` and
`DeferredToolSearch`; `PermissionGate`, `PermissionRequest`,
`PermissionResponse`, `RequestPermissionsTool`, `normalize_request_profile`,
`intersect_request_profiles`, `permission_overlay` and `sandbox_policy`.

## Responsibilities

- Register tools and expose their provider-facing definitions.
- Provide `update_plan` with strict step/status validation, a bounded checklist
  payload, and a structured control outcome for the Agent's Plan event.
- Validate tool arguments and derive policy requests for each call; tools with
  several targets report every resource through `Tool::policy_requests_for`.
- Preflight every `apply_patch` source and move destination before writing,
  reject duplicate operations, preserve line endings, and include every path in
  one approval request; any `Deny` still blocks before writes.
- Bound result bodies and return structured output, summaries, diffs and
  validated image payloads (`requires_vision` keeps image tools off text-only routes).
- Keep scheduling metadata (read-only, destructive, concurrency, defer hints)
  internal; it is never sent to providers.
- Hide deferred tools until `tool_search` activates their names for the session,
  rejecting unactivated direct execution.
- Reject unsafe paths, URLs and commands together with `kl-policy`.
- Keep expanded grants inside the requested profile; apply approvals to the
  live policy and translate roots, glob denies and network grants into
  `SandboxPolicy` without letting glob metacharacters in real directory names
  become wildcards.
- Back the model `job` tool with the shared `ProcessManager`: sandboxed PTY
  first, sandboxed pipe fallback when a backend cannot expose a PTY launcher,
  session-scoped ownership, bounded output and a persisted registry that marks
  stale running entries as `lost` after Core restart. An optional listener
  receives output cursor chunks and status snapshots as `ProcessEventParams`
  without coupling the manager to a transport; output tails use the same cursor
  space as incremental reads.

## Boundaries

- No approval UI or policy mode state; the agent owns that loop.
- No OS process sandbox; shell and jobs execute through `kl-sandbox`.

## Tests

`cargo test -p kl-tools` covers the tool suites, policy re-checks, output
bounds, PTY handling and diff formatting.

## Related

- [`../kl-policy/README.md`](../kl-policy/README.md),
  [`../kl-sandbox/README.md`](../kl-sandbox/README.md),
  [`../kl-agent/README.md`](../kl-agent/README.md)
- [`../../docs/security/policy.md`](../../docs/security/policy.md)
