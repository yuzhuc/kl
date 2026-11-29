# kl-sandbox

The unified process sandbox boundary. It selects, probes and applies an OS
backend, and exposes the policy-only mode for non-strict operation. The
policy-only backend is not an OS sandbox.

## Modes

- `off` — run without a sandbox.
- `policy` — default; policy decisions only, no OS isolation.
- `strict` — require a real OS backend and fail closed when it is unavailable.

## Backends

`auto`, `appcontainer` (Windows), `bubblewrap` (Linux), `seatbelt` (macOS),
`mxc` (external launcher, optional `mxc_command` probe), `policy` and `off`.
`SandboxConfig` carries the mode, backend and probe timeout.

## Key API

`SandboxMode`, `SandboxBackendKind`, `SandboxConfig`, `SandboxCapabilities`,
`SandboxProbe`, `SandboxStatus`, `SandboxPolicy`, `SandboxLauncher`,
`SandboxManager`, `SandboxChild`, `SandboxError`, `SandboxViolation`,
`SandboxBackend`; `is_z_failure` detects isolated network failures.

`SandboxLauncher` describes a command line with isolation already applied, so
an external PTY runner can spawn it without re-applying the backend.

## Boundaries

- No policy decisions; callers pass a `SandboxPolicy` derived from `kl-policy`.
- No tool logic or approval handling.
- Shell commands and MCP servers share this boundary.

## Binaries

- `src/bin/kl-sandbox-runner.rs` runs a command inside the selected backend.
- `src/bin/kl-net-probe.rs` is a network-isolation test helper.

## Tests

`cargo test -p kl-sandbox` plus `tests/os_sandbox.rs`,
`tests/appcontainer_network.rs` and `tests/runner_binary.rs`.

## Related

- [`../kl-policy/README.md`](../kl-policy/README.md),
  [`../kl-tools/README.md`](../kl-tools/README.md),
  [`../kl-core/README.md`](../kl-core/README.md)
- [`../../docs/security/policy.md`](../../docs/security/policy.md)
