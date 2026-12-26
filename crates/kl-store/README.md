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

`SessionStore` with `create`, `create_with_prompt_cache_key`, `create_ephemeral_with_prompt_cache_key`, `create_subagent`, `create_side`, `load`, `list`, `save`, `delete`, `rename`,
`set_archived`, `set_pinned`, `set_hidden`, `list_archived`, `append_event`, `set_turn_state`, `set_status`,
`read_events`, `project_messages`, `last_seq` and `search_messages`;
`SessionMeta`, `SessionData`, `StoredEvent`, `StoreError` and
`MessageSearchMatch`; `project_messages` rebuilds valid tool pairs and
compaction summaries, and the `TURN_STATE_*` constants describe idle, working
and waiting-for-approval sessions. `search_messages` matches visible
user/assistant text case-insensitively and returns bounded snippets with UTF-8
byte match ranges while skipping internal/tool/system rows.
`SessionData.discovered_tools` persists session-scoped deferred-tool activations
with a backward-compatible empty default. `SessionData.context_start` persists
the first message index of the active model context window without dropping
earlier stored history.
`SessionMeta.kind` and `SessionMeta.parent_session_id` persist persistent
subagent and side-conversation relationships with backward-compatible defaults
for older rollouts. `SessionMeta.prompt_cache_key` persists the session-derived,
omitted or custom prompt-cache key policy, defaulting to session-derived for
older rollouts. `SessionMeta.pinned` and `SessionMeta.hidden` persist Agent
Command Center state across reloads, with `set_pinned` and `set_hidden` owning
those mutations.
`SessionData.permission_grants` persists explicit session-scoped filesystem,
glob and network grants; older rollouts deserialize it as empty.

## Responsibilities

- Own the session file format and its sequence-ordered event log.
- Serialize rollout writes and read-modify-write sequences.
- Project stored events back into messages for resume and history.
- Keep `ephemeral` sessions, events and attachments in memory only; saving,
  loading, archiving or deleting them never creates rollout or attachment
  files, while persistent/ephemeral attachment copies remain supported.

## Boundaries

- No agent, policy or sandbox decisions.
- No UI state; the GUI keeps its own `~/.kl/gui/state.json`.

## Tests

`cargo test -p kl-store` covers creation, replay, projection, archive,
legacy migration and torn-line tolerance.

## Related

- [`../kl-protocol/README.md`](../kl-protocol/README.md) — event types
- [`../kl-core/README.md`](../kl-core/README.md) — the owner of sessions
