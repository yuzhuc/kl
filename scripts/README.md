# KL scripts

Python tooling for the repository. This is development tooling only: product
binaries and the runtime do not depend on Python (see
[`../docs/adr/0001-rust-core-csharp-cli.md`](../docs/adr/0001-rust-core-csharp-cli.md)).
Run the scripts from the repository root with Python 3.11+.

## Build and packaging

| Script | Purpose |
|---|---|
| `build.py` | Build core, TUI and GUI and stage them under `bin/`. Flags: `--skip-checks`, `--framework-dependent`, `--single-file`, `--output`, `--configuration`, `--runtime`. |
| `package.py` | Build a release archive for an explicit `--rid` and `--rust-target`; `--gui` includes the Avalonia client, `--self-contained` bundles the runtime, `--zig` cross-links. |
| `verify_package.py` | Check a packaged bundle's layout, executables and RID format; `--gui` requires the bundled GUI. |
| `package_format.py` | Shared RID table and binary-format helpers imported by the scripts above. |
| `smoke_gui.py` | Launch and close a packaged GUI in an isolated home with a scripted exit (`--rid`, `--output`). |

## Repository checks

Run by CI in `.github/workflows/ci.yml`.

| Script | Purpose |
|---|---|
| `check_docs.py` | Assert documented claims against code, schemas and workflows. |
| `check_docs_test.py` | Unit tests for `check_docs.py`. |
| `check_protocol.py` | Keep Rust, schema and C# protocol constants in sync. |
| `check_protocol_test.py` | Unit tests for `check_protocol.py`. |
| `check_i18n.py` | Validate the GUI catalog: complete keys, non-empty zh/en, matching placeholders and no un-migrated literals. |

## Localization helpers

| Script | Purpose |
|---|---|
| `i18n_extract.py` | Extract Chinese XAML literals into `gui/Kl.Gui/Resources/i18n/zh.json` + `en.json` and rewrite them as `S.<sha8>` keys. |
| `i18n_cs.py` | One-off C# literal migration helper (`Loc.T`/`Loc.F`); not used by CI or docs, kept for reruns. |

## Demos, benchmark and fixtures

| Script | Purpose |
|---|---|
| `demo-policy.py` | Build, run a scripted task against `examples/policy-demo-template` and assert denied audit records. |
| `demo-e2e.py` | Build, run a scripted agent task and assert the edit plus the audit trail. |
| `demo-plugin.py` | Install a fake plugin, run its tool, hot-upgrade to v2 and run again. |
| `benchmark.py` | Run the 23 acceptance tasks; `--dry-run`, `--verify-only`, `--state initial` or `solution`. |
| `live-smoke.py` | Optional real-provider/MCP smoke; records status under `tests/fixtures/providers/`. |
| `make-tls-cert.py` | Generate the throwaway certificate and key for the TLS transport test. |

## Related

- [`../docs/README.md`](../docs/README.md) — documentation index
- [`../docs/project-structure.md`](../docs/project-structure.md) — repository layout
- [`../docs/plugin-api/README.md`](../docs/plugin-api/README.md) — plugin contract used by the demo
