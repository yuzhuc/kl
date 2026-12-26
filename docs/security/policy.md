# Security and policy

KL runs locally and treats the Core as the trusted boundary. Clients can
request actions, but only the Core evaluates policy, obtains approvals, invokes
the sandbox and writes audit records.

## Permission modes

| Mode | Behavior |
|---|---|
| `ask` | Sensitive actions request approval |
| `plan` | Writes and shell actions are denied |
| `acceptEdits` | Edits are auto-approved; shell and plugins still ask |
| `dontAsk` | Non-denied actions proceed without an interactive prompt |
| `auto` | Uses the existing `auto_approve_*` policy settings without overwriting them |
| `read-only` | Only read actions are allowed |

Approval decisions are `allow`, `deny`, `allow_session` and `allow_prefix`.
`allow_session` remembers the exact rule for the current session.
`allow_prefix` only accepts the prefix proposed by Core for the current shell
request; Core appends a deduplicated allow rule to `~/.kl/rules/default.rules`
and updates the active policy. `$KL_HOME/rules/*.rules` are loaded for every
turn. Unknown or unsupported decisions fail safely.

Project execpolicy files live in `.kl/rules/*.rules`. They are loaded only when
the canonical git project root has an explicit `trusted` entry in
`config.toml`:

```toml
[projects."D:\\work\\project"]
trust_level = "trusted"
```

`kl --trust` and the `workspace.trust` RPC persist that entry even for
`--ephemeral` sessions. The active policy adds rule files in increasing
precedence from the trusted git root through each ancestor directory to the
workspace, after user-level `$KL_HOME/rules/*.rules`. An explicit `untrusted`
entry on the workspace or an ancestor stops project-rule loading and causes
`--trust` to fail rather than overwrite the decision.

Interactive TUI clients query `workspace.trust.get` at startup, session switch
and after `/cd`. For an `unset` project, a writer client shows the folder-access
disclosure and asks before calling `workspace.trust`; cancelling only suppresses
the prompt for the current process and writes nothing. An explicit `untrusted`
project is reported without a confirmation popup and keeps project rules
disabled.

## Path safety

- Paths are resolved against the canonical workspace and must remain inside the
  policy roots unless explicitly granted.
- Sensitive paths (`.env`, keys, credentials, `.ssh`, `.aws`, `.gnupg`, `.git`)
  are denied or require approval.
- Memory entries are limited to safe `.md` names under `.kl/memory`; traversal,
  symlinked entries and Windows reserved names are rejected.
- Todo state is stored under `.kl/todos.json` and is bounded in size and entry
  count.

## Shell, git and network

- Shell commands pass command-pattern checks before approval.
- `policy.execpolicy_rules` loads Codex-compatible `prefix_rule` and
  `host_executable` files relative to `config.toml`. Matching rules use the
  strictest decision (`forbidden` > `prompt-user` > `prompt` > `allow`), and
  `match` / `not_match` examples are validated when the policy loads.
  `policy.resolve_host_executables` opts into basename fallback for absolute
  command paths, subject to any host executable declarations.
- Trusted projects additionally load `.kl/rules/*.rules` from the git root
  through nested ancestor directories; project rules are ignored until trust
  is explicitly saved.
- Hard dangerous-command and network denials run before execpolicy and cannot
  be overridden by an `allow` rule. Prompt/forbidden rules still apply in the
  verify stage even when the command is otherwise on the verification list.
- `policy.env_allowlist` switches to a clean environment with only listed
  variables.
- `policy.network_allowlist` rejects URLs outside the configured hosts.
- `web_fetch` additionally rejects loopback, private, link-local, multicast,
  userinfo, non-http(s) and non-standard-port destinations, and revalidates
  every redirect.
- Git writes require approval; read-only inspection is recognized separately.
- Shell and git run through the active sandbox.

## Sandbox backends

The default is `sandbox.mode = "strict"`: it requires a real OS backend and
fails closed when the selected backend is unavailable. `policy` uses the policy
engine only and does not provide OS isolation.

| Platform | Backend | Main controls |
|---|---|---|
| Windows | AppContainer | workspace grants, child-process Job Object, loopback network isolation |
| Linux | bubblewrap | read-only host, writable roots, user/PID/IPC/UTS namespaces, network namespace |
| macOS | Seatbelt | deny-by-default profile, granted roots, network policy |

MCP server processes start through the active sandbox. Shell `tty=true` uses a
PTY where the backend can be wrapped; Windows AppContainer rejects PTY rather
than running unsandboxed. Streamable HTTP MCP clients connect only to explicit
`http://` or `https://` URLs from `mcp.toml`, reject redirects, bound response
bodies and perform no OAuth or login flow.

## Memory and context

- Workspace memory is under `.kl/memory`; user memory is under `~/.kl/memory`.
- Memory injection is bounded in characters/tokens and recorded in audit.
- Writes and deletes use the normal policy and approval channel.
- `/memory` exposes list, read, write and delete operations through protocol
  methods; clients do not access memory files directly.
- Automatic turn compaction and `/compact` preserve complete tool-call/result
  pairs and the most recent rounds. A model summary is bounded and falls back to
  mechanical trimming on provider failure.
- `context.compacted` records `turn.auto` or `session.compact`, the omitted
  count, estimated tokens and summary status.
- Local-server sessions have one writer lease; other clients may attach as
  read-only observers. While another client holds the lease they cannot start
  turns, cancel turns, answer approvals, or rename/archive/delete/compact the
  session.

## Plugins

- Sidecar and WASM tools use manifest v1 and host-side permission checks.
- Sidecars receive a clean environment and a per-instance capability token.
- WASM receives only `host-log` and `host-time` imports.
- Integrity and optional Ed25519 signatures are checked before activation.
- External plugins are disabled by default.

## Audit

Every tool request produces an audit record and persisted session events.
Policy denials emit `sandbox.violation`; approvals emit
`tool.approval.requested` and `tool.approval.resolved`. Audit JSONL is the
source of truth; SQLite is a query index.

## Credentials

Provider keys live only in `~/.kl/credentials/<provider>.key`, written and read
by Core. GUI and TUI clients send a new key through `provider.set_api_key` and
show only whether it is configured; they never read the file or echo the value.

## Known limits

- Real provider/MCP live smoke still requires credentials or a local server.
- MCP startup connections use the Core launch workspace; `mcp.reload` uses the
  current session workspace. Per-session MCP clients and streaming resource
  subscriptions remain future work.
- DNS rebinding protection is based on pre-request resolution; pinning the
  connection address would be a later hardening step.
- Execpolicy applies only to simple shell commands. Pipelines, redirections,
  substitutions and compound commands require the normal approval path instead
  of receiving a prefix-rule auto-allow.
- Projection from the event log is best-effort after context compaction; exact
  compacted tails require `state.json`. A missing or corrupt state file still
  rebuilds valid tool pairs and the compaction summary.
- The release RID list is fixed; adding a RID requires an ADR.
