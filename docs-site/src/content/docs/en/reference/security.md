---
title: Security Model
description: KL policy, approvals, sandboxing, credentials and audit boundaries.
sidebar:
  order: 3
---

KL treats the Rust Core as the trusted boundary. Clients can request actions,
but only Core evaluates policy, obtains approvals, invokes the sandbox and writes
audit records.

## Permission modes

| Mode | Behavior |
|---|---|
| `ask` | Sensitive actions request approval |
| `plan` | Writes and shell actions are denied |
| `acceptEdits` | Edits are auto-approved; shell and plugins still ask |
| `dontAsk` | Non-denied actions proceed without an interactive prompt |
| `auto` | Apply the configured auto-approval policy |
| `read-only` | Only read actions are allowed |

Approval decisions are `allow`, `deny` and `allow_session`. `allow_session`
remembers the rule for the current session.

## Path and command safety

- Paths resolve against the canonical workspace and must remain inside allowed
  roots unless explicitly granted.
- Sensitive paths such as `.env`, credentials, `.ssh`, `.aws`, `.gnupg` and
  `.git` are denied or require approval.
- Shell commands pass command-pattern checks before approval.
- Git writes require approval; read-only inspection is recognized separately.
- `web_fetch` requires an allowlist and rejects loopback, private, link-local,
  multicast and userinfo URLs, including redirect targets.

## Sandbox backends

`strict` is the default sandbox mode. It requires a real OS backend and fails
closed when that backend is unavailable.

| Platform | Backend | Main controls |
|---|---|---|
| Windows | AppContainer | Workspace grants, child-process Job Object, loopback isolation |
| Linux | bubblewrap | Read-only host, writable roots, namespaces and network isolation |
| macOS | Seatbelt | Deny-by-default profile, granted roots and network policy |

Shell commands and MCP server processes run through the active sandbox. PTY
requests fail closed on backends that cannot wrap them, including Windows
AppContainer.

## Credentials and audit

Provider keys live only in `~/.kl/credentials/<provider>.key`, written and read
by Core. Clients send new keys through `provider.set_api_key` and can only see
whether a key is configured.

Every tool request produces an audit record and persisted session events.
Policy denials emit `sandbox.violation`; approvals emit
`tool.approval.requested` and `tool.approval.resolved`.

## Known limits

- The GUI's integrated terminal is outside Core policy, sandbox and audit.
- MCP servers use the Core startup workspace, not a per-session workspace.
- Real provider and MCP live smoke testing requires credentials or a local
  server.
- DNS rebinding protection is based on pre-request resolution.

## Further reading

- Repository documentation in `docs/security/policy.md`
- Plugin contract in `docs/plugin-api/README.md`
