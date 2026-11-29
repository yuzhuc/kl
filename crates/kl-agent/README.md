# kl-agent

The provider-neutral agent loop. It sees one neutral chat request/stream and
one neutral tool-call type, so provider names and wire protocols never appear
here.

## Responsibilities

- Drive a turn: stream assistant/reasoning events, dispatch approved tool
  calls, and enforce iteration, tool-call, output, timeout and token limits.
- Gate every tool call through policy and the approval gate before execution.
- Compact history when old rounds must be dropped: bounded provider summary
  with a mechanical fallback.
- Retry transient provider failures with exponential backoff. A stream that
  already delivered a delta is not retried.
- Build workspace/home instructions and expose usage and turn status.

## Key API

`Agent`, `AgentConfig`, `TurnResult`, `TurnStatus`, `CompactionResult`,
`ApprovalRequest`, `EventSink`, `ApprovalGate`, `AgentError`;
`Agent::run_turn` and `Agent::compact_history`. `home_instructions` reads
bounded home guidance.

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
