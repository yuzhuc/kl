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
- Load Codex-compatible `prefix_rule` / `host_executable` files, enforce the
  strictest matching decision, validate `match` / `not_match` examples, and
  support opt-in host executable path resolution.
- Propose safe shell prefixes, update an in-memory policy immediately, and
  atomically append/deduplicate user `allow_prefix` rules for later runs.
- Distinguish read-only git inspection from writes.
- Enforce per-stage `ToolAccess` (`Full`, `ReadOnly`, `VerifyOnly`).
- Match network hosts for `web_fetch` through `host_allowed`.
- Apply shared permission overlays: explicit read/write roots, deny roots,
  escaped glob-deny patterns and network grants. Denies win over grants;
  sensitive paths still ask unless explicitly granted or configured safe, and
  network grants cannot bypass an allowlist.

## Key API

`Action`, `Effect`, `ToolAccess`, `Evaluation`, `PolicyConfig`,
`PolicyEngine::evaluate` plus `evaluate_path`, `evaluate_shell`,
`evaluate_git`, `evaluate_plugin`, `evaluate_read_only`,
`evaluate_verification` and `resolve`; `ExecPolicy`, `ExecPolicyDecision`,
`ExecPolicyCheckResult` and the serialized `prefixRuleMatch` result types;
`PermissionOverlay`, `PermissionGlob`, `permission_overlay` and
`apply_permission_overlay`.

## Boundaries

- No execution, approval transport or sandbox; it only returns decisions.
- No user configuration parsing; `kl-core` loads `PolicyConfig`. Execpolicy
  rule files are parsed by `kl-policy`.

## Tests

`cargo test -p kl-policy` covers path containment, sensitive files, command
patterns, git classification, host matching, prefix precedence, example
validation, host executable declarations and Unicode canonical matching.

## Related

- [`../kl-tools/README.md`](../kl-tools/README.md),
  [`../kl-sandbox/README.md`](../kl-sandbox/README.md)
- [`../../docs/security/policy.md`](../../docs/security/policy.md)
