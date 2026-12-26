# kl-tui

Native Rust terminal client for KL, built with Ratatui and the `kl-sdk` crate.
The `kl` binary provides a Codex-style interactive chat UI plus the existing
`doctor`, `ping`, `run`/`exec`, `resume`, `fork`, `review`, `audit`, `provider`,
`auth`, `agents`, `subagent`, `side`, `model`, `plugin`, `mcp`, `hooks`,
`config`, `worktree`, `queue`, `search`, `features`, `debug`, `serve` and
`daemon`, plus `execpolicy check`. `kl provider models <id> [--json]` asks Core
`provider.models` to query the provider's protocol endpoint and print the
discovered model IDs without rewriting provider configuration. In the TUI,
`/model` and `/provider` accept `d` to discover models for the selected provider,
merge new IDs into the Models overlay, and let Enter write a selected model via
`provider.model.upsert` before setting it as the default. New entries start
with conservative editable context/output limits; sibling models and unknown
provider-file fields are preserved.

`kl exec --json` is a machine-readable non-interactive stream: stdout contains
one JSONL object per line (`thread.started`, `turn.*`, `item.*`, and the
`kl.result` compatibility record), while diagnostics stay on stderr. Prompts
come from argv or stdin; `--output-schema` is sent through Core and validates
the final JSON result. Core reports native `json_schema` or prompt fallback,
with fallback warned on stderr in JSONL mode or visibly in plain mode; `review`
flows reject `--output-schema`.
`kl exec resume` and `kl exec fork` accept a session id, name, or `--last`
(`--all` disables workspace filtering); `kl exec review` supports
`--uncommitted`, `--base`, `--commit` with optional `--title`, custom
instructions, and JSON output. `--ephemeral` keeps a direct run in Core memory,
or forks a saved session into memory before resuming, without writing session
files or changing the saved source session.

`kl execpolicy check --rules <path>... [--pretty]
[--resolve-host-executables] <command...>` evaluates Codex-compatible
`prefix_rule` and `host_executable` files and emits the same JSON match shape.
Configured `policy.execpolicy_rules` are applied to shell commands before
auto-approval; hard dangerous-command and network denials still win.
`kl --trust ...` (or `workspace.trust`) persists a project's canonical git root
as trusted; subsequent CLI/TUI sessions load `$KL_HOME/rules/*.rules` and then
the trusted project's `.kl/rules/*.rules` from the repository root down to the
workspace. Explicit `untrusted` entries block both loading and `--trust`.
At startup, after a session switch and after a successful `/cd`, the TUI calls
`workspace.trust.get` for the active workspace. For `unset` projects a writer
shows the folder-access disclosure and confirmation modal; confirming persists
trust through `workspace.trust`, while cancelling is remembered only for the
current process. Explicit `untrusted` projects show an informational notice,
never a trust popup, and remain fail-closed.

The interactive UI covers the transcript, Markdown tables, language-tagged
highlighted code blocks, nested/task lists, nested blockquotes, emphasis,
strikethrough, reference-style links, footnotes, inline/display math fallback,
Mermaid text fallback, links, image links with local workspace raster previews or visible fallbacks, tool and diff cells,
Codex-style `update_plan` checklist cells with completed/in-progress/pending
states, Plan-mode `Proposed Plan` Markdown cells rendered from `plan.delta`,
`hook prompt:` info cells from lifecycle-hook additional context,
image-view cells that reuse the local raster preview path, MCP tool-call cells
with server/tool/arguments/result details, hosted `web_search`
search/complete/failed cells with the standard running-tool spinner animation, multi-resource approval modals with legacy single-resource
fallback (`Ctrl+A` full-screen scrolling and `o` matching tool record),
explicit `request_permissions` modals (`y` allow turn, `s` allow session,
`n`/Esc deny, Ctrl+A full-screen scrolling, arrows/Tab select, Enter confirm;
mouse rows select), structured user input with previous/next question
navigation that preserves per-question answers, confirmation modals,
attachments, `--yes`/auto-approve JSONL permission responses, and
slash-command overlays, session selection, model/provider panels with route
capability details, model discovery/write-back, the Core-persisted `/config` generation-control panel, keyboard
history/backtrack with full draft restore and inline `Ctrl+R` history search,
transcript search and character/word/line selection (keyboard, click, double/triple
click, Shift-click and drag) with Unicode grapheme/display-width highlighting,
Markdown table cell marking (`m`), cell-by-cell keyboard movement, triple-click
cells, rectangular drag/copy with escaped-pipe and empty-cell preservation,
viewport-sized paging, and automatic top-of-page history loading through
`session.item.list` typed Items (preserving tool,
diff, Plan, error and compaction payloads with exact cursor paging), whole-response/code/quote Markdown copy, raw copy-friendly
output, bounded incremental stable-transcript caching (4096 settled lines,
on-demand old-viewport rehydration, width/theme/raw/verbose reflow) that
re-renders only the active streaming/tool tail and clones only the visible
viewport, Core feature diagnostics, local daemon restart/stop confirmation,
merged live/retained warnings, managed git worktrees, git diff paging,
Core-persisted goals with edit/replace confirmation and status indicators,
model-advertised Persistent mode, session workspace changes, Core-persisted
prompt queue with active-turn steering and resume, Core-managed background
processes with `/ps` and `/stop`, cross-session `/search` over conversation
text, archive/delete confirmations and Markdown
export. Transport and session
lifecycle come from `kl-sdk`; the TUI only owns presentation, input and
client-side state. Live event notifications prefer Core's additive
`params.items` lifecycle (`item.started` / `item.updated` / `item.completed`)
for messages, hook prompts, tools, image views, MCP calls, diffs, searches,
Plan updates, proposed plans, compaction and subagent activity, while falling
back to the raw compatibility event when
connected to an older Core. Successful `update_plan` calls render only as
checklist history; generic tool cells are suppressed. Plan-mode proposed-plan
blocks render as a separate copyable Markdown cell and survive history reloads.
Projected Item IDs match `session.item.list`; history reload restores the
item-to-row index map so reconnect/resume updates replace the existing row
instead of appending a duplicate.
client-side state.

`cargo test -p kl-tui --test ui_snapshots` freezes all 35 overlay kinds at
96x24 under reduced motion, including list/detail panels, picker and checkbox
states, conversation search, pager Find/selection, and the live terminal pane.
Set `UPDATE_TUI_SNAPSHOTS=1` to regenerate them after an intentional visual
change. Detail-only overlays use the full body width without an empty-list
message or stray divider.

Pending image attachments are decoded within the 32 MiB image budget (PNG,
JPEG, GIF and WebP; GIF uses its first frame) and shown as a horizontal strip of
6x3-cell thumbnails above the composer. Kitty terminals receive chunked
base64 graphics, iTerm2 uses OSC 1337 inline images, and Sixel terminals get a
64-color RLE encoding when cell pixel metrics are available. Tmux sessions use
DCS passthrough; unsupported terminals, oversized images and Sixel without
window metrics keep the attachment label and metadata instead of emitting raw
image bytes into the transcript.

Transcript Markdown images resolve locally only when their canonical path
stays inside the session workspace; successful `view_image` results render
the path returned by the approved tool. Both use the same 32 MiB decoder and
Kitty/iTerm2/Sixel encoders, reserve up to 32x8 rows, follow transcript
scrolling and viewport clipping, and keep the `[image: ...]` text fallback in
raw output, unsupported terminals, or decode/workspace failures. Previews are
cached by path metadata, protocol, cell metrics, and size limit with stable
image IDs for Kitty cleanup.

Run from the workspace root:

```powershell
cargo run -p kl-tui -- chat --workspace .
cargo run -p kl-tui -- doctor
cargo run -p kl-tui -- --no-alt-screen chat --workspace .
```

`--no-alt-screen` keeps the TUI in a primary-screen inline viewport instead
of entering the alternate screen buffer. Completed transcript cells are
written above the viewport into the terminal's native scrollback; streaming
responses and running tools stay live until they settle. Ctrl+T still opens
the full searchable transcript/pager. `/tui` chooses the next launch mode
(`Scrollback` or `Fullscreen`) and persists `[ui] fullscreen_transcript`; the
running renderer is left untouched and `--no-alt-screen` remains a launch override.

## Configuration

Preferences are read from `%KL_HOME%\tui.toml` or `~/.kl/tui.toml` before the
terminal enters raw mode. Invalid TOML, unknown actions, unknown contexts,
malformed chords and ambiguous bindings fail immediately instead of leaving a
partially configured TUI.

```toml
[ui]
animations = true
status_line = ["model", "effort", "permissions", "context", "goal"]
terminal_title = ["session", "state"]
raw_output_mode = false
fullscreen_transcript = true
notifications = true
notification_method = "auto"
notification_condition = "unfocused"

[keymap.global]
leader = "ctrl+x"
open_transcript = ["ctrl+t", "f6"]
quit = "ctrl+q"

[keymap.composer]
submit = "ctrl+s"
newline = "none"

[keymap.list]
down = ["down", "j"]
toggle = "space"

[keymap.pager]
copy = "y"
close = ["esc", "q"]
```

Each action accepts one key string, a list of key strings, or `none` to remove
all bindings for that action. A string containing a space is a leader/chord,
for example `"g g"` or `"d d"`. Modifiers are `ctrl`, `alt`, `shift` and
`super`; named keys include `enter`, `esc`, `tab`, `backtab`, `backspace`,
`delete`, `insert`, arrows, `home`, `end`, `pageup`, `pagedown`, `space` and
`f1` through `f24`. `[keymap.global] leader` defaults to `ctrl+x` and accepts
one or more single prefix keys. Bindings beginning with the `leader` token are
expanded for every configured prefix, for example `open_agents = "leader a"`
or `select_transcript = ["leader [", "ctrl+space"]`. Plain-character leaders
and `Ctrl+Alt` character combinations are rejected so ordinary text and AltGr
input are never intercepted; `none` disables leader shortcuts. Implicit
Codex defaults (`leader a` for the Agent Command Center and `leader [` for
transcript selection) yield to explicitly configured shortcuts, while two
explicit bindings that claim the same sequence fail validation.

Terminal notifications default to enabled while the TUI is unfocused. Set
`notifications = false` to disable them or provide an event list such as
`["agent-turn-complete", "approval-requested", "async-question"]`; set
`notification_condition = "always"` to notify even while focused.
`notification_method` accepts `auto` (OSC 9 when supported, otherwise BEL),
`osc9`, `osc777` or `bel`. tmux passthrough is detected automatically,
Ghostty bodies are capped at 255 bytes, and control characters are sanitized.
`raw_output_mode = true` (or the `raw_output` alias) starts transcript output in
copy-friendly plain-text mode; `/raw` toggles it at runtime for subsequent
scrollback commits.

On first launch the TUI performs a bounded 450 ms host screen-reader probe.
When a reader is detected and `animations` is not explicitly configured, it
persists `[ui] animations = false` and `screen_reader_detection_done = true`;
later launches skip detection. Explicit animation preferences and unrelated
configuration/comments are preserved.

Supported keymap contexts are `global`, `composer`, `editor`, `chat`, `popup`, `vim_normal`,
`vim_operator`, `vim_search`, `vim_text_object`, `list`, `history`, `pager`, `approval`,
`prompt`, `user_input` and `agents`.
More specific contexts override the global map. Overriding an action replaces
its complete default binding list, so include every key that should remain
active.

Useful actions by context:

- `global`: `quit`, `interrupt`, `open_transcript`, `find_transcript`, `open_history`,
  `open_agents` (`leader a`), `focus_main_composer` (`leader c`, closes an active
  overlay/backtrack or returns a side conversation to its parent),
  `select_transcript` (`leader [` plus the legacy Ctrl+Space binding),
  `focus_activity` (F4), `open_history`,
  `copy_last_response` (Ctrl+O), `paste`, `open_external_editor`, `clear_terminal`
  (Ctrl+L), `toggle_raw_output` (Alt+R), configurable `toggle_vim_mode`, and
  the runtime-only `open_warnings` (F2, not accepted as a config key).
- `composer`: `submit` (Enter; send, or steer an active turn), `queue` (Tab,
  persist and queue while busy), `complete`, `cycle_permissions`,
  `toggle_shortcuts` (`?`, open/close the shortcut guide), `close`,
  `edit_queued_prompt`, `return_queued_prompt`, `page_up`, `page_down`, `undo`,
  `redo`, `history_search_previous` (Ctrl+R), `history_search_next` (Ctrl+S).
- `editor`: composer text editing, evaluated after `composer` and before `global`
  while popups retain first priority: `newline` (`insert_newline`, with
  Shift+Enter/Ctrl+J/Alt+Enter and Enter fallback when submit is unbound),
  `move_left`/`move_right`/`up`/`down` (aliases `move_up`/`move_down`),
  `move_word_left`/`move_word_right`,
  `home`/`end` (`move_line_start`/`move_line_end`; Ctrl+A/E cross a line boundary
  at the edge), `backspace` (`delete_backward`), `delete_forward`, word deletes,
  `delete_to_line_start`/`delete_to_line_end` (`kill_line_start`/`kill_line_end`),
  `kill_whole_line` (unbound by default), and `yank` (Ctrl+Y pastes the shared
  kill buffer). Existing `[keymap.composer]` editing keys remain accepted as
  aliases and override the corresponding `editor` action.
- `chat`: app-level chat shortcuts evaluated before composer fallback:
  `open_presets` (`leader p`), `decrease_reasoning_effort` (Alt+, or
  Shift+Down), `increase_reasoning_effort` (Alt+. or Shift+Up),
  `skip_question` (Ctrl+]), `edit_queued_prompt` (Shift+Left/Alt+Up) and
  `prompt_stack_back` (Shift+Right/Alt+Down). `scroll_up` and `scroll_down`
  scroll the main transcript one row when configured, and `interrupt_turn` is
  accepted as a Chat alias for the turn-cancel/close action. These actions,
  plus `previous_permission_mode` and `next_permission_mode`, are configurable
  and unbound by default; legacy
  composer aliases such as `submit`, `queue`, `undo` and `redo` remain accepted
  under `[keymap.chat]` and map back to the composer. Outside a question stack,
  `prompt_stack_back` keeps the existing return-to-queued-prompt behavior.
- `list`: `up`, `down`, `move_left`, `move_right`, `page_up`, `page_down`,
  `top`, `bottom`, `accept`, `close`, `search`, `toggle`. List overlays that
  expose horizontal choices (session-picker sort/scope or archive filters)
  receive the remapped left/right actions through the same context.
- `agents`: `next_group`, `previous_group`, `resume`, `new_task`,
  `new_worktree`, `fork`, `rename`, `stop`, `archive`, `delete`, `hide`,
  `toggle_pin`, `toggle_grouping`, plus `search` and list navigation actions.
- `pager`: `up`/`down` (aliases `scroll_up`/`scroll_down`, default
  Up/k/Down/j), `page_up`/`page_down` (PageUp/Ctrl+B and PageDown/Ctrl+F),
  `half_page_up`/`half_page_down` (Ctrl+U/Ctrl+D), `top`/`bottom` (aliases
  `jump_top`/`jump_bottom`, default Home/g g and End/G), `toggle`, `copy`,
  `copy_markdown` (alias `mark_markdown`, default `m`), `search` (alias
  `find`), `next_match`, `previous_match`, `accept`, `close` (alias
  `close_transcript`).
- `history`: `up`, `down` (Ctrl+R/Ctrl+S step while searching), `accept`,
  `close`, `backspace`.
- `approval`: `open_fullscreen` (Ctrl+A/Ctrl+Shift+A; PgUp/PgDn scroll long
  details, Ctrl+A or Esc exits fullscreen before declining or cancelling),
  `open_thread` (`o`,
  opens the matching tool record in detailed transcript and Esc returns to the
  pending approval), `previous`, `next`, `accept`, `close`, `approve`,
  `approve_prefix` (alias `approve_for_prefix`, default `p`),
  `approve_session` (defaults to both `a` and `s`), `deny` (`d`, denies this
  request while allowing the turn to continue), `decline` (`n`) and `cancel`
  (`c`). On a tool approval, `n`, `c`, and `Esc` cancel the active turn and
  remove that turn's queued approval/permission modals so the composer is ready
  for corrective guidance; without an active turn the same actions safely
  respond with Deny. The rendered options also include `No, continue without
  running it` and `No, and tell KL what to do differently`. Permission requests
  reuse this context for `a`/`s`, but `d`, `n`, `c`, and `Esc` deny only the
  current permission request and never cancel the turn. The same full-screen
  path scrolls long permission request summaries. When Core proposes a shell
  prefix, the modal adds `Allow commands starting with ...`; keyboard and mouse
  selection share the same `allow_prefix` response. Permission requests show
  `Allow for this turn`, `Allow for this session` and deny options; an
  interactive plain CLI asks `y/s/N`, while non-interactive and JSONL modes
  deny unless `--yes` is set.
- `user_input`: `shift+right`/`alt+down` map to `prompt_stack_back` and move to
  the previous question, while `shift+left`/`alt+up` reuse `edit_queued_prompt`
  to move forward; answers and custom text remain attached to each question.
  `ctrl+]` maps to `skip_question`, omitting the focused question from the
  submitted answer map; skipping the last question submits the remaining
  answers (or an empty map when every question was skipped).
- Vim normal mode supports `h/j/k/l`, `w/b/e`, `0/^/$`, `gg/G`, `x/X`, `D/C/Y`,
  `i/a/A/I/o/O`, `u/Ctrl+R`, `d/c/y` operators, `dd/cc/yy`, `p/P`, and
  `i/a` text objects for words, big words, parentheses, brackets, braces,
  quotes and backticks (`iw/aw`, `ci"`, `yi(` and similar). Numeric prefixes
  (`2w`, `3dw`, `2d3w`, `2dd/cc/yy`, `2x/X/D/C/Y`) and line-local `f/F/t/T`
  character find/till motions work in normal mode and as operator motions
  (`dfx`, `ctb`, `yT"` and similar). Replacement commands cover `r<char>`,
  `R` overwrite mode (including Backspace restore, paste overwrite and grouped
  undo), `s` substitute character and `S` substitute line. `/` and `?` open a
  composer-local Vim search footer with editable queries, `/`/`?`/`n`/`N`
  wrap-around navigation, operator search (`d/`, `c/`, `y/`) and match
  highlighting. Dot repeat (`.`) replays the last semantic change, including
  counts, insert/replace sessions, text objects, find/till and search motions;
  it is configured as `[keymap.vim_normal] repeat_last_change` (alias `repeat`)
  and survives later command rebinding. Counts saturate at
  999 and expire after ten seconds. Operator/text-object bindings can be overridden in
  `[keymap.vim_operator]` and `[keymap.vim_text_object]`, including Codex-style
  `motion_*` names; normal find/till bindings use
  `[keymap.vim_normal]` `find_forward`/`find_backward`/`till_forward`/
  `till_backward`.

Press `Left` on empty input to open the Agent Command Center (grouped session and
subagent history). Press `Esc` twice to browse prompt history for backtracking;
`Ctrl+R` in the composer opens inline reverse-i-search, `Ctrl+S` steps forward and
`Enter` accepts a match. Cancelling restores the full composer draft, attachments,
scroll/follow state and history-recall state. Composer editing uses the separate
`editor` context: `Ctrl+A`/`Ctrl+E` cross line boundaries when already at the edge,
word motion follows Unicode word bounds, `Ctrl+K`/`Ctrl+U` kills update the same
register used by Vim and `Ctrl+Y`, and `kill_whole_line` can be bound for linewise
kills. `Ctrl+O` copies the last response. Transcript half-page navigation uses
the actual pager viewport height, and reaching the top requests older history.
`Ctrl+Space` (or the shared `leader [`) opens the transcript and enters character
selection. Arrows/`j`/`k` move the cursor and Shift+arrows extend by grapheme;
`Ctrl/Alt+Left/Right` and `w`/`b`/`e` move by word, `Home`/`End` or `0`/`$` reach
line edges, `v` toggles character selection, and `V`/Shift+`v` toggles whole-line
selection. Mouse clicks select a character, double-click a word, triple-click a
line; Shift-click extends and dragging selects across rows. `y` copies the exact
selection, including newlines and Unicode text, and the first `Esc` clears the
selection before a second `Esc` closes the transcript. `F4` (`focus_activity`)
opens detailed transcript and jumps to the newest tool, reasoning or subagent
activity block, ready for `y` or `Ctrl+T` detail inspection. Closing the
transcript keeps that activity focused inline: `Enter` or `Right`/`l` expands
it, `Left`/`h` collapses it, arrows and `PageUp`/`PageDown`/`Home`/`End` move
between activity blocks, `Esc` clears the focus, and `F4` toggles it off.
Ordinary composer input also releases the inline focus before inserting text.
An open transcript refreshes on live Core events, RPC results, and reconnects
while preserving cursor, column, scroll, selection, Find query/matches and the
marked copy block across the rebuilt lines. `?` toggles the shortcut guide and
can be rebound through `[keymap.composer] toggle_shortcuts`.

Core and session commands:

- `/config` opens an editable generation-control overlay for output verbosity
  (`default`, `concise`, `detailed`) and reasoning summary (`auto`, `off`,
  `detailed`); Enter cycles the selected value and `agent.config.set` persists it
  through Core. `/keymap` shows resolved bindings; `/init` creates `AGENTS.md`;
  `/debug-config` shows the read-only redacted configuration dump.
- `/statusline` opens a checkbox overlay for the items shown in the bottom
  status line; Space toggles, Enter saves to `tui.toml`, and Esc cancels.
  `/statusline model,context` sets an explicit list, `default` restores the
  defaults, and `off` hides the configured status items. `/title` uses the same
  picker for the terminal window title and supports the same inline arguments.
  Available items are `model`, `effort`, `permissions`, `context`, `session`,
  `workspace`, `goal`, `cost` and `state`; title updates are control-character
  sanitized and cleared when the TUI exits. The settings persist under `[ui]`
  as `status_line` and `terminal_title`.
- `/export [path]` writes Markdown only inside the canonical workspace and rejects
  symlink targets or path escapes.
- `/raw [on|off|status]` toggles copy-friendly plain-text transcript rendering;
  inline scrollback commits the settled cells in the selected mode.
- `/mention [path]` inserts an `@` file mention and refreshes workspace completion.
- `/features` lists the Core handshake features (`kl features [--json]`);
  `/debug-config` and `kl debug [--json]` expose redacted Core diagnostics;
  `/daemon` shows `server.info`
  status and, for local named-pipe/unix-socket daemons, offers confirmed
  restart/stop actions. The same lifecycle is available from
  `kl daemon status|start|stop|restart`; `/warnings` merges live `kl.doctor`
  checks with a bounded retained-warning store (`r` refreshes, `d`
  dismisses only retained items); `/rollout` prints the persisted rollout path.
- `/ps` opens the current session's background-process overlay from
  `process.list`, showing status, command, PID, workspace, exit code, PTY mode
  and truncation; `r` refreshes and Enter opens a live terminal pane. The pane
  loads recent output with `process.read` `tail`, applies `process.event`
  output/status notifications, catches cursor gaps with `process.read`, accepts
  input, resizes the PTY on terminal resize or Ctrl+R, stops with Ctrl+T and
  scrolls by keyboard or mouse. Events received while loading or catching up
  are buffered; reconnect and daemon restart re-sync with a fresh tail. The
  pane is a vt100 screen emulator with bounded scrollback, cursor/erase/SGR
  colors and attributes, alternate-screen support, wide cells, and responsive
  resize. Keys and bracketed paste are forwarded immediately to the PTY
  (including arrows, Home/End, PageUp/PageDown, Delete/Insert, function keys,
  Ctrl combinations and application-cursor mode); Shift+arrows/Home/End/PageUp/
  PageDown scroll history and the mouse wheel works on the pane. Esc is sent to
  the running program, `Ctrl+]` returns to the process list, `Ctrl+R` resizes,
  and `Ctrl+T` stops the process. `/stop` calls `process.clean` for the current session and
  reports stopped and removed counts. Core keeps the shared registry in
  `~/.kl/processes.json` and marks entries that were running across a Core
  restart as `lost`; the model `job` tool uses the same process table.
- `/copy` opens a picker for the whole last response, fenced code blocks and
  blockquotes; in the transcript pager, `m` marks a source block and `y` copies
  its original Markdown (or the current line selection).
- `/worktree` lists managed detached worktrees under `.kl/worktrees`; from the
  overlay press `n` to create, `d` to remove after confirmation, `Enter` to
  inspect details, and `r` to refresh. The same Core `workspace.worktree`
  operation is available as `kl worktree list|create|remove --session <id>`
  (`remove` asks first unless `--yes` is supplied).
- Enter while a turn is running steers it; `Tab` persists the draft in the Core
  prompt queue instead. `/queue` shows queued prompts, and Shift+Left/Alt+Up
  edits the latest queued prompt before returning it with Shift+Right/Alt+Down.
  Queued work survives reconnect, session switches and Core restarts; the next
  turn starts through `queue.run_next`. The same queue is available through
  `kl queue <session> [list|add <prompt>|remove <id>|run|steer <prompt>]`.
- `/skills` lists skills with enabled checkboxes; `t` toggles a skill through
  Core `skill.set_enabled`, persisting to `~/.kl/skills.toml`. Disabled skills
  remain inspectable with Enter but are hidden from the model and skill tool.
  `extra_roots` in `skills.toml` adds trusted skill directories.
- `/plan` switches to the read-only `plan` agent preset; `/plan <task>` starts the
  task immediately when idle or persists it in the queue while a turn is active.
  Plan mode rejects `update_plan` and streams standalone `<proposed_plan>`
  blocks as copyable/exportable `Proposed Plan` Markdown Items; normal build
  turns render checklist updates as copyable/exportable `Plan` Items.
- `/recap` calls Core `session.recap`, which asks the current session model to
  summarize the visible history without mutating it, and opens the result in the
  scrollable transcript pager.
- `/context` calls `session.context` and opens an overlay with the active
  window, full-history message counts, effective context budget, used/remaining
  tokens and traced context sources; `r` refreshes the data.
- `/new-context` confirms `session.new_context`, starting a fresh model context
  window while preserving the persisted transcript and TUI history; an active
  turn rejects the reset.
- `/hooks` lists configured lifecycle hooks through Core `hook.list`, showing
  event, index and command; `r` refreshes the overlay.
- `/mcp` calls `mcp.inspect` and browses configured servers, tools, resources,
  resource templates, prompts and active resource subscriptions with their
  connection/capability state. Enter shows item details, `s` toggles
  `mcp.resource.subscribe` / `mcp.resource.unsubscribe` on a resource or
  subscription row, and `r` calls `mcp.reload` to re-read `mcp.toml` and
  reconnect stdio or Streamable HTTP servers without restarting Core, using the
  current session workspace when available. Live `mcp.event` notifications
  refresh catalog changes and annotate the open overlay. The same operations
  are available through `kl mcp list|inspect|reload|read|prompt|subscribe|
  unsubscribe|watch`.
- `/agents` opens the Agent Command Center backed by Core `session.list`
  (including hidden sessions when requested), `session.pin`, `session.hide`
  and `session.stop`. Sessions are grouped under Pinned/Archived plus
  Workspace, Status, Kind or Model (Ctrl+G cycles grouping), with Tab/Shift+Tab
  status filtering, `/` or F3 search, `v` show hidden, and parent/child markers
  `↳ [subagent]` / `↳ [side]`. Enter or `o` resumes, `n` creates a task, `w`
  creates a worktree task, `f` forks, `r` renames, `x` stops, `a` archives or
  restores, `d` deletes after confirmation, `h` hides/shows, `p` pins/unpins,
  `?` toggles help, and Shift+Up/Down or mouse hover/click moves selection.
  `/presets` remains the agent-preset picker. CLI parity is available through
  `kl agents [list|presets|pin|hide|stop|rename|fork|archive|unarchive|delete]`
  with `--hidden` and `--json`; TTY `kl agents` opens the same center.
- `/subagent <prompt>` starts a persistent read-only child session. `/subagents`
  lists this session's children with status, message count and last activity;
  Enter switches to the selected child session, `m` sends a continuation or
  steer message, `x` interrupts, `c` closes after confirmation and `r`
  refreshes. The same lifecycle is available through
  `kl subagent list|spawn|show|message|wait|interrupt|close|resume`.
- `/side [prompt]` starts or reuses a persistent side conversation for quick,
  isolated questions; `/btw <question>` is the inline alias that always starts
  a fresh side conversation. Inside a side chat, Ctrl+C or `/side` returns to
  the parent without discarding it, `Ctrl+/` toggles side/parent, `/side close`
  confirms and deletes the idle side session, and session-mutating commands
  such as `/rename` are blocked. The side prompt policy marks inherited history
  as reference-only, clears the parent Goal and disables subagents. CLI parity
  is available through `kl side list|start|close`.
- `/search [query]` opens the cross-session conversation search overlay backed
  by Core `session.search`. Type a query and press Enter to run it, use Up/Down
  or PageUp/PageDown (and the mouse wheel) to choose a hit, and Enter to switch
  to that session. `/` edits the query, `r` reruns, `w` toggles the current
  workspace filter, `a` toggles archived sessions, and scrolling near the end
  loads the next page. Persisted session content is served from an automatically
  rebuilt `~/.kl/session_search_index.json`; matching text is marked with
  `[...]` in each snippet.
  CLI `kl search <query> [--session <id>] [--workspace <path>] [--archived]`
  calls the same Core method.
- `/goal` opens the persisted Goal panel (`edit`, `pause`/`resume`, `clear`) and
  confirms before replacing an unfinished objective; when the selected model
  advertises `persistent` in `reasoning_efforts`, bare `/goal` enables
  Persistent mode like Codex. `/goal <objective>`, `/goal edit`, `/goal clear`,
  `/goal pause`, `/goal resume` and `/goal complete` call Core
  `session.goal.*`, and `goal.updated` events refresh the footer indicator.
- `/persistent` toggles Persistent mode only when the current model advertises
  it, remembers the previous effort, and restores it when disabled. Core injects
  `<persistent_mode>` instructions and OpenAI Chat/Responses send the wire value
  `disabled`; catalog-level persistent time budgets are not implemented.
- `/diff [base]` calls Core `workspace.diff` and opens the result in the pager,
  including untracked files; `/cd [path]` persists the session workspace through
  `session.cd` and refreshes the file index.
- `/archive` and `/delete` require a keyboard/mouse confirmation modal. Delete
  opens a replacement session before deleting the old one.

## Motion and upstream tracking

Animation frames are demand-driven. Loading advances every 100 ms, shimmer
has a 2 second sweep, and the empty-state KL mark replays at 50 ms with the
Codex timing contract. Redraws are capped at 120 FPS. `animations = false`
keeps the KL mark at its static settled pose and disables replay frames.

The verified Codex reference and timing contract live in
`tui/parity/codex-main.json`. Run the local check with:

```powershell
node scripts/codex-tui-sync.mjs --report tmp-npm/codex-parity-report.json
```

The scheduled `.github/workflows/codex-tui-upstream.yml` job tracks Codex
`main` and opens or updates one issue when the reference commit or motion
contract drifts.
