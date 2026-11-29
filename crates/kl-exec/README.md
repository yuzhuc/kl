# kl-exec

Process execution with cancellation, timeout and bounded output capture.

## Responsibilities

- Describe a command with `CommandSpec`: program, args, working directory,
  timeout, output limit, environment and whether to clear it.
- Spawn the process, capture stdout/stderr with limits, and kill it on timeout
  or cancellation.
- Report structured errors through `ExecError`.
- Provide `read_limited` for other crates that stream bounded output.

## Boundaries

- No sandbox isolation; `kl-sandbox` applies backends before spawning.
- No shell interpretation, policy or approval; callers pass a resolved argv.

## Tests

`cargo test -p kl-exec` covers output capture, bounded output and timeout kills.

## Related

- [`../kl-sandbox/README.md`](../kl-sandbox/README.md),
  [`../kl-tools/README.md`](../kl-tools/README.md)
