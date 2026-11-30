# kl-store

Session persistence in a Codex-style home layout.

## Layout

```text
sessions/YYYY/MM/DD/rollout-<stamp>-<id>.jsonl   meta, events, checkpoints
archived_sessions/                                archived rollouts
session_index.jsonl                               one line per session
history.jsonl                                     history entries
```

Each rollout line is a meta record, an event record or a state checkpoint that
holds the projection through a sequence. Saves append a compact checkpoint
instead of rewriting the event log. Legacy `session.json`, `events.jsonl`
and `state.json` directories are migrated on open.

## Key API

`SessionStore` with `create`, `load`, `list`, `save`, `delete`, `rename`,
`set_archived`, `list_archived`, `append_event`, `set_turn_state`,
`read_events`, `project_messages` and `last_seq`; `SessionMeta`, `SessionData`,
`StoredEvent`, `StoreError`; `project_messages` rebuilds valid tool pairs and
compaction summaries, and the `TURN_STATE_*` constants describe idle, working
and waiting-for-approval sessions.

## Responsibilities

- Own the session file format and its sequence-ordered event log.
- Serialize rollout writes and read-modify-write sequences.
- Project stored events back into messages for resume and history.

## Boundaries

- No agent, policy or sandbox decisions.
- No UI state; the GUI keeps its own `~/.kl/gui/state.json`.

## Tests

`cargo test -p kl-store` covers creation, replay, projection, archive,
legacy migration and torn-line tolerance.

## Related

- [`../kl-protocol/README.md`](../kl-protocol/README.md) — event types
- [`../kl-core/README.md`](../kl-core/README.md) — the owner of sessions
