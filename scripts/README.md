# KL scripts

Python tooling for the repository. This is development tooling only: product
binaries and the runtime do not depend on Python (see
[`../docs/adr/0001-rust-core-csharp-cli.md`](../docs/adr/0001-rust-core-csharp-cli.md)).
Run the scripts from the repository root with Python 3.11+.

The Tauri GUI build also needs Node.js 22+ and uses `npm` from `gui/`.

## Build and packaging

| Script | Purpose |
|---|---|
| `build.py` | Build Core, sandbox runner, TUI and Tauri GUI, then stage them under `bin/`. Flags: `--skip-checks`, `--output`, `--configuration`, `--runtime`. |
| `package.py` | Build a release archive for an explicit `--rid` and `--rust-target`; `--gui` includes the Tauri client, `--zig` cross-links. |
| `tauri_gui.py` | Prepare the `kl-core` sidecar and invoke the Tauri GUI build. |
| `verify_package.py` | Check a packaged bundle's layout, executables and RID format; `--gui` requires the bundled GUI. |
| `package_format.py` | Shared RID table and binary-format helpers imported by the scripts above. |
| `smoke_gui.py` | Launch and close a packaged Tauri GUI in an isolated home with a scripted exit (`--rid`, `--output`). |

## Repository checks

Run by CI in `.github/workflows/ci.yml`.

| Script | Purpose |
|---|---|
| `check_docs.py` | Assert documented claims against code, schemas and workflows. |
| `check_docs_test.py` | Unit tests for `check_docs.py`. |
| `check_protocol.py` | Keep Rust protocol methods and events in sync with the JSON schema. |
| `check_protocol_test.py` | Unit tests for `check_protocol.py`. |
## Demos, benchmark and fixtures

| Script | Purpose |
|---|---|
| `demo-policy.py` | Build, run a scripted task against `tests/examples/policy-demo-template` and assert denied audit records. |
| `demo-e2e.py` | Build, run a scripted agent task and assert the edit plus the audit trail. |
| `demo-plugin.py` | Install a fake plugin, run its tool, hot-upgrade to v2 and run again. |
| `benchmark.py` | Run the 23 acceptance tasks; `--dry-run`, `--verify-only`, `--state initial` or `solution`. |
| `live-smoke.py` | Optional real-provider/MCP smoke; records status under `tests/fixtures/providers/`. |
| `make-tls-cert.py` | Generate the throwaway certificate and key for the TLS transport test. |

## Related

- [`../docs/README.md`](../docs/README.md) — documentation index
- [`../docs/project-structure.md`](../docs/project-structure.md) — repository layout
- [`../docs/plugin-api/README.md`](../docs/plugin-api/README.md) — plugin contract used by the demo
