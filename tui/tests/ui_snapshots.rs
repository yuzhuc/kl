use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use kl_tui::app::{
    AgentCenterGrouping, AgentCenterStatusFilter, AppAction, AppEvent, AppState, ApprovalModal,
    ArchiveFilter, ChatItem, ChatItemKind, Modal, Overlay, OverlayItem, OverlayKind,
    PendingAttachment, RpcTag, SessionPicker, SessionPickerFocus, SessionPickerMode,
    SessionSearchState, TerminalPane, TranscriptCopyBlock, TranscriptSelection,
    TranscriptSelectionUnit,
};
use kl_tui::attachments::{GraphicsProtocol, ImagePreview};
use kl_tui::motion::{FrameRequester, MotionMode};
use kl_tui::protocol::{
    ProcessInfo, ProcessStatus, SessionSort,
    exec::{PlanItemArg, StepStatus, UpdatePlanArgs},
};
use kl_tui::session::SessionSnapshot;
use kl_tui::terminal::{ColorDepth, TerminalProfile};
use kl_tui::theme;
use kl_tui::ui::{FrameContext, Presentation};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde_json::{Value, json};
use std::path::PathBuf;

fn raw_state() -> AppState {
    let snapshot = SessionSnapshot {
        session_id: "session-1".to_owned(),
        workspace: "D:\\project".to_owned(),
        provider: "scripted".to_owned(),
        model: "scripted".to_owned(),
        message_count: 0,
        turn_state: "idle".to_owned(),
        name: Some("Parity".to_owned()),
        kind: kl_tui::protocol::SessionKind::Main,
        parent_session_id: None,
    };
    AppState::new(
        snapshot,
        true,
        true,
        theme::builtin("codex").unwrap(),
        vec!["src/main.rs".to_owned()],
        Vec::new(),
        false,
        false,
    )
}

fn state() -> AppState {
    let state = raw_state();
    state.finish_startup();
    state
}

fn startup_state() -> AppState {
    raw_state()
}
fn profile() -> TerminalProfile {
    TerminalProfile {
        color_depth: ColorDepth::TrueColor,
        unicode: true,
        mouse: true,
        focus: true,
        keyboard_enhancement: true,
    }
}

fn render_snapshot(name: &str, state: &AppState, width: u16, height: u16) -> String {
    render_snapshot_with_presentation(name, state, width, height).0
}

fn render_snapshot_with_presentation(
    name: &str,
    state: &AppState,
    width: u16,
    height: u16,
) -> (String, Presentation) {
    let requester = FrameRequester::new();
    let terminal_profile = profile();
    let ctx = FrameContext {
        elapsed: std::time::Duration::ZERO,
        mode: MotionMode::Reduced,
        requester: &requester,
        profile: &terminal_profile,
        focused: true,
    };
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut presentation = None;
    terminal
        .draw(|frame| {
            presentation = Some(kl_tui::ui::render::render(frame, state, &ctx));
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let mut frame_text = String::new();
    let mut hash = 0xcbf29ce484222325u64;
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            let cell = &buffer[(x, y)];
            frame_text.push_str(cell.symbol());
            for byte in cell.symbol().as_bytes() {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x100000001b3);
            }
            for byte in format!("{:?}|{:?}|{}", cell.fg, cell.bg, cell.modifier.bits()).as_bytes() {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        frame_text.push('\n');
    }
    (
        format!(
            "scenario: {name}\nsize: {width}x{height}\nstyle_fnv64: {hash:016x}\nframe:\n{frame_text}"
        ),
        presentation.expect("renderer did not produce a presentation"),
    )
}

fn assert_snapshot(name: &str, actual: String) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("snapshots")
        .join(format!("{name}.snap"));
    if std::env::var_os("UPDATE_TUI_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "missing snapshot {}: {error}; run UPDATE_TUI_SNAPSHOTS=1 cargo test -p kl-tui --test ui_snapshots",
            path.display()
        )
    });
    assert_eq!(expected, actual, "snapshot changed: {}", path.display());
}

#[test]
fn startup_page_matches_reduced_motion_snapshot() {
    let state = startup_state();
    assert_snapshot("startup_80x24", render_snapshot("startup", &state, 80, 24));
}
#[test]
fn empty_chat_matches_reduced_motion_snapshot() {
    let state = state();
    assert_snapshot("empty_80x24", render_snapshot("empty", &state, 80, 24));
}

#[test]
fn streaming_chat_matches_reduced_motion_snapshot() {
    let mut state = state();
    state.composer.set_text("draft prompt");
    state.items.push(ChatItem {
        kind: ChatItemKind::Assistant("hello from KL".to_owned()),
    });
    assert_snapshot("chat_80x24", render_snapshot("chat", &state, 80, 24));
}

#[test]
fn plan_update_matches_reduced_motion_snapshot() {
    let mut state = state();
    state.items.push(ChatItem {
        kind: ChatItemKind::Plan(UpdatePlanArgs {
            explanation: Some("Track the migration without losing transcript context".to_owned()),
            plan: vec![
                PlanItemArg {
                    step: "Wire protocol events and session items".to_owned(),
                    status: StepStatus::Completed,
                },
                PlanItemArg {
                    step: "Render plan steps in the TUI transcript".to_owned(),
                    status: StepStatus::InProgress,
                },
                PlanItemArg {
                    step: "Verify replay, attach and export paths".to_owned(),
                    status: StepStatus::Pending,
                },
            ],
        }),
    });
    assert_snapshot(
        "plan_update_80x24",
        render_snapshot("plan_update", &state, 80, 24),
    );
}

#[test]
fn proposed_plan_matches_reduced_motion_snapshot() {
    let mut state = state();
    state.items.push(ChatItem {
        kind: ChatItemKind::ProposedPlan(
            "# Final plan\n\n- first step\n- second step\n".to_owned(),
        ),
    });
    assert_snapshot(
        "proposed_plan_80x24",
        render_snapshot("proposed_plan", &state, 80, 24),
    );
}

#[test]
fn side_conversation_matches_reduced_motion_snapshot() {
    let mut state = state();
    state.snapshot.session_id = "side-1".to_owned();
    state.snapshot.kind = kl_tui::protocol::SessionKind::Side;
    state.snapshot.parent_session_id = Some("parent-1".to_owned());
    state.items.push(ChatItem {
        kind: ChatItemKind::Info(
            "switched to session side-1 (D:\\project) · side conversation · Ctrl+C returns to parent"
                .to_owned(),
        ),
    });
    assert_snapshot("side_80x24", render_snapshot("side", &state, 80, 24));
}

#[test]
fn selection_view_matches_reduced_motion_snapshot() {
    let mut state = state();
    state.overlay = Some(Overlay {
        kind: OverlayKind::Sessions,
        title: "Sessions".to_owned(),
        items: vec![
            OverlayItem {
                label: "alpha".to_owned(),
                detail: "D:\\alpha".to_owned(),
                data: json!({"session_id": "a"}),
            },
            OverlayItem {
                label: "beta".to_owned(),
                detail: "D:\\beta".to_owned(),
                data: json!({"session_id": "b"}),
            },
        ],
        selected: 1,
        scroll: 0,
        detail: Some("Second session details".to_owned()),
        loading: false,
        footer: String::new(),
        filter: String::new(),
        filter_cursor: 0,
        transcript: None,
        picker: None,
        next_cursor: None,
        loading_more: false,
        terminal: None,
        search: None,
    });
    assert_snapshot(
        "sessions_96x24",
        render_snapshot("sessions", &state, 96, 24),
    );
}

#[test]
fn agent_center_matches_reduced_motion_snapshot() {
    let mut state = state();
    state.composer.set_text("/agents");
    let actions = state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    ))));
    let request_id = match actions.as_slice() {
        [AppAction::LoadSessionList { request_id, .. }] => *request_id,
        other => panic!("expected agent center list request, got {other:?}"),
    };
    state.handle(AppEvent::RpcResult {
        tag: RpcTag::SessionList {
            request_id,
            append: false,
        },
        result: Ok(json!({
            "sessions": [
                {
                    "session_id": "session-alpha",
                    "workspace": "D:\\project",
                    "provider": "scripted",
                    "model": "scripted",
                    "name": "Ship agent center",
                    "created_at": "2026-01-01T00:00:00Z",
                    "updated_at": "2026-01-03T00:00:00Z",
                    "message_count": 12,
                    "turn_state": "idle",
                    "status": "ready",
                    "reasoning_effort": "medium",
                    "archived": false,
                    "pinned": true
                },
                {
                    "session_id": "child-alpha",
                    "parent_session_id": "session-alpha",
                    "workspace": "D:\\project",
                    "provider": "scripted",
                    "model": "scripted",
                    "name": "Review tests",
                    "created_at": "2026-01-02T00:00:00Z",
                    "updated_at": "2026-01-02T01:00:00Z",
                    "message_count": 4,
                    "turn_state": "waiting_approval",
                    "status": "waiting_approval",
                    "kind": "subagent",
                    "reasoning_effort": "medium",
                    "archived": false
                }
            ]
        })),
    });
    assert_snapshot(
        "agent_center_96x24",
        render_snapshot("agent_center", &state, 96, 24),
    );
}

#[test]
fn statusline_configurator_matches_reduced_motion_snapshot() {
    let mut state = state();
    state.composer.set_text("/statusline");
    let actions = state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::NONE,
    ))));
    assert!(actions.is_empty());
    state.overlay.as_mut().unwrap().selected = 3;
    assert_snapshot(
        "statusline_96x24",
        render_snapshot("statusline", &state, 96, 24),
    );
}

#[test]
fn approval_modal_matches_reduced_motion_snapshot() {
    let mut state = state();
    state.modals.push_back(Modal::Approval(ApprovalModal {
        approval_id: "approval-1".to_owned(),
        turn_id: "turn-1".to_owned(),
        call_id: "call-1".to_owned(),
        name: "shell".to_owned(),
        action: "run tests".to_owned(),
        resource: "cargo test".to_owned(),
        resources: vec!["cargo test".to_owned()],
        reason: "verify the patch".to_owned(),
        args: "cargo test --workspace".to_owned(),
        proposed_execpolicy_amendment: None,
        selected: 1,
        fullscreen: false,
        detail_scroll: 0,
    }));
    assert_snapshot(
        "approval_90x28",
        render_snapshot("approval", &state, 90, 28),
    );
}

const ALL_OVERLAYS: [(&str, OverlayKind); 35] = [
    ("help", OverlayKind::Help),
    ("keymap", OverlayKind::Keymap),
    ("sessions", OverlayKind::Sessions),
    ("agent_center", OverlayKind::AgentCenter),
    ("models", OverlayKind::Models),
    ("providers", OverlayKind::Providers),
    ("permissions", OverlayKind::Permissions),
    ("memory", OverlayKind::Memory),
    ("skills", OverlayKind::Skills),
    ("plugins", OverlayKind::Plugins),
    ("mcp", OverlayKind::Mcp),
    ("agents", OverlayKind::Agents),
    ("subagents", OverlayKind::Subagents),
    ("hooks", OverlayKind::Hooks),
    ("review", OverlayKind::Review),
    ("audit", OverlayKind::Audit),
    ("config", OverlayKind::Config),
    ("status", OverlayKind::Status),
    ("context", OverlayKind::Context),
    ("features", OverlayKind::Features),
    ("daemon", OverlayKind::Daemon),
    ("warnings", OverlayKind::Warnings),
    ("worktree", OverlayKind::Worktree),
    ("diff", OverlayKind::Diff),
    ("transcript", OverlayKind::Transcript),
    ("history", OverlayKind::History),
    ("copy", OverlayKind::Copy),
    ("recap", OverlayKind::Recap),
    ("goal", OverlayKind::Goal),
    ("ps", OverlayKind::Ps),
    ("terminal", OverlayKind::Terminal),
    ("session_search", OverlayKind::SessionSearch),
    ("statusline", OverlayKind::StatusLine),
    ("terminal_title", OverlayKind::TerminalTitle),
    ("tui_mode", OverlayKind::TuiMode),
];

fn overlay_item(label: &str, detail: &str, data: Value) -> OverlayItem {
    OverlayItem {
        label: label.to_owned(),
        detail: detail.to_owned(),
        data,
    }
}

fn sample_overlay_items(kind: OverlayKind) -> Vec<OverlayItem> {
    match kind {
        OverlayKind::Help => Vec::new(),
        OverlayKind::Keymap => vec![
            overlay_item("Enter", "send / steer / confirm", json!({})),
            overlay_item("Ctrl+X [", "select transcript", json!({})),
            overlay_item("Ctrl+O", "copy last response", json!({})),
        ],
        OverlayKind::Sessions => vec![
            overlay_item(
                "Ship release notes",
                "D:\\project · 12 messages · updated now",
                json!({"session_id": "session-alpha"}),
            ),
            overlay_item(
                "Fix parser regression",
                "D:\\project · 4 messages · updated yesterday",
                json!({"session_id": "session-beta"}),
            ),
        ],
        OverlayKind::AgentCenter => vec![
            overlay_item(
                "Ship release notes",
                "ready · D:\\project · scripted/scripted",
                json!({"session_id": "session-alpha"}),
            ),
            overlay_item(
                "↳ [subagent] Review tests",
                "needs you · waiting approval",
                json!({"session_id": "child-alpha"}),
            ),
        ],
        OverlayKind::Models => vec![
            overlay_item(
                "gpt-5.2-codex",
                "openai · 272K context · tools, vision, reasoning",
                json!({"provider": "openai", "model": "gpt-5.2-codex"}),
            ),
            overlay_item(
                "claude-sonnet",
                "anthropic · 200K context · tools, reasoning",
                json!({"provider": "anthropic", "model": "claude-sonnet"}),
            ),
        ],
        OverlayKind::Providers => vec![
            overlay_item(
                "openai",
                "configured · 3 models · key set",
                json!({"provider": "openai", "configured": true}),
            ),
            overlay_item(
                "anthropic",
                "configured · 1 model · key set",
                json!({"provider": "anthropic", "configured": true}),
            ),
        ],
        OverlayKind::Permissions => ["ask", "accept_edits", "auto", "read_only"]
            .into_iter()
            .map(|mode| {
                overlay_item(
                    mode,
                    "approval mode for subsequent turns",
                    json!({"mode": mode}),
                )
            })
            .collect(),
        OverlayKind::Memory => vec![
            overlay_item("project", "3 entries · workspace-scoped", json!({})),
            overlay_item("global", "8 entries · user-scoped", json!({})),
        ],
        OverlayKind::Skills => vec![
            overlay_item(
                "rust-review",
                "Review Rust changes for correctness and regressions",
                json!({"enabled": true}),
            ),
            overlay_item(
                "release-notes",
                "Draft concise release notes from the diff",
                json!({"enabled": false}),
            ),
        ],
        OverlayKind::Plugins => vec![
            overlay_item(
                "formatter",
                "0.2.0 · local · tools, hooks",
                json!({"enabled": true}),
            ),
            overlay_item("legacy-lint", "0.1.0 · disabled", json!({"enabled": false})),
        ],
        OverlayKind::Mcp => vec![
            overlay_item(
                "docs · connected",
                "stdio · 4 tools · 2 resources · 1 prompt",
                json!({"server": "docs"}),
            ),
            overlay_item(
                "repo · connected",
                "streamable-http · 7 tools · 3 resources",
                json!({"server": "repo"}),
            ),
        ],
        OverlayKind::Agents => vec![
            overlay_item(
                "default",
                "general coding agent",
                json!({"preset": "default"}),
            ),
            overlay_item(
                "plan",
                "read-only planning and analysis",
                json!({"preset": "plan"}),
            ),
            overlay_item("review", "focused diff review", json!({"preset": "review"})),
        ],
        OverlayKind::Subagents => vec![
            overlay_item(
                "Review parser tests",
                "running · 6 messages · updated now",
                json!({"session_id": "child-1"}),
            ),
            overlay_item(
                "Audit migration plan",
                "completed · 11 messages · updated 2m ago",
                json!({"session_id": "child-2"}),
            ),
        ],
        OverlayKind::Hooks => vec![
            overlay_item(
                "pre_tool_use",
                "cargo fmt check · 10s timeout",
                json!({"event": "pre_tool_use"}),
            ),
            overlay_item(
                "post_tool_use",
                "audit wrapper · enabled",
                json!({"event": "post_tool_use"}),
            ),
        ],
        OverlayKind::Review => vec![
            overlay_item(
                "high · parser.rs:42",
                "Potential panic on truncated UTF-8 input",
                json!({"severity": "high"}),
            ),
            overlay_item(
                "medium · render.rs:118",
                "Overlay state is not restored after resize",
                json!({"severity": "medium"}),
            ),
        ],
        OverlayKind::Audit => vec![
            overlay_item(
                "14:32:08 · shell",
                "allowed · cargo test -p kl-tui",
                json!({"decision": "allowed"}),
            ),
            overlay_item(
                "14:31:52 · apply_patch",
                "allowed · 3 resources",
                json!({"decision": "allowed"}),
            ),
        ],
        OverlayKind::Config => vec![
            overlay_item(
                "output verbosity",
                "detailed",
                json!({"key": "output_verbosity"}),
            ),
            overlay_item(
                "reasoning summary",
                "auto",
                json!({"key": "reasoning_summary"}),
            ),
        ],
        OverlayKind::Status => vec![
            overlay_item("session", "session-alpha · 12 messages", json!({})),
            overlay_item("model", "openai/gpt-5.2-codex · medium", json!({})),
            overlay_item("context", "18,240 / 272,000 tokens", json!({})),
        ],
        OverlayKind::Context => vec![
            overlay_item(
                "system instructions",
                "2,400 tokens · built-in",
                json!({"kind": "system"}),
            ),
            overlay_item(
                "project instructions",
                "1,120 tokens · AGENTS.md",
                json!({"kind": "project"}),
            ),
            overlay_item(
                "skills",
                "860 tokens · 2 enabled",
                json!({"kind": "skills"}),
            ),
        ],
        OverlayKind::Features => vec![
            overlay_item(
                "attachments",
                "Core supports session attachments",
                json!({}),
            ),
            overlay_item(
                "permissions",
                "Core supports permission requests",
                json!({}),
            ),
            overlay_item(
                "processes",
                "Core supports managed background processes",
                json!({}),
            ),
        ],
        OverlayKind::Daemon => vec![
            overlay_item("status", "connected · stdio child", json!({})),
            overlay_item("server", "kl-core 0.1.0 · protocol v1", json!({})),
            overlay_item("workspace", "D:\\project", json!({})),
        ],
        OverlayKind::Warnings => vec![
            overlay_item(
                "doctor · provider",
                "No credential configured for anthropic",
                json!({"source": "doctor"}),
            ),
            overlay_item(
                "runtime · mcp",
                "Server repo disconnected after timeout",
                json!({"source": "runtime"}),
            ),
        ],
        OverlayKind::Worktree => vec![
            overlay_item(
                "parser-fix",
                "D:\\project\\.kl\\worktrees\\parser-fix",
                json!({"name": "parser-fix"}),
            ),
            overlay_item(
                "review-ui",
                "D:\\project\\.kl\\worktrees\\review-ui",
                json!({"name": "review-ui"}),
            ),
        ],
        OverlayKind::Diff => Vec::new(),
        OverlayKind::Transcript => Vec::new(),
        OverlayKind::Recap => Vec::new(),
        OverlayKind::History => vec![
            overlay_item(
                "inspect the failing parser test",
                "session-alpha · 14:30",
                json!({"session_id": "session-alpha"}),
            ),
            overlay_item(
                "review the overlay snapshots",
                "session-beta · yesterday",
                json!({"session_id": "session-beta"}),
            ),
        ],
        OverlayKind::Copy => vec![
            overlay_item("last response", "2,418 bytes of Markdown", json!({})),
            overlay_item("rust code block", "42 lines · src/main.rs", json!({})),
            overlay_item("blockquote", "3 lines", json!({})),
        ],
        OverlayKind::Goal => vec![
            overlay_item(
                "resume",
                "Continue the active goal",
                json!({"action": "resume"}),
            ),
            overlay_item(
                "edit",
                "Change objective or token budget",
                json!({"action": "edit"}),
            ),
            overlay_item(
                "clear",
                "Remove the active goal",
                json!({"action": "clear"}),
            ),
        ],
        OverlayKind::Ps => vec![
            overlay_item(
                "proc-1 · running",
                "cargo test --workspace · PID 1420 · PTY",
                json!({"process_id": "proc-1"}),
            ),
            overlay_item(
                "proc-2 · exited (0)",
                "git status --short · PID 1392",
                json!({"process_id": "proc-2"}),
            ),
        ],
        OverlayKind::Terminal => Vec::new(),
        OverlayKind::SessionSearch => vec![
            overlay_item(
                "Ship release notes",
                "…the [release] pipeline should stay reproducible…",
                json!({"session_id": "session-alpha"}),
            ),
            overlay_item(
                "Fix parser regression",
                "…add a regression test for [release] builds…",
                json!({"session_id": "session-beta"}),
            ),
        ],
        OverlayKind::StatusLine => ["model", "context", "goal", "state"]
            .into_iter()
            .map(|item| {
                overlay_item(
                    item,
                    "shown in the bottom status line",
                    json!({"enabled": matches!(item, "model" | "context" | "state")}),
                )
            })
            .collect(),
        OverlayKind::TerminalTitle => ["session", "workspace", "state"]
            .into_iter()
            .map(|item| {
                overlay_item(
                    item,
                    "shown in the terminal title",
                    json!({"enabled": true}),
                )
            })
            .collect(),
        OverlayKind::TuiMode => vec![
            overlay_item(
                "Scrollback",
                "Native terminal copy, paste and scrollback",
                json!({"fullscreen": false, "current": false}),
            ),
            overlay_item(
                "Fullscreen",
                "Scroll within KL's fullscreen view",
                json!({"fullscreen": true, "current": true}),
            ),
        ],
    }
}

fn sample_picker(mode: SessionPickerMode) -> SessionPicker {
    SessionPicker {
        mode,
        focus: SessionPickerFocus::List,
        sort: SessionSort::Updated,
        archive: ArchiveFilter::Active,
        workspace_only: false,
        grouping: AgentCenterGrouping::Workspace,
        status_filter: AgentCenterStatusFilter::All,
        include_hidden: false,
        show_help: false,
        all: Vec::new(),
        next_cursor: None,
        loading_more: false,
        request_id: 7,
        confirm_delete: None,
        status: None,
        preview_loading: false,
    }
}

fn sample_pager(kind: OverlayKind) -> TranscriptSelection {
    let lines = match kind {
        OverlayKind::Diff => vec![
            "diff --git a/tui/src/ui/render.rs b/tui/src/ui/render.rs",
            "index 4c6f1a2..e9a90b1 100644",
            "--- a/tui/src/ui/render.rs",
            "+++ b/tui/src/ui/render.rs",
            "@@ -1240,6 +1240,9 @@ fn render_pager(",
            "     let body = render_pager_body(area, transcript);",
            "+    render_scrollbar(frame, body, total, scroll, theme);",
            "+    render_find_bar(frame, area, transcript);",
            "+    render_footer(frame, area, overlay);",
            "     hit.add(body, HitTarget::Pager);",
        ],
        OverlayKind::Recap => vec![
            "Session recap",
            "",
            "Implemented all overlay snapshot fixtures and preserved reduced motion.",
            "Remaining follow-up: real terminal image protocol rendering.",
            "",
            "Tests: cargo test -p kl-tui --test ui_snapshots",
        ],
        _ => vec![
            "> Review the codex migration status",
            "I compared the CLI, Core and TUI surfaces.",
            "",
            "1. Overlay rendering now has a full regression baseline.",
            "2. Transcript paging keeps selection, scroll and Find state.",
            "3. Terminal images remain the next media integration batch.",
            "",
            "Edited tui/src/ui/render.rs and tui/tests/ui_snapshots.rs",
        ],
    };
    TranscriptSelection {
        lines: lines.into_iter().map(str::to_owned).collect(),
        scroll: 0,
        cursor: 4,
        cursor_column: 0,
        preferred_column: None,
        anchor: None,
        selection_unit: TranscriptSelectionUnit::Character,
        last_click: None,
        find_input: false,
        find_query: "overlay".to_owned(),
        matches: vec![3],
        match_index: 0,
        prompt_lines: vec![(0, 1)],
        blocks: vec![TranscriptCopyBlock {
            start_line: 0,
            end_line: 4,
            label: "last response".to_owned(),
            text: "> Review the codex migration status".to_owned(),
        }],
        marked_block: None,
        session_id: "session-1".to_owned(),
        allow_rewind: kind != OverlayKind::Diff,
        detailed: kind == OverlayKind::Transcript,
    }
}

fn overlay_fixture(kind: OverlayKind) -> AppState {
    let mut state = state();
    let mut overlay = Overlay {
        kind,
        title: kind.title().to_owned(),
        items: sample_overlay_items(kind),
        selected: 1,
        scroll: 0,
        detail: None,
        loading: false,
        footer: String::new(),
        filter: String::new(),
        filter_cursor: 0,
        transcript: None,
        picker: None,
        next_cursor: None,
        loading_more: false,
        terminal: None,
        search: None,
    };
    if overlay.items.len() < 2 {
        overlay.selected = 0;
    }
    match kind {
        OverlayKind::Help => {
            overlay.detail = Some(
                "LLM coding agent in the terminal\n\nEnter send/steer\nCtrl+O copy\nCtrl+T transcript\nF3 find\nEsc close"
                    .to_owned(),
            );
        }
        OverlayKind::Keymap => {
            overlay.detail = Some(
                "Ctrl+X [  select transcript\nCtrl+X a  agents\nCtrl+X c  main composer".to_owned(),
            );
        }
        OverlayKind::Sessions => {
            overlay.title = "Sessions".to_owned();
            overlay.picker = Some(sample_picker(SessionPickerMode::Resume));
        }
        OverlayKind::AgentCenter => {
            overlay.title = "Agent command center".to_owned();
            overlay.picker = Some(sample_picker(SessionPickerMode::AgentCenter));
        }
        OverlayKind::Permissions => {
            overlay.selected = 0;
            overlay.detail = Some(
                "ask  prompt before commands and writes\naccept_edits  auto-allow file edits\nauto  allow sandboxed commands\nread_only  deny commands and writes"
                    .to_owned(),
            );
        }
        OverlayKind::Memory => {
            overlay.detail =
                Some("project: prefer failing tests first\nglobal: keep commits small".to_owned());
        }
        OverlayKind::Mcp => {
            overlay.detail = Some(
                "docs exposes search_docs and fetch_page.\nrepo exposes git_status and read_pr."
                    .to_owned(),
            );
        }
        OverlayKind::Review => {
            overlay.detail = Some("parser.rs:42\nPotential panic when slicing at a non-UTF-8 boundary.\nUse char_indices or a checked boundary helper.".to_owned());
        }
        OverlayKind::Audit => {
            overlay.detail = Some("request 9b2c\nmethod tool.call\ntool shell\nresources [\"cargo test -p kl-tui\"]\ndecision allow".to_owned());
        }
        OverlayKind::Diff | OverlayKind::Transcript | OverlayKind::Recap => {
            overlay.transcript = Some(sample_pager(kind));
        }
        OverlayKind::History => {
            overlay.filter = "overlay".to_owned();
            overlay.filter_cursor = overlay.filter.len();
        }
        OverlayKind::Terminal => {
            let mut pane = TerminalPane::new(ProcessInfo {
                id: "proc-1".to_owned(),
                session_id: "session-1".to_owned(),
                command: "cargo test -p kl-tui".to_owned(),
                workspace: "D:\\project".to_owned(),
                pid: Some(1420),
                status: ProcessStatus::Running,
                exit_code: None,
                pty: true,
                started_at_unix_ms: 1_767_225_600_000,
                output_truncated: false,
            });
            pane.append_output("running 262 tests\r\noverlay snapshots: ok\r\n$ ");
            pane.cursor = 28;
            overlay.terminal = Some(pane);
        }
        OverlayKind::SessionSearch => {
            overlay.filter = "release".to_owned();
            overlay.filter_cursor = overlay.filter.len();
            overlay.search = Some(SessionSearchState {
                request_id: 9,
                editing: false,
                workspace_only: false,
                archived_only: false,
                status: Some("2 matches".to_owned()),
            });
        }
        OverlayKind::Config => {
            overlay.detail = Some(
                "Values are persisted through agent.config.set.\nEnter cycles the selected field."
                    .to_owned(),
            );
        }
        OverlayKind::TuiMode => {
            overlay.detail = Some("Restart to apply. Launch overrides still apply.".to_owned());
        }
        _ => {}
    }
    state.overlay = Some(overlay);
    state
}

#[test]
fn every_overlay_matches_reduced_motion_snapshot() {
    for (name, kind) in ALL_OVERLAYS {
        let state = overlay_fixture(kind);
        let actual = render_snapshot(name, &state, 96, 24);
        assert!(
            actual.contains("KL  /"),
            "overlay {name} did not render its header:\n{actual}"
        );
        assert_snapshot(&format!("overlay_{name}_96x24"), actual);
    }
}

#[test]
fn image_attachment_reserves_rows_and_emits_graphics_placement() {
    let mut state = state();
    state.pending_attachments.push(PendingAttachment {
        temp_id: 7,
        name: "diagram.png".to_owned(),
        media_type: "image/png".to_owned(),
        kind: kl_tui::protocol::AttachmentKind::Image,
        byte_len: 4_096,
        attachment_id: None,
        uploading: false,
        preview: Some(ImagePreview {
            protocol: GraphicsProtocol::Kitty,
            columns: 6,
            rows: 3,
            image_id: 0x4b00_0007,
            payload: std::sync::Arc::from(&b"\x1b_Gtest\x1b\\"[..]),
        }),
    });
    state.pending_attachments.push(PendingAttachment {
        temp_id: 8,
        name: "chart.png".to_owned(),
        media_type: "image/png".to_owned(),
        kind: kl_tui::protocol::AttachmentKind::Image,
        byte_len: 2_048,
        attachment_id: None,
        uploading: false,
        preview: Some(ImagePreview {
            protocol: GraphicsProtocol::Kitty,
            columns: 6,
            rows: 3,
            image_id: 0x4b00_0008,
            payload: std::sync::Arc::from(&b"\x1b_Gtest2\x1b\\"[..]),
        }),
    });
    let (snapshot, presentation) =
        render_snapshot_with_presentation("image_preview", &state, 96, 24);
    assert_eq!(presentation.image_placements.len(), 2);
    let placement = &presentation.image_placements[0];
    let second = &presentation.image_placements[1];
    assert_eq!(placement.image_id, 0x4b00_0007);
    assert_eq!(second.image_id, 0x4b00_0008);
    assert_eq!(placement.protocol, GraphicsProtocol::Kitty);
    assert_eq!((placement.area.width, placement.area.height), (6, 3));
    assert_eq!(placement.area.y, second.area.y);
    assert_eq!(second.area.x, placement.area.x + placement.area.width + 1);
    assert!(placement.area.y < 24);
    assert_snapshot("composer_image_preview_96x24", snapshot);
}
