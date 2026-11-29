# kl-index

Lightweight repository index used by deep mode. The index is intentionally
shallow: file metadata plus a small set of declaration symbols. It is not a
symbol graph, type checker or LSP.

## Responsibilities

- Build an index from the workspace and cache it in a versioned JSON file
  (`CACHE_VERSION`), refreshing when files change.
- Record path, language, line count, modification time and declaration symbols
  for each file; files larger than 512 KiB are not parsed for symbols.
- Search with `IndexQuery` (path, symbol, language, recency, changed-only,
  limit defaulting to 50).
- List changed files, find test files and select a `TestPlan` for a change.
- Render bounded prompt context for a task through `prompt_context`.

## Key API

`RepoIndex` with `load`, `load_with_cache`, `build`, `rebuild_with_cache`,
`invalidate`, `search`, `changed_files`, `test_files`, `select_tests` and
`prompt_context`; `IndexedFile`, `Symbol`, `IndexQuery`, `TestPlan`,
`IndexError`.

## Boundaries

- No edits, execution or policy.
- Symbol extraction is regex-based and per file, not a compiler front end.

## Tests

`cargo test -p kl-index` covers language/test-path classification, keyword
extraction and the repository index in `tests/repository_index.rs`.

## Related

- [`../kl-agent/README.md`](../kl-agent/README.md),
  [`../kl-core/README.md`](../kl-core/README.md)
