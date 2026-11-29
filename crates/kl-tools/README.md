# kl-tools

Built-in tools and the unified tool contract. Tools evaluate policy again
before touching the filesystem, so a direct call cannot bypass the agent's
approval gate.

## Tools

File reads/writes/edits, grep and glob search, shell and git, worktree, jobs,
memory, todo, `ask_user` and allowlisted `web_fetch`. PTY-backed shells use
`portable-pty` where the sandbox backend supports it.

## Key API

`Tool` (the registry contract), `ToolRegistry`, `ToolContext`, `PolicyRequest`,
`ToolOutcome`, `ToolError`, `InterruptBehavior`, `ToolSource`, `MemoryStore`,
`MemoryScope` and `unified_diff`.

## Responsibilities

- Register tools and expose their provider-facing definitions.
- Validate tool arguments and derive the policy request for each call.
- Bound result bodies and return structured output, summaries and diffs.
- Keep scheduling metadata (read-only, destructive, concurrency, defer hints)
  internal; it is never sent to providers.
- Reject unsafe paths, URLs and commands together with `kl-policy`.

## Boundaries

- No approval UI or policy mode state; the agent owns that loop.
- No process sandbox; shell and jobs execute through `kl-sandbox`.

## Tests

`cargo test -p kl-tools` covers the tool suites, policy re-checks, output
bounds, PTY handling and diff formatting.

## Related

- [`../kl-policy/README.md`](../kl-policy/README.md),
  [`../kl-sandbox/README.md`](../kl-sandbox/README.md),
  [`../kl-agent/README.md`](../kl-agent/README.md)
- [`../../docs/security/policy.md`](../../docs/security/policy.md)
