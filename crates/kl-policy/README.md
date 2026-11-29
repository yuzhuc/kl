# kl-policy

The policy engine: workspace containment, sensitive-path handling, dangerous
command denial and approval requirements. `allow` is the only effect that
executes without asking; `ask` must be resolved by the client, and `deny` is
never overridable at runtime.

## Responsibilities

- Classify actions as `read`, `edit`, `shell`, `git_read`, `git_write` or
  `plugin` and return `allow`, `ask` or `deny`.
- Resolve paths against the canonical workspace and keep them inside policy
  roots unless explicitly granted.
- Deny or gate sensitive paths (`.env`, keys, credentials, `.ssh`, `.aws`,
  `.gnupg`, `.git`) and validate memory entry names.
- Check shell command patterns for dangerous operations and fail closed.
- Distinguish read-only git inspection from writes.
- Enforce per-stage `ToolAccess` (`Full`, `ReadOnly`, `VerifyOnly`).
- Match network hosts for `web_fetch` through `host_allowed`.

## Key API

`Action`, `Effect`, `ToolAccess`, `Evaluation`, `PolicyConfig`,
`PolicyEngine::evaluate` plus `evaluate_path`, `evaluate_shell`,
`evaluate_git`, `evaluate_plugin`, `evaluate_read_only`,
`evaluate_verification` and `resolve`.

## Boundaries

- No execution, approval transport or sandbox; it only returns decisions.
- No configuration file parsing; `kl-core` loads `PolicyConfig`.

## Tests

`cargo test -p kl-policy` covers path containment, sensitive files, command
patterns, git classification and host matching.

## Related

- [`../kl-tools/README.md`](../kl-tools/README.md),
  [`../kl-sandbox/README.md`](../kl-sandbox/README.md)
- [`../../docs/security/policy.md`](../../docs/security/policy.md)
