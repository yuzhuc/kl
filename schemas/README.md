# JSON schemas

All machine-readable schemas live in this directory, mirroring how the
codex repo groups its schema tooling in one top-level place.

| Path | Purpose |
|---|---|
| `protocol/v1/envelope.schema.json` | JSON-RPC envelope used on every kl-core link |
| `protocol/v1/methods.schema.json` | method names, params and result shapes |
| `protocol/v1/fixtures/` | shared contract fixtures, loaded by `kl-protocol` and `kl-sdk` tests |
| `plugin/manifest-v1.schema.json` | plugin manifest validation schema |

Keep them in sync with the Rust types:

- `python scripts/check_protocol.py` — Rust method/event constants stay in
  step with `methods.schema.json`.
- `cargo test -p kl-protocol` — contract tests validate every fixture
  against the JSON Schemas.

Schema files are referenced from the repository root by path
(`schemas/...`); do not move them into crates.
