# kl-audit

Append-only runtime audit. Every tool invocation produces exactly one record,
including denied and failed invocations. Raw records stay in rotated JSONL
files; SQLite is the query index.

## Key API

`AuditRecord` (ids, timestamp, actor, tool, action, resource, decision,
approval, hashes, args/output digests), `AuditSink`, `JsonlAudit`,
`SqliteAuditIndex`, `AuditLog`, `MemoryAudit`, `AuditError`, `hash_json` and
`hash_text`.

## Responsibilities

- Append records atomically and serve bounded tails.
- Rotate JSONL at 10 MiB by default and keep five files.
- Mirror records into the SQLite index and backfill an existing JSONL file.
- Keep the in-memory sink for tests and dry runs.

## Boundaries

- No policy decisions or approvals; callers record what happened.
- JSONL is the source of truth; the SQLite index can be rebuilt from it.

## Tests

`cargo test -p kl-audit` covers append/tail, rotation, SQLite indexing,
backfill and stable hashes.

## Related

- [`../kl-core/README.md`](../kl-core/README.md),
  [`../kl-tools/README.md`](../kl-tools/README.md)
- [`../../docs/security/policy.md`](../../docs/security/policy.md)
