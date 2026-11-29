# kl-review

Deterministic diff review pipeline used by `kl review`. Local scanners are the
source of truth; the model contribution is optional and is merged only after
parsing a structured finding array.

## Responsibilities

- Collect review context (`collect_context`) and scan changed lines for
  deterministic findings (`scan_local`), including security patterns.
- Merge runtime/audit findings (`runtime_findings`).
- Build the optional model prompt (`model_prompt`), parse structured model
  findings (`parse_model_findings`) and turn failures into warnings.
- Apply mode thresholds in `finalize`: `quick` keeps confidence ≥ 0.80,
  `standard` ≥ 0.50, `strict` keeps everything.

## Key API

`ReviewMode`, `Severity`, `Finding`, `AddedLine`, `ChangedFile`,
`ReviewContext`, `ReviewReport`, `ReviewError`; `llm_warning`.

## Boundaries

- No tool execution, approval or sandbox; the caller supplies the diff and
  runs any model turn.
- Local findings never depend on a model call.

## Tests

`cargo test -p kl-review` covers prompt assembly, finding parsing, mode
filtering and the fixture pipeline in `tests/fixture.rs`.

## Related

- [`../kl-core/README.md`](../kl-core/README.md) — hosts `review.run`
- [`../../docs/architecture/overview.md`](../../docs/architecture/overview.md)
