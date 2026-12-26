use crate::attachments::{
    self, ClipboardContent, GraphicsProtocol, ImagePreview, ImagePreviewCache,
};
use crate::protocol::exec::{StepStatus, UPDATE_PLAN_TOOL_NAME, UpdatePlanArgs, plan_item_id};
use crate::protocol::*;
use crate::session::SessionSnapshot;
use crate::theme::Theme;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::ui::transcript::TranscriptCache;

mod agent_center;
mod backtrack;
mod goal;
mod history_search;
mod input;
mod persistent;
mod projected_items;
mod queue;
mod session_picker;
mod session_search;
mod side;
mod startup;
mod subagents;
mod table;
mod terminal;

pub use session_search::SessionSearchState;
use startup::StartupState;
pub use terminal::TerminalPane;

use crate::config::{
    NotificationSettings, StatusLineItem, default_status_line, default_terminal_title,
};
use crate::keymap::{Action, KeyChord, KeyContext, RuntimeKeymap};
use crate::motion::MotionMode;
use crate::notify::{self, NotificationKind};
use crate::ui::HitMap;
use crate::ui::empty_state::EmptyStateAnimation;

const MAX_HISTORY: usize = 500;
const EFFORT_LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
const APPROVAL_CYCLE: [ApprovalMode; 4] = [
    ApprovalMode::Ask,
    ApprovalMode::AcceptEdits,
    ApprovalMode::Auto,
    ApprovalMode::ReadOnly,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayKind {
    Help,
    Keymap,
    Sessions,
    AgentCenter,
    Models,
    Providers,
    Permissions,
    Memory,
    Skills,
    Plugins,
    Mcp,
    Agents,
    Subagents,
    Hooks,
    Review,
    Audit,
    Config,
    Status,
    Context,
    Features,
    Daemon,
    Warnings,
    Worktree,
    Diff,
    Transcript,
    History,
    Copy,
    Recap,
    Goal,
    Ps,
    Terminal,
    SessionSearch,
    StatusLine,
    TerminalTitle,
    TuiMode,
}

impl OverlayKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Help => "Keyboard shortcuts",
            Self::Keymap => "Keyboard bindings",
            Self::Sessions => "Sessions",
            Self::AgentCenter => "Agent command center",
            Self::Models => "Models",
            Self::Providers => "Providers & auth",
            Self::Permissions => "Permissions",
            Self::Memory => "Memory",
            Self::Skills => "Skills",
            Self::Plugins => "Plugins",
            Self::Mcp => "MCP",
            Self::Agents => "Agent presets",
            Self::Subagents => "Subagents",
            Self::Hooks => "Lifecycle hooks",
            Self::Review => "Review",
            Self::Audit => "Audit",
            Self::Config => "Config",
            Self::Status => "Session status & cost",
            Self::Context => "Context window & sources",
            Self::Features => "Core features",
            Self::Daemon => "Daemon & Core",
            Self::Warnings => "Warnings & diagnostics",
            Self::Worktree => "Worktrees",
            Self::Diff => "Git diff",
            Self::Transcript => "Transcript",
            Self::History => "Input history",
            Self::Copy => "Copy to clipboard",
            Self::Recap => "Session recap",
            Self::Goal => "Session goal",
            Self::Ps => "Background processes",
            Self::Terminal => "Terminal",
            Self::SessionSearch => "Session search",
            Self::StatusLine => "Status line",
            Self::TerminalTitle => "Terminal title",
            Self::TuiMode => "TUI mode for next launch",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SurfaceTarget {
    StatusLine,
    TerminalTitle,
}

impl SurfaceTarget {
    fn kind(self) -> OverlayKind {
        match self {
            Self::StatusLine => OverlayKind::StatusLine,
            Self::TerminalTitle => OverlayKind::TerminalTitle,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayItem {
    pub label: String,
    pub detail: String,
    pub data: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptCopyBlock {
    pub start_line: usize,
    pub end_line: usize,
    pub label: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedWarning {
    pub source: String,
    pub message: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingNotification {
    pub priority: u8,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistorySearchStatus {
    Idle,
    Match,
    NoMatch,
}

#[derive(Clone, Debug)]
pub struct HistorySearchState {
    pub query: String,
    pub status: HistorySearchStatus,
    matches: Vec<usize>,
    match_index: Option<usize>,
    next_older: Option<usize>,
    seen: Vec<String>,
    saved_composer: Composer,
    saved_popup: Option<Popup>,
    saved_history_recall_index: Option<usize>,
    saved_history_recall_draft: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TranscriptPoint {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TranscriptSelectionUnit {
    #[default]
    Character,
    Word,
    Line,
    Table,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TranscriptSelection {
    pub lines: Vec<String>,
    pub scroll: usize,
    pub cursor: usize,
    pub cursor_column: usize,
    pub preferred_column: Option<usize>,
    pub anchor: Option<TranscriptPoint>,
    pub selection_unit: TranscriptSelectionUnit,
    pub last_click: Option<(Instant, u16, u16, u8)>,
    pub find_input: bool,
    pub find_query: String,
    pub matches: Vec<usize>,
    pub match_index: usize,
    pub prompt_lines: Vec<(usize, u64)>,
    pub blocks: Vec<TranscriptCopyBlock>,
    pub marked_block: Option<usize>,
    pub session_id: String,
    pub allow_rewind: bool,
    pub detailed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionPickerMode {
    #[default]
    Resume,
    Fork,
    AgentCenter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentCenterGrouping {
    #[default]
    Workspace,
    Status,
    Kind,
    Model,
}

impl AgentCenterGrouping {
    pub fn label(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Status => "status",
            Self::Kind => "kind",
            Self::Model => "model",
        }
    }

    pub fn cycle(self, delta: isize) -> Self {
        let values = [Self::Workspace, Self::Status, Self::Kind, Self::Model];
        let index = values.iter().position(|value| *value == self).unwrap_or(0);
        let next = if delta < 0 {
            (index + values.len() - 1) % values.len()
        } else {
            (index + 1) % values.len()
        };
        values[next]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentCenterStatusFilter {
    #[default]
    All,
    NeedsYou,
    Working,
    Ready,
    Inactive,
}

impl AgentCenterStatusFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::NeedsYou => "needs you",
            Self::Working => "working",
            Self::Ready => "ready",
            Self::Inactive => "inactive",
        }
    }

    pub fn cycle(self, delta: isize) -> Self {
        let values = [
            Self::All,
            Self::NeedsYou,
            Self::Working,
            Self::Ready,
            Self::Inactive,
        ];
        let index = values.iter().position(|value| *value == self).unwrap_or(0);
        let next = if delta < 0 {
            (index + values.len() - 1) % values.len()
        } else {
            (index + 1) % values.len()
        };
        values[next]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionPickerFocus {
    #[default]
    List,
    Search,
    Sort,
    Scope,
}

impl SessionPickerFocus {
    pub fn label(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Search => "search",
            Self::Sort => "sort",
            Self::Scope => "scope",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::List => Self::Search,
            Self::Search => Self::Sort,
            Self::Sort => Self::Scope,
            Self::Scope => Self::List,
        }
    }

    fn previous(self) -> Self {
        match self {
            Self::List => Self::Scope,
            Self::Search => Self::List,
            Self::Sort => Self::Search,
            Self::Scope => Self::Sort,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArchiveFilter {
    #[default]
    Active,
    Archived,
    All,
}

impl ArchiveFilter {
    fn cycle(self, delta: isize) -> Self {
        let values = [Self::Active, Self::Archived, Self::All];
        let index = values.iter().position(|value| *value == self).unwrap_or(0);
        let next = if delta < 0 {
            (index + values.len() - 1) % values.len()
        } else {
            (index + 1) % values.len()
        };
        values[next]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
            Self::All => "all",
        }
    }

    fn as_param(self) -> Option<bool> {
        match self {
            Self::Active => Some(false),
            Self::Archived => Some(true),
            Self::All => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionPicker {
    pub mode: SessionPickerMode,
    pub focus: SessionPickerFocus,
    pub sort: SessionSort,
    pub archive: ArchiveFilter,
    pub workspace_only: bool,
    pub grouping: AgentCenterGrouping,
    pub status_filter: AgentCenterStatusFilter,
    pub include_hidden: bool,
    pub show_help: bool,
    pub all: Vec<SessionInfo>,
    pub next_cursor: Option<usize>,
    pub loading_more: bool,
    pub request_id: u64,
    pub confirm_delete: Option<String>,
    pub status: Option<String>,
    pub preview_loading: bool,
}

impl SessionPicker {
    pub(super) fn new(mode: SessionPickerMode) -> Self {
        Self {
            mode,
            focus: SessionPickerFocus::List,
            sort: SessionSort::Updated,
            archive: ArchiveFilter::Active,
            workspace_only: false,
            grouping: AgentCenterGrouping::default(),
            status_filter: AgentCenterStatusFilter::default(),
            include_hidden: false,
            show_help: false,
            all: Vec::new(),
            next_cursor: None,
            loading_more: false,
            request_id: 0,
            confirm_delete: None,
            status: None,
            preview_loading: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BacktrackState {
    pub active: bool,
    pub primed: bool,
    pub selected_seq: Option<u64>,
    pub pending: bool,
    pub loading_older: bool,
    saved_composer: Composer,
    saved_attachments: Vec<PendingAttachment>,
    saved_scroll: usize,
    saved_follow: bool,
    saved_history_recall_index: Option<usize>,
    saved_history_recall_draft: String,
}

#[derive(Clone, Debug, Default)]
pub struct QueueEditState {
    pub in_edit: bool,
    saved_composer: String,
    saved_cursor: usize,
    saved_attachments: Vec<PendingAttachment>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Overlay {
    pub kind: OverlayKind,
    pub title: String,
    pub items: Vec<OverlayItem>,
    pub selected: usize,
    pub scroll: usize,
    pub detail: Option<String>,
    pub loading: bool,
    pub footer: String,
    pub filter: String,
    pub filter_cursor: usize,
    pub transcript: Option<TranscriptSelection>,
    pub picker: Option<SessionPicker>,
    pub next_cursor: Option<usize>,
    pub loading_more: bool,
    pub terminal: Option<TerminalPane>,
    pub search: Option<SessionSearchState>,
}

impl Overlay {
    fn loading(kind: OverlayKind) -> Self {
        Self {
            kind,
            title: kind.title().to_owned(),
            items: Vec::new(),
            selected: 0,
            scroll: 0,
            detail: None,
            loading: true,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatItemKind {
    User {
        seq: Option<u64>,
        text: String,
        attachments: Vec<AttachmentRef>,
    },
    Assistant(String),
    Reasoning(String),
    Tool(ToolCell),
    Plan(UpdatePlanArgs),
    ProposedPlan(String),
    System(String),
    Info(String),
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    Ok,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCell {
    pub call_id: String,
    pub name: String,
    pub args: String,
    pub summary: String,
    pub output: String,
    pub diff: Option<String>,
    pub status: ToolStatus,
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatItem {
    pub kind: ChatItemKind,
}

pub(crate) fn plan_update_text(update: &UpdatePlanArgs) -> String {
    let completed = update
        .plan
        .iter()
        .filter(|item| item.status == StepStatus::Completed)
        .count();
    let total = update.plan.len();
    let mut text = format!("Updated Plan ({completed}/{total} complete)");
    if let Some(explanation) = update
        .explanation
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        text.push('\n');
        text.push_str(explanation);
    }
    if update.plan.is_empty() {
        text.push_str("\n(no steps provided)");
    }
    for item in &update.plan {
        let marker = match item.status {
            StepStatus::Completed => "[x]",
            StepStatus::InProgress => "[~]",
            StepStatus::Pending => "[ ]",
        };
        text.push_str(&format!("\n{marker} {}", item.step.trim()));
    }
    text
}

pub(crate) fn is_activity_item(item: &ChatItem) -> bool {
    match &item.kind {
        ChatItemKind::Tool(_) | ChatItemKind::Reasoning(_) => true,
        ChatItemKind::Info(text) => text.starts_with("subagent "),
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalModal {
    pub approval_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub name: String,
    pub action: String,
    pub resource: String,
    pub resources: Vec<String>,
    pub reason: String,
    pub args: String,
    pub proposed_execpolicy_amendment: Option<Vec<String>>,
    pub selected: usize,
    pub fullscreen: bool,
    pub detail_scroll: usize,
}

impl ApprovalModal {
    pub fn prefix(&self) -> Option<&[String]> {
        self.proposed_execpolicy_amendment
            .as_deref()
            .filter(|tokens| {
                !tokens.is_empty()
                    && tokens
                        .iter()
                        .all(|token| !token.is_empty() && !token.contains(['\n', '\r']))
            })
    }

    pub fn option_count(&self) -> usize {
        4 + usize::from(self.prefix().is_some())
    }

    pub fn cancel_for_index(&self, index: usize) -> bool {
        index + 1 == self.option_count()
    }

    pub fn decision_for_index(&self, index: usize) -> ApprovalDecision {
        if self.prefix().is_some() {
            match index {
                0 => ApprovalDecision::Allow,
                1 => ApprovalDecision::AllowPrefix,
                2 => ApprovalDecision::AllowSession,
                _ => ApprovalDecision::Deny,
            }
        } else {
            match index {
                0 => ApprovalDecision::Allow,
                1 => ApprovalDecision::AllowSession,
                _ => ApprovalDecision::Deny,
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserInputModal {
    pub request_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub source: String,
    pub title: String,
    pub questions: Vec<UserQuestion>,
    pub index: usize,
    pub selected: usize,
    pub selections: Vec<Vec<String>>,
    pub custom: Vec<String>,
    pub custom_cursors: Vec<usize>,
    pub skipped: Vec<bool>,
    pub custom_focus: bool,
    pub error: Option<String>,
}

impl UserInputModal {
    fn collected_answers(&self) -> Result<BTreeMap<String, UserInputAnswer>, String> {
        let mut answers = BTreeMap::new();
        for (index, question) in self.questions.iter().enumerate() {
            if self.skipped.get(index).copied().unwrap_or(false) {
                continue;
            }
            let custom = self.custom.get(index).map_or("", String::as_str).trim();
            let answer = if !custom.is_empty() {
                UserInputAnswer::Text(custom.to_owned())
            } else if let Some(selections) = self.selections.get(index)
                && !selections.is_empty()
            {
                UserInputAnswer::Selected(selections.clone())
            } else {
                return Err("answer every question".to_owned());
            };
            answers.insert(question.id.clone(), answer);
        }
        Ok(answers)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionModal {
    pub request_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub reason: Option<String>,
    pub permissions: RequestPermissionProfile,
    pub selected: usize,
    pub fullscreen: bool,
    pub detail_scroll: usize,
}

impl PermissionModal {
    pub fn option_count(&self) -> usize {
        3
    }

    pub fn scope_for_index(&self, index: usize) -> Option<PermissionGrantScope> {
        match index {
            0 => Some(PermissionGrantScope::Turn),
            1 => Some(PermissionGrantScope::Session),
            _ => None,
        }
    }

    pub fn summary_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(network) = &self.permissions.network
            && let Some(enabled) = network.enabled
        {
            lines.push(format!(
                "network: {}",
                if enabled { "enabled" } else { "disabled" }
            ));
        }
        if let Some(file_system) = &self.permissions.file_system {
            for entry in &file_system.entries {
                let access = match entry.access {
                    FileSystemAccessMode::Read => "read",
                    FileSystemAccessMode::Write => "write",
                    FileSystemAccessMode::Deny => "deny",
                };
                let path = match &entry.path {
                    FileSystemPath::Path { path } => path.clone(),
                    FileSystemPath::GlobPattern { pattern } => {
                        format!("glob {pattern}")
                    }
                    FileSystemPath::Special { value } => match value {
                        FileSystemSpecialPath::Root => "root".to_owned(),
                        FileSystemSpecialPath::Minimal => "minimal".to_owned(),
                        FileSystemSpecialPath::ProjectRoots { subpath } => {
                            subpath.as_ref().map_or_else(
                                || "project_roots".to_owned(),
                                |subpath| format!("project_roots/{subpath}"),
                            )
                        }
                        FileSystemSpecialPath::Tmpdir => "tmpdir".to_owned(),
                        FileSystemSpecialPath::SlashTmp => "/tmp".to_owned(),
                        FileSystemSpecialPath::InheritedMetadata { source } => {
                            format!("inherited_metadata:{source}")
                        }
                        FileSystemSpecialPath::Unknown { path, subpath } => {
                            subpath.as_ref().map_or_else(
                                || format!("unknown:{path}"),
                                |subpath| format!("unknown:{path}/{subpath}"),
                            )
                        }
                    },
                };
                lines.push(format!("{access}: {path}"));
            }
        }
        if lines.is_empty() {
            lines.push("no permissions requested".to_owned());
        }
        lines
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind {
    AuthKey(String),
    Rename,
    PluginInstall,
    MemoryWrite,
    ReviewInstructions,
    WorktreeCreate,
    GoalEdit,
    SubagentMessage(String),
    AgentRename { session_id: String, current: String },
    AgentNewWorktree,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptModal {
    pub kind: PromptKind,
    pub title: String,
    pub input: String,
    pub cursor: usize,
    pub mask: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    ArchiveCurrent,
    DeleteCurrent,
    NewContext,
    DaemonStop,
    DaemonRestart,
    WorktreeRemove {
        name: String,
    },
    ReplaceGoal {
        objective: String,
    },
    CloseSubagent {
        session_id: String,
    },
    CloseSide {
        session_id: String,
        parent_session_id: String,
    },
    TrustProject {
        workspace: String,
        project_root: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmModal {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub action: ConfirmAction,
    pub selected: usize,
    pub dangerous: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Modal {
    Approval(ApprovalModal),
    UserInput(UserInputModal),
    Permission(PermissionModal),
    Prompt(PromptModal),
    Confirm(ConfirmModal),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAttachment {
    pub temp_id: u64,
    pub name: String,
    pub media_type: String,
    pub kind: AttachmentKind,
    pub byte_len: u64,
    pub attachment_id: Option<String>,
    pub uploading: bool,
    pub preview: Option<ImagePreview>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedPrompt {
    pub id: String,
    pub text: String,
    pub attachment_ids: Vec<String>,
    pub attachments: Vec<PendingAttachment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PopupKind {
    Command,
    File,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PopupItem {
    pub label: String,
    pub insert: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Popup {
    pub kind: PopupKind,
    pub items: Vec<PopupItem>,
    pub selected: usize,
    pub start_byte: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimMode {
    Insert,
    Normal,
    Replace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimOperator {
    Delete,
    Change,
    Yank,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimTextObjectScope {
    Inner,
    Around,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimTextObject {
    Word,
    BigWord,
    Parentheses,
    Brackets,
    Braces,
    DoubleQuote,
    SingleQuote,
    Backtick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimMotion {
    Left,
    Right,
    Up,
    Down,
    WordForward,
    WordBackward,
    WordEnd,
    LineStart,
    LineEnd,
    FirstNonBlank,
    DocumentStart,
    DocumentEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimFindMotion {
    Forward,
    Backward,
    TillForward,
    TillBackward,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VimReplaceEdit {
    pub start: usize,
    pub end: usize,
    pub inserted: String,
    pub original: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VimInsertTarget {
    Cursor,
    AfterCursor,
    LineStart,
    LineEnd,
    OpenAbove,
    OpenBelow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VimRepeatTarget {
    CharacterForward,
    CharacterBackward,
    Line,
    LineEnd,
    Motion(VimMotion),
    Find {
        motion: VimFindMotion,
        target: char,
    },
    Search(VimSearchQuery),
    TextObject {
        scope: VimTextObjectScope,
        object: VimTextObject,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VimRepeatBase {
    Delete(VimRepeatTarget),
    Change(VimRepeatTarget),
    Insert(VimInsertTarget),
    EnterReplaceMode,
    Replace(char),
    PasteAfter,
    PasteBefore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VimChangeStep {
    Base { action: VimRepeatBase, count: usize },
    Text(String),
    Editor(Action),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VimChangeRecord {
    pub steps: Vec<VimChangeStep>,
    pub changed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VimSearchQuery {
    pub text: String,
    pub forward: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VimSearchState {
    pub query: String,
    pub cursor: usize,
    pub forward: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Connected,
    Reconnecting,
    Disconnected,
}

#[derive(Clone, Debug)]
pub enum RpcTag {
    Overlay(OverlayKind),
    Detail(OverlayKind),
    Attachment {
        temp_id: u64,
    },
    TurnStart,
    TurnCancel,
    ApprovalResponse,
    UserInputResponse,
    PermissionResponse,
    DiscoverModels {
        provider: String,
        origin: OverlayKind,
    },
    UpsertDiscoveredModel {
        provider: String,
        model: String,
    },
    SetDefaultModel {
        provider: String,
        model: String,
    },
    SetPermission {
        mode: ApprovalMode,
    },
    Action(String),
    SkillToggle {
        name: String,
        enabled: bool,
    },
    Status,
    NewContext,
    History,
    HistoryOlder,
    Rewind,
    SessionList {
        request_id: u64,
        append: bool,
    },
    SessionArchive {
        session_id: String,
        archived: bool,
    },
    SessionDelete {
        session_id: String,
    },
    AgentCenterAction {
        label: String,
    },
    McpSubscription {
        server: String,
        uri: String,
        subscribe: bool,
    },
    SessionPreview {
        session_id: String,
    },
    SessionSearch {
        request_id: u64,
        append: bool,
    },
    PromptHistory {
        query: String,
        append: bool,
    },
    SessionCd {
        session_id: String,
    },
    WorkspaceInit,
    WorkspaceTrustStatus {
        workspace: String,
    },
    WorkspaceTrust {
        workspace: String,
        project_root: String,
    },
    Worktree {
        action: WorkspaceWorktreeAction,
        refresh_overlay: bool,
    },
    QueueList {
        session_id: String,
    },
    QueueEnqueue {
        session_id: String,
        queued: QueuedPrompt,
    },
    QueueRemove {
        session_id: String,
        queue_id: String,
    },
    QueueRunNext {
        session_id: String,
    },
    TurnSteer {
        session_id: String,
        queued: QueuedPrompt,
    },
    GoalSet,
    GoalClear,
    SubagentAction {
        label: String,
        open_overlay: bool,
    },
    ProcessClean {
        session_id: String,
    },
    TerminalRead {
        process_id: String,
    },
    TerminalWrite {
        process_id: String,
    },
    TerminalResize {
        process_id: String,
    },
    TerminalTerminate {
        process_id: String,
    },
}

#[derive(Clone, Debug)]
pub enum AppAction {
    Rpc {
        tag: RpcTag,
        method: &'static str,
        params: Value,
    },
    SendTurn {
        prompt: String,
        attachment_ids: Vec<String>,
    },
    CancelTurn {
        turn_id: String,
    },
    RespondApproval {
        approval_id: String,
        decision: ApprovalDecision,
    },
    RespondUserInput {
        request_id: String,
        action: UserInputAction,
        answers: BTreeMap<String, UserInputAnswer>,
    },
    RespondPermissions {
        request_id: String,
        permissions: RequestPermissionProfile,
        scope: PermissionGrantScope,
        strict_auto_review: bool,
    },
    UploadBytes {
        temp_id: u64,
        name: String,
        media_type: String,
        bytes: Vec<u8>,
    },
    SwitchSession(String),
    CreateSession,
    ForkSession(Option<String>),
    StartSide {
        parent_session_id: String,
        prompt: Option<String>,
    },
    CloseSide {
        session_id: String,
        parent_session_id: String,
    },
    Rewind {
        session_id: String,
        from_seq: u64,
    },
    LoadHistoryOlder {
        session_id: String,
        cursor: String,
    },
    LoadSessionList {
        request_id: u64,
        params: SessionListParams,
        append: bool,
    },
    ArchiveSession {
        session_id: String,
        archived: bool,
    },
    DeleteSession {
        session_id: String,
    },
    CreateWorktreeSession {
        name: String,
    },
    PreviewSession {
        session_id: String,
    },
    SearchPromptHistory {
        query: String,
        cursor: Option<usize>,
        limit: usize,
        append: bool,
    },
    Reconnect,
    DaemonStop {
        socket: Option<String>,
    },
    DaemonRestart {
        socket: Option<String>,
    },
    PasteClipboard,
    ClearTerminal,
    CopyText(String),
    ExportMarkdown {
        path: PathBuf,
        content: String,
    },
    OpenExternalEditor(String),
    SetModelPrefs {
        provider: Option<String>,
        model: Option<String>,
    },
    SetAgent(Option<String>),
    SetEffort(Option<String>),
    SaveUiPreferences {
        status_line: Vec<StatusLineItem>,
        terminal_title: Vec<StatusLineItem>,
    },
    SaveFullscreenTranscript {
        enabled: bool,
    },
    PersistHistory,
    Quit,
}

#[derive(Clone, Debug)]
pub enum AppEvent {
    Terminal(Event),
    Core(Value),
    RpcResult {
        tag: RpcTag,
        result: Result<Value, String>,
    },
    EditorDone(String),
    ClipboardResult(Result<ClipboardContent, String>),
    Reconnected(Result<(), String>),
    DaemonRestarted(Result<String, String>),
    SessionSwitched {
        result: Result<SessionSnapshot, String>,
        writer: bool,
    },
    SideSwitched {
        result: Result<SessionSnapshot, String>,
        writer: bool,
        prompt: Option<String>,
    },
    Notice(Result<String, String>),
}

#[derive(Clone, Debug, Default)]
pub struct Composer {
    pub text: String,
    pub cursor: usize,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    undo_group: bool,
    undo_group_recorded: bool,
}

impl Composer {
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.cursor = self.text.len();
        self.undo.clear();
        self.redo.clear();
        self.undo_group = false;
        self.undo_group_recorded = false;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.undo.clear();
        self.redo.clear();
        self.undo_group = false;
        self.undo_group_recorded = false;
    }

    pub fn insert_str(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.snapshot();
        self.text.insert_str(self.cursor, text);
        self.cursor += text.len();
    }

    pub fn insert_str_at(&mut self, index: usize, text: &str) {
        if text.is_empty() || index > self.text.len() || !self.text.is_char_boundary(index) {
            return;
        }
        self.snapshot();
        self.text.insert_str(index, text);
        self.cursor = (index + text.len()).min(self.text.len());
    }

    pub fn begin_undo_group(&mut self) {
        self.undo_group = true;
        self.undo_group_recorded = false;
    }

    pub fn end_undo_group(&mut self) {
        self.undo_group = false;
        self.undo_group_recorded = false;
    }

    pub fn vim_normalize_cursor(&mut self) {
        if self.cursor == 0 || self.text.is_empty() {
            self.cursor = 0;
            return;
        }
        let mut cursor = self.previous_boundary(self.cursor);
        while cursor > 0 && self.text[cursor..].starts_with('\n') {
            cursor = self.previous_boundary(cursor);
        }
        self.cursor = cursor;
    }

    pub fn vim_clamp_cursor(&mut self) {
        if self.text.is_empty() {
            self.cursor = 0;
        } else if self.cursor >= self.text.len() || self.text[self.cursor..].starts_with('\n') {
            self.cursor = self.previous_boundary(self.cursor.min(self.text.len()));
        }
    }

    pub fn insert_newline(&mut self) {
        self.insert_str(
            "
",
        );
    }

    pub fn delete_range(&mut self, start: usize, end: usize) {
        if start >= end
            || end > self.text.len()
            || !self.text.is_char_boundary(start)
            || !self.text.is_char_boundary(end)
        {
            return;
        }
        self.snapshot();
        self.text.replace_range(start..end, "");
        self.cursor = start.min(self.text.len());
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.snapshot();
        let previous = self.previous_boundary(self.cursor);
        self.text.replace_range(previous..self.cursor, "");
        self.cursor = previous;
    }

    pub fn delete(&mut self) {
        if self.cursor >= self.text.len() {
            return;
        }
        self.snapshot();
        let next = self.next_boundary(self.cursor);
        self.text.replace_range(self.cursor..next, "");
    }

    pub fn move_left(&mut self) {
        self.cursor = self.previous_boundary(self.cursor);
    }

    pub fn move_right(&mut self) {
        self.cursor = self.next_boundary(self.cursor);
    }

    pub fn move_word_left(&mut self) {
        self.cursor = self.beginning_of_previous_word();
    }

    pub fn move_word_right(&mut self) {
        self.cursor = self.end_of_next_word();
    }

    pub fn move_home(&mut self) {
        self.cursor = self.text[..self.cursor]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
    }

    pub fn move_home_up(&mut self) {
        let line_start = self.text[..self.cursor]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        if self.cursor == line_start {
            self.cursor = self.text[..line_start.saturating_sub(1)]
                .rfind('\n')
                .map(|index| index + 1)
                .unwrap_or(0);
        } else {
            self.cursor = line_start;
        }
    }

    pub fn move_end(&mut self) {
        self.cursor = self.text[self.cursor..]
            .find('\n')
            .map(|index| self.cursor + index)
            .unwrap_or(self.text.len());
    }

    pub fn move_end_down(&mut self) {
        let line_end = self.text[self.cursor..]
            .find('\n')
            .map(|index| self.cursor + index)
            .unwrap_or(self.text.len());
        if self.cursor == line_end {
            let next = self.cursor.saturating_add(1).min(self.text.len());
            self.cursor = self.text[next..]
                .find('\n')
                .map(|index| next + index)
                .unwrap_or(self.text.len());
        } else {
            self.cursor = line_end;
        }
    }

    pub fn move_up(&mut self) {
        let start = self.text[..self.cursor]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        if start == 0 {
            return;
        }
        let column = self.text[start..self.cursor].chars().count();
        let previous_end = start - 1;
        let previous_start = self.text[..previous_end]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        self.cursor =
            byte_at_column(&self.text[previous_start..previous_end], column) + previous_start;
    }

    pub fn move_down(&mut self) {
        let line_start = self.text[..self.cursor]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let Some(next_newline) = self.text[self.cursor..].find('\n') else {
            return;
        };
        let line_end = self.cursor + next_newline;
        let column = self.text[line_start..self.cursor].chars().count();
        let next_start = line_end + 1;
        let next_end = self.text[next_start..]
            .find('\n')
            .map(|index| next_start + index)
            .unwrap_or(self.text.len());
        self.cursor = byte_at_column(&self.text[next_start..next_end], column) + next_start;
    }

    pub fn delete_word_left(&mut self) -> Option<String> {
        if self.cursor == 0 {
            return None;
        }
        let target = self.beginning_of_previous_word();
        if target >= self.cursor {
            return None;
        }
        let killed = self.text[target..self.cursor].to_owned();
        self.snapshot();
        self.text.replace_range(target..self.cursor, "");
        self.cursor = target;
        Some(killed)
    }

    pub fn delete_word_right(&mut self) -> Option<String> {
        let target = self.end_of_next_word();
        if target <= self.cursor {
            return None;
        }
        let killed = self.text[self.cursor..target].to_owned();
        self.snapshot();
        self.text.replace_range(self.cursor..target, "");
        Some(killed)
    }

    pub fn delete_to_line_start(&mut self) -> Option<String> {
        let line_start = self.text[..self.cursor]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        if self.cursor > line_start {
            let killed = self.text[line_start..self.cursor].to_owned();
            self.snapshot();
            self.text.replace_range(line_start..self.cursor, "");
            self.cursor = line_start;
            Some(killed)
        } else if line_start > 0 {
            let killed = self.text[line_start - 1..line_start].to_owned();
            self.snapshot();
            self.text.replace_range(line_start - 1..line_start, "");
            self.cursor = line_start - 1;
            Some(killed)
        } else {
            None
        }
    }

    pub fn delete_to_line_end(&mut self) -> Option<String> {
        let line_end = self.text[self.cursor..]
            .find('\n')
            .map(|index| self.cursor + index)
            .unwrap_or(self.text.len());
        if self.cursor < line_end {
            let killed = self.text[self.cursor..line_end].to_owned();
            self.snapshot();
            self.text.replace_range(self.cursor..line_end, "");
            Some(killed)
        } else if line_end < self.text.len() {
            let killed = self.text[line_end..line_end + 1].to_owned();
            self.snapshot();
            self.text.replace_range(line_end..line_end + 1, "");
            Some(killed)
        } else {
            None
        }
    }

    pub fn delete_line(&mut self) -> Option<String> {
        let start = self.text[..self.cursor]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let end = self.text[self.cursor..]
            .find('\n')
            .map(|index| self.cursor + index + 1)
            .unwrap_or(self.text.len());
        if start >= end {
            return None;
        }
        let killed = self.text[start..end].to_owned();
        self.snapshot();
        self.text.replace_range(start..end, "");
        self.cursor = start.min(self.text.len());
        Some(killed)
    }

    pub fn undo(&mut self) {
        let Some((text, cursor)) = self.undo.pop() else {
            return;
        };
        self.redo.push((self.text.clone(), self.cursor));
        if self.redo.len() > 100 {
            self.redo.remove(0);
        }
        self.text = text;
        self.cursor = cursor.min(self.text.len());
    }

    pub fn redo(&mut self) {
        let Some((text, cursor)) = self.redo.pop() else {
            return;
        };
        self.undo.push((self.text.clone(), self.cursor));
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.text = text;
        self.cursor = cursor.min(self.text.len());
    }

    pub fn vim_move(&mut self, motion: VimMotion) {
        self.vim_move_counted(motion, 1);
    }

    pub fn vim_move_counted(&mut self, motion: VimMotion, count: usize) {
        let count = count.clamp(1, 999);
        match motion {
            VimMotion::Left => {
                let (line_start, _) = self.line_bounds();
                for _ in 0..count {
                    if self.cursor <= line_start {
                        break;
                    }
                    let next = self.previous_boundary(self.cursor);
                    if next < line_start {
                        break;
                    }
                    self.cursor = next;
                }
            }
            VimMotion::Right => {
                let (_, line_end) = self.line_bounds();
                for _ in 0..count {
                    if self.cursor >= line_end {
                        break;
                    }
                    let next = self.next_boundary(self.cursor);
                    if next >= line_end {
                        break;
                    }
                    self.cursor = next;
                }
            }
            VimMotion::Up => {
                for _ in 0..count {
                    let before = self.cursor;
                    self.move_up();
                    self.clamp_to_current_line_char();
                    if self.cursor == before {
                        break;
                    }
                }
            }
            VimMotion::Down => {
                for _ in 0..count {
                    let before = self.cursor;
                    self.move_down();
                    self.clamp_to_current_line_char();
                    if self.cursor == before {
                        break;
                    }
                }
            }
            VimMotion::WordForward => {
                for _ in 0..count {
                    let mut target = self.next_word_start_at(self.cursor);
                    if target == self.text.len() && !self.text.is_empty() {
                        target = self.previous_boundary(target);
                    }
                    if target == self.cursor {
                        break;
                    }
                    self.cursor = target;
                }
            }
            VimMotion::WordBackward => {
                for _ in 0..count {
                    let target = self.beginning_of_previous_word_at(self.cursor);
                    if target == self.cursor {
                        break;
                    }
                    self.cursor = target;
                }
            }
            VimMotion::WordEnd => {
                let mut end = self.cursor;
                for _ in 0..count {
                    let next = self.word_end_after(end);
                    if next <= end {
                        break;
                    }
                    end = next;
                }
                if end > 0 {
                    self.cursor = self.previous_boundary(end);
                }
            }
            VimMotion::LineStart => self.move_home(),
            VimMotion::LineEnd => {
                let (_, line_end) = self.line_bounds();
                let mut end = line_end;
                for _ in 1..count {
                    if end >= self.text.len() {
                        break;
                    }
                    end = self.line_bounds_at(end + 1).1;
                }
                let start = self.line_bounds_at(end).0;
                self.cursor = if end > start {
                    self.previous_boundary(end)
                } else {
                    start
                };
            }
            VimMotion::FirstNonBlank => {
                self.move_home();
                let (line_start, line_end) = self.line_bounds();
                let first = self.first_non_blank(line_start, line_end);
                self.cursor = if first == line_end && line_end > line_start {
                    self.previous_boundary(line_end)
                } else {
                    first
                };
            }
            VimMotion::DocumentStart => {
                self.cursor = 0;
                let (line_start, line_end) = self.line_bounds();
                let first = self.first_non_blank(line_start, line_end);
                self.cursor = if first == line_end && line_end > line_start {
                    self.previous_boundary(line_end)
                } else {
                    first
                };
            }
            VimMotion::DocumentEnd => {
                self.cursor = self.text[..self.text.len()]
                    .rfind('\n')
                    .map(|index| index + 1)
                    .unwrap_or(0);
                let (line_start, line_end) = self.line_bounds();
                let first = self.first_non_blank(line_start, line_end);
                self.cursor = if first == line_end && line_end > line_start {
                    self.previous_boundary(line_end)
                } else {
                    first
                };
            }
        }
    }

    pub fn vim_motion_range(&self, motion: VimMotion) -> Option<(usize, usize, bool)> {
        self.vim_motion_range_counted(motion, 1)
    }

    pub fn vim_motion_range_counted(
        &self,
        motion: VimMotion,
        count: usize,
    ) -> Option<(usize, usize, bool)> {
        let cursor = self.cursor;
        let (line_start, line_end) = self.line_bounds();
        let count = count.clamp(1, 999);
        match motion {
            VimMotion::Left => {
                let mut target = cursor;
                for _ in 0..count {
                    if target <= line_start {
                        break;
                    }
                    target = self.previous_boundary(target).max(line_start);
                }
                (target < cursor).then_some((target, cursor, false))
            }
            VimMotion::Right => {
                let mut target = cursor;
                for _ in 0..count {
                    if target >= line_end {
                        break;
                    }
                    target = self.next_boundary(target).min(line_end);
                }
                (target > cursor).then_some((cursor, target, false))
            }
            VimMotion::Up => {
                let mut start = line_start;
                for _ in 0..count {
                    if start == 0 {
                        break;
                    }
                    start = self.text[..start - 1]
                        .rfind('\n')
                        .map(|index| index + 1)
                        .unwrap_or(0);
                }
                let current_end = if line_end < self.text.len() {
                    line_end + 1
                } else {
                    line_end
                };
                (start < line_start).then_some((start, current_end, true))
            }
            VimMotion::Down => {
                let mut end = line_end;
                let mut moved = false;
                for _ in 0..count {
                    if end >= self.text.len() {
                        break;
                    }
                    moved = true;
                    end = self.line_bounds_at(end + 1).1;
                }
                if !moved {
                    return None;
                }
                let range_end = if end < self.text.len() { end + 1 } else { end };
                Some((line_start, range_end, true))
            }
            VimMotion::WordForward => {
                let mut target = cursor;
                for _ in 0..count {
                    let next = self.next_word_start_at(target);
                    if next <= target {
                        break;
                    }
                    target = next;
                }
                (target > cursor).then_some((cursor, target, false))
            }
            VimMotion::WordBackward => {
                let mut target = cursor;
                for _ in 0..count {
                    let next = self.beginning_of_previous_word_at(target);
                    if next >= target {
                        break;
                    }
                    target = next;
                }
                (target < cursor).then_some((target, cursor, false))
            }
            VimMotion::WordEnd => {
                let mut target = cursor;
                for _ in 0..count {
                    let next = self.word_end_after(target);
                    if next <= target {
                        break;
                    }
                    target = next;
                }
                (target > cursor).then_some((cursor, target, false))
            }
            VimMotion::LineStart => (line_start < cursor).then_some((line_start, cursor, false)),
            VimMotion::LineEnd => {
                let mut end = line_end;
                for _ in 1..count {
                    if end >= self.text.len() {
                        break;
                    }
                    end = self.line_bounds_at(end + 1).1;
                }
                (cursor < end).then_some((cursor, end, false))
            }
            VimMotion::FirstNonBlank => {
                let target = self.first_non_blank(line_start, line_end);
                (target != cursor).then(|| {
                    if target < cursor {
                        (target, cursor, false)
                    } else {
                        (cursor, target, false)
                    }
                })
            }
            VimMotion::DocumentStart => (cursor > 0).then_some((0, cursor, false)),
            VimMotion::DocumentEnd => {
                (cursor < self.text.len()).then_some((cursor, self.text.len(), false))
            }
        }
    }

    pub fn vim_change_word_range(&self) -> Option<(usize, usize)> {
        self.vim_change_word_range_counted(1)
    }

    pub fn vim_change_word_range_counted(&self, count: usize) -> Option<(usize, usize)> {
        let cursor = self.cursor;
        if cursor >= self.text.len() {
            return None;
        }
        let first = self.text[cursor..].chars().next()?;
        let count = count.clamp(1, 999);
        let target = if first.is_whitespace() {
            let mut target = cursor;
            for _ in 0..count {
                let next = self.next_word_start_at(target);
                if next <= target {
                    break;
                }
                target = next;
            }
            target
        } else {
            let mut end = self.word_end_after(cursor);
            for _ in 1..count {
                if end >= self.text.len() {
                    break;
                }
                let next = self.next_word_start_at(end);
                if next <= end {
                    break;
                }
                end = self.word_end_after(next);
            }
            end
        };
        (target > cursor).then_some((cursor, target))
    }

    pub fn vim_delete_forward(&mut self, count: usize) {
        let cursor = self.cursor;
        let (_, line_end) = self.line_bounds();
        let mut end = cursor;
        for _ in 0..count.clamp(1, 999) {
            if end >= line_end {
                break;
            }
            end = self.next_boundary(end).min(line_end);
        }
        if end > cursor {
            self.delete_range(cursor, end);
            self.vim_clamp_cursor();
        }
    }

    pub fn vim_delete_backward(&mut self, count: usize) {
        let cursor = self.cursor;
        let (line_start, _) = self.line_bounds();
        let mut start = cursor;
        for _ in 0..count.clamp(1, 999) {
            if start <= line_start {
                break;
            }
            start = self.previous_boundary(start).max(line_start);
        }
        if start < cursor {
            self.delete_range(start, cursor);
        }
    }

    pub fn vim_delete_to_line_end(&mut self, count: usize) {
        if count <= 1 {
            self.delete_to_line_end();
            return;
        }
        let start = self.cursor;
        let (_, mut end) = self.line_bounds();
        for _ in 1..count.clamp(1, 999) {
            if end >= self.text.len() {
                break;
            }
            end = self.line_bounds_at(end + 1).1;
        }
        if start < end {
            self.delete_range(start, end);
        }
    }

    pub fn vim_change_to_line_end(&mut self, count: usize) {
        let start = self.cursor;
        let (_, mut end) = self.line_bounds();
        for _ in 1..count.clamp(1, 999) {
            if end >= self.text.len() {
                break;
            }
            end = self.line_bounds_at(end + 1).1;
        }
        self.begin_undo_group();
        if start < end {
            self.delete_range(start, end);
        }
        self.cursor = start.min(self.text.len());
    }

    pub fn vim_text_object_range(
        &self,
        object: VimTextObject,
        scope: VimTextObjectScope,
    ) -> Option<(usize, usize)> {
        match object {
            VimTextObject::Word => self.word_object_range(scope, false),
            VimTextObject::BigWord => self.word_object_range(scope, true),
            VimTextObject::Parentheses => self.paired_object_range(scope, '(', ')'),
            VimTextObject::Brackets => self.paired_object_range(scope, '[', ']'),
            VimTextObject::Braces => self.paired_object_range(scope, '{', '}'),
            VimTextObject::DoubleQuote => self.quoted_object_range(scope, '"'),
            VimTextObject::SingleQuote => self.quoted_object_range(scope, '\''),
            VimTextObject::Backtick => self.quoted_object_range(scope, '`'),
        }
    }

    pub fn vim_line_with_newline(&self) -> (usize, usize) {
        self.vim_line_with_newline_count(1)
    }

    pub fn vim_line_with_newline_count(&self, count: usize) -> (usize, usize) {
        let start = self.line_bounds().0;
        let mut end = start;
        for _ in 0..count.clamp(1, 999) {
            let line_end = self.line_bounds_at(end).1;
            end = if line_end < self.text.len() {
                line_end + 1
            } else {
                line_end
            };
            if end == self.text.len() {
                break;
            }
        }
        (start, end)
    }

    pub fn vim_line_content_range(&self, count: usize) -> (usize, usize) {
        let (start, mut end) = self.line_bounds();
        for _ in 1..count.clamp(1, 999) {
            if end >= self.text.len() {
                break;
            }
            end = self.line_bounds_at(end + 1).1;
        }
        (start, end)
    }

    pub fn vim_find_destination(&self, motion: VimFindMotion, target: char) -> Option<usize> {
        let (line_start, _) = self.line_bounds();
        let (start, end) = self.vim_find_char_range(motion, target)?;
        Some(match motion {
            VimFindMotion::Forward | VimFindMotion::Backward => start,
            VimFindMotion::TillForward => self.previous_boundary(start).max(line_start),
            VimFindMotion::TillBackward => end,
        })
    }

    pub fn vim_find_operator_range(
        &self,
        motion: VimFindMotion,
        target: char,
    ) -> Option<(usize, usize)> {
        let cursor = self.cursor;
        let (start, end) = self.vim_find_char_range(motion, target)?;
        Some(match motion {
            VimFindMotion::Forward => (cursor, end),
            VimFindMotion::Backward => (start, cursor),
            VimFindMotion::TillForward => (cursor, start),
            VimFindMotion::TillBackward => (end, cursor),
        })
    }

    fn vim_find_char_range(&self, motion: VimFindMotion, target: char) -> Option<(usize, usize)> {
        let cursor = self.cursor;
        let (line_start, line_end) = self.line_bounds();
        match motion {
            VimFindMotion::Forward | VimFindMotion::TillForward => {
                if cursor >= line_end {
                    return None;
                }
                let search_start = self.next_boundary(cursor).min(line_end);
                self.text[search_start..line_end]
                    .char_indices()
                    .find(|(_, ch)| *ch == target)
                    .map(|(offset, ch)| {
                        let start = search_start + offset;
                        (start, start + ch.len_utf8())
                    })
            }
            VimFindMotion::Backward | VimFindMotion::TillBackward => {
                if cursor <= line_start {
                    return None;
                }
                self.text[line_start..cursor]
                    .char_indices()
                    .rev()
                    .find(|(_, ch)| *ch == target)
                    .map(|(offset, ch)| {
                        let start = line_start + offset;
                        (start, start + ch.len_utf8())
                    })
            }
        }
    }

    fn line_bounds(&self) -> (usize, usize) {
        let start = self.text[..self.cursor.min(self.text.len())]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let end = self.text[start..]
            .find('\n')
            .map(|index| start + index)
            .unwrap_or(self.text.len());
        (start, end)
    }

    fn line_bounds_at(&self, cursor: usize) -> (usize, usize) {
        let cursor = cursor.min(self.text.len());
        let start = self.text[..cursor]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let end = self.text[start..]
            .find('\n')
            .map(|index| start + index)
            .unwrap_or(self.text.len());
        (start, end)
    }

    fn clamp_to_current_line_char(&mut self) {
        let (start, end) = self.line_bounds();
        if end > start && self.cursor >= end {
            self.cursor = self.previous_boundary(end);
        } else if end == start {
            self.cursor = start;
        }
    }

    fn first_non_blank(&self, start: usize, end: usize) -> usize {
        self.text[start..end]
            .char_indices()
            .find(|(_, ch)| !ch.is_whitespace())
            .map(|(offset, _)| start + offset)
            .unwrap_or(end)
    }

    fn next_word_start_at(&self, cursor: usize) -> usize {
        let mut cursor = cursor.min(self.text.len());
        let Some(first) = self.text[cursor..].chars().next() else {
            return self.text.len();
        };
        if !first.is_whitespace() {
            let class = word_class(first);
            while cursor < self.text.len() {
                let Some(ch) = self.text[cursor..].chars().next() else {
                    break;
                };
                if ch.is_whitespace() || word_class(ch) != class {
                    break;
                }
                cursor += ch.len_utf8();
            }
        }
        while cursor < self.text.len() {
            let Some(ch) = self.text[cursor..].chars().next() else {
                break;
            };
            if !ch.is_whitespace() {
                break;
            }
            cursor += ch.len_utf8();
        }
        cursor
    }

    fn word_end_after(&self, cursor: usize) -> usize {
        let mut cursor = cursor.min(self.text.len());
        while cursor < self.text.len() {
            let Some(ch) = self.text[cursor..].chars().next() else {
                break;
            };
            if !ch.is_whitespace() {
                break;
            }
            cursor += ch.len_utf8();
        }
        let Some(first) = self.text[cursor..].chars().next() else {
            return self.text.len();
        };
        let class = word_class(first);
        while cursor < self.text.len() {
            let Some(ch) = self.text[cursor..].chars().next() else {
                break;
            };
            if ch.is_whitespace() || word_class(ch) != class {
                break;
            }
            cursor += ch.len_utf8();
        }
        cursor
    }

    fn word_object_range(
        &self,
        scope: VimTextObjectScope,
        big_word: bool,
    ) -> Option<(usize, usize)> {
        let cursor = self.cursor;
        let mut runs = Vec::new();
        let mut start = None;
        for (index, ch) in self.text.char_indices() {
            if ch.is_whitespace() {
                if let Some(run_start) = start.take() {
                    runs.push((run_start, index));
                }
            } else if start.is_none() {
                start = Some(index);
            }
        }
        if let Some(run_start) = start {
            runs.push((run_start, self.text.len()));
        }
        let inner = if big_word {
            runs.into_iter()
                .find(|(start, end)| (*start <= cursor && cursor < *end) || cursor == *end)?
        } else {
            let mut found = None;
            for (run_start, run_end) in runs {
                if !(run_start <= cursor && cursor <= run_end) {
                    continue;
                }
                let mut piece_start = run_start;
                let mut class = None;
                let mut last_piece = None;
                for (offset, ch) in self.text[run_start..run_end].char_indices() {
                    let index = run_start + offset;
                    let current = word_class(ch);
                    if class.is_some_and(|previous| previous != current) {
                        let piece = (piece_start, index);
                        if piece.0 <= cursor && cursor < piece.1 {
                            found = Some(piece);
                            break;
                        }
                        last_piece = Some(piece);
                        piece_start = index;
                    }
                    class = Some(current);
                }
                if found.is_some() {
                    break;
                }
                let piece = (piece_start, run_end);
                if cursor == run_end {
                    found = last_piece.or(Some(piece));
                } else if piece.0 <= cursor && cursor < piece.1 {
                    found = Some(piece);
                }
                if found.is_some() {
                    break;
                }
            }
            found?
        };
        Some(match scope {
            VimTextObjectScope::Inner => inner,
            VimTextObjectScope::Around => self.expand_word_around(inner),
        })
    }

    fn expand_word_around(&self, inner: (usize, usize)) -> (usize, usize) {
        let mut following = inner.1;
        for (offset, ch) in self.text[inner.1..].char_indices() {
            if !ch.is_whitespace() {
                break;
            }
            following = inner.1 + offset + ch.len_utf8();
        }
        if following > inner.1 {
            return (inner.0, following);
        }
        let mut preceding = inner.0;
        for (index, ch) in self.text[..inner.0].char_indices().rev() {
            if !ch.is_whitespace() {
                break;
            }
            preceding = index;
        }
        (preceding, inner.1)
    }

    fn paired_object_range(
        &self,
        scope: VimTextObjectScope,
        open: char,
        close: char,
    ) -> Option<(usize, usize)> {
        let mut stack = Vec::new();
        let mut best: Option<(usize, usize)> = None;
        for (index, ch) in self.text.char_indices() {
            if ch == open {
                stack.push(index);
            } else if ch == close {
                let Some(open_index) = stack.pop() else {
                    continue;
                };
                if open_index <= self.cursor && self.cursor <= index {
                    let candidate = match scope {
                        VimTextObjectScope::Inner => (open_index + open.len_utf8(), index),
                        VimTextObjectScope::Around => (open_index, index + close.len_utf8()),
                    };
                    if best.is_none_or(|current| {
                        candidate.1.saturating_sub(candidate.0)
                            < current.1.saturating_sub(current.0)
                    }) {
                        best = Some(candidate);
                    }
                }
            }
        }
        best
    }

    fn quoted_object_range(
        &self,
        scope: VimTextObjectScope,
        quote: char,
    ) -> Option<(usize, usize)> {
        let (line_start, line_end) = self.line_bounds();
        let mut open = None;
        let mut best: Option<(usize, usize)> = None;
        for (offset, ch) in self.text[line_start..line_end].char_indices() {
            let index = line_start + offset;
            if ch != quote || self.char_is_escaped(index) {
                continue;
            }
            if let Some(open_index) = open.take() {
                if open_index <= self.cursor && self.cursor <= index {
                    let candidate = match scope {
                        VimTextObjectScope::Inner => (open_index + quote.len_utf8(), index),
                        VimTextObjectScope::Around => (open_index, index + quote.len_utf8()),
                    };
                    if best.is_none_or(|current| {
                        candidate.1.saturating_sub(candidate.0)
                            < current.1.saturating_sub(current.0)
                    }) {
                        best = Some(candidate);
                    }
                }
            } else {
                open = Some(index);
            }
        }
        best
    }

    fn char_is_escaped(&self, index: usize) -> bool {
        let mut backslashes = 0;
        for ch in self.text[..index].chars().rev() {
            if ch != '\\' {
                break;
            }
            backslashes += 1;
        }
        backslashes % 2 == 1
    }

    fn beginning_of_previous_word(&self) -> usize {
        self.beginning_of_previous_word_at(self.cursor)
    }

    fn beginning_of_previous_word_at(&self, cursor: usize) -> usize {
        let prefix = &self.text[..cursor.min(self.text.len())];
        let Some((first_non_ws_idx, ch)) = prefix
            .char_indices()
            .rev()
            .find(|&(_, ch)| !ch.is_whitespace())
        else {
            return 0;
        };
        let run_start = prefix[..first_non_ws_idx]
            .char_indices()
            .rev()
            .find(|&(_, ch)| ch.is_whitespace())
            .map_or(0, |(idx, ch)| idx + ch.len_utf8());
        let run_end = first_non_ws_idx + ch.len_utf8();
        let mut pieces = split_word_pieces(&prefix[run_start..run_end])
            .into_iter()
            .rev()
            .peekable();
        let Some((piece_start, piece)) = pieces.next() else {
            return run_start;
        };
        let mut start = run_start + piece_start;
        if piece.chars().all(is_word_separator) {
            while let Some((idx, piece)) = pieces.peek() {
                if !piece.chars().all(is_word_separator) {
                    break;
                }
                start = run_start + *idx;
                pieces.next();
            }
        }
        start
    }

    fn end_of_next_word(&self) -> usize {
        let cursor = self.cursor;
        let suffix = &self.text[cursor..];
        let Some(first_non_ws) = suffix.find(|ch: char| !ch.is_whitespace()) else {
            return self.text.len();
        };
        let run = &suffix[first_non_ws..];
        let run = &run[..run.find(char::is_whitespace).unwrap_or(run.len())];
        let mut pieces = split_word_pieces(run).into_iter().peekable();
        let Some((start, piece)) = pieces.next() else {
            return cursor + first_non_ws;
        };
        let word_start = cursor + first_non_ws + start;
        let mut end = word_start + piece.len();
        if piece.chars().all(is_word_separator) {
            while let Some((idx, piece)) = pieces.peek() {
                if !piece.chars().all(is_word_separator) {
                    break;
                }
                end = cursor + first_non_ws + *idx + piece.len();
                pieces.next();
            }
        }
        end
    }

    fn snapshot(&mut self) {
        if !(self.undo_group && self.undo_group_recorded) {
            self.undo.push((self.text.clone(), self.cursor));
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
            self.undo_group_recorded = self.undo_group;
        }
        self.redo.clear();
    }

    fn previous_boundary(&self, index: usize) -> usize {
        self.text[..index]
            .char_indices()
            .next_back()
            .map(|(index, _)| index)
            .unwrap_or(0)
    }

    fn next_boundary(&self, index: usize) -> usize {
        self.text[index..]
            .char_indices()
            .nth(1)
            .map(|(offset, _)| index + offset)
            .unwrap_or(self.text.len())
    }
}

const WORD_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

fn is_word_separator(ch: char) -> bool {
    WORD_SEPARATORS.contains(ch)
}

fn split_word_pieces(run: &str) -> Vec<(usize, &str)> {
    let mut pieces = Vec::new();
    for (segment_start, segment) in run.split_word_bound_indices() {
        let mut piece_start = 0;
        let mut chars = segment.char_indices();
        let Some((_, first_char)) = chars.next() else {
            continue;
        };
        let mut in_separator = is_word_separator(first_char);
        for (idx, ch) in chars {
            let separator = is_word_separator(ch);
            if separator == in_separator {
                continue;
            }
            pieces.push((segment_start + piece_start, &segment[piece_start..idx]));
            piece_start = idx;
            in_separator = separator;
        }
        pieces.push((segment_start + piece_start, &segment[piece_start..]));
    }
    pieces
}

fn word_class(value: char) -> u8 {
    if value.is_whitespace() {
        0
    } else if WORD_SEPARATORS.contains(value) {
        1
    } else {
        2
    }
}

fn byte_at_column(text: &str, column: usize) -> usize {
    text.char_indices()
        .nth(column)
        .map(|(index, _)| index)
        .unwrap_or(text.len())
}

#[derive(Clone, Debug)]
pub struct AppState {
    pub snapshot: SessionSnapshot,
    pub connection: ConnectionState,
    pub server_mode: bool,
    pub writer: bool,
    pub permission: ApprovalMode,
    pub reasoning_effort: String,
    pub reasoning_efforts: Vec<ReasoningEffort>,
    pub effort_before_persistent: Option<String>,
    pub goal: Option<SessionGoal>,
    pub quality: String,
    pub agent: Option<String>,
    pub context_used_tokens: u64,
    pub context_remaining_tokens: u64,
    pub effective_context_budget_tokens: u64,
    pub context_window: u32,
    pub compact_threshold: f32,
    pub usage_input: u64,
    pub usage_output: u64,
    pub cost_usd: f64,
    pub items: Vec<ChatItem>,
    pub scroll: usize,
    pub transcript_page_height: Cell<usize>,
    pub transcript_text_x: Cell<u16>,
    pub inline_committed_items: Cell<usize>,
    pub transcript_cache: RefCell<TranscriptCache>,
    pub transcript_images: RefCell<ImagePreviewCache>,
    pub follow: bool,
    pub composer: Composer,
    pub pending_attachments: Vec<PendingAttachment>,
    pub queue: VecDeque<QueuedPrompt>,
    pub active_turn: Option<String>,
    pub turn_starting: bool,
    pub tool_indices: HashMap<String, usize>,
    projected_item_indices: HashMap<String, usize>,
    pub streaming_assistant: Option<usize>,
    pub streaming_reasoning: Option<usize>,
    pub streaming_plan: Option<usize>,
    pub modals: VecDeque<Modal>,
    pub pending_modals: Option<VecDeque<Modal>>,
    pub overlay: Option<Overlay>,
    pub overlay_return: Option<Box<Overlay>>,
    pub model_discovery: Option<ProviderModelsResult>,
    pub terminal_cols: u16,
    pub terminal_rows: u16,
    pub popup: Option<Popup>,
    pub backtrack: BacktrackState,
    pub queue_edit: QueueEditState,
    pub history_next_cursor: Option<String>,
    pub detailed_transcript: bool,
    pub focused_activity: Option<usize>,
    pub focused_activity_expanded: bool,
    pub raw_output: bool,
    pub rollout_path: Option<String>,
    pub daemon_info: Option<ServerInfoResult>,
    pub daemon_lifecycle: bool,
    pub retained_warnings: Vec<RetainedWarning>,
    pub notification_settings: NotificationSettings,
    pub pending_notification: Option<PendingNotification>,
    pub server_version: String,
    pub server_features: Vec<String>,
    pub pending_delete_session: Option<String>,
    pub history_recall_index: Option<usize>,
    pub history_recall_draft: String,
    pub history_search: Option<HistorySearchState>,
    pub next_picker_request_id: u64,
    pub vim_enabled: bool,
    pub vim_mode: VimMode,
    pub vim_operator: Option<VimOperator>,
    pub vim_text_scope: Option<VimTextObjectScope>,
    pub vim_find: Option<VimFindMotion>,
    pub vim_replace_pending: bool,
    pub vim_replace_edits: Vec<VimReplaceEdit>,
    pub vim_search: Option<VimSearchState>,
    pub vim_last_search: Option<VimSearchQuery>,
    pub vim_last_change: Option<VimChangeRecord>,
    pub vim_change: Option<VimChangeRecord>,
    pub vim_count: usize,
    pub vim_count_deadline: Option<Instant>,
    pub vim_operator_count: usize,
    pub vim_register: String,
    pub vim_register_linewise: bool,
    pub history: Vec<String>,
    trust_prompted: HashSet<String>,
    pub theme: Theme,
    pub status_line: Vec<StatusLineItem>,
    pub terminal_title: Vec<StatusLineItem>,
    pub fullscreen_transcript: bool,
    pub graphics: GraphicsProtocol,
    pub terminal_cell_px: Option<(u16, u16)>,
    pub workspace_files: Vec<String>,
    pub auto_approve: bool,
    pub verbose: bool,
    pub last_ctrl_c: Option<Instant>,
    pub next_temp_id: u64,
    pub review_mode: String,
    pub review_base: Option<String>,
    pub review_strict: bool,
    pub review_instructions: Option<String>,
    pub tick: u64,
    pub startup: StartupState,
    pub keymap: RuntimeKeymap,
    pub key_pending: Vec<KeyChord>,
    pub motion: MotionMode,
    pub focused: bool,
    pub hit_map: HitMap,
    pub empty_state_animation: RefCell<EmptyStateAnimation>,
}

impl AppState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        snapshot: SessionSnapshot,
        server_mode: bool,
        writer: bool,
        theme: Theme,
        workspace_files: Vec<String>,
        history: Vec<String>,
        auto_approve: bool,
        verbose: bool,
    ) -> Self {
        Self {
            snapshot,
            connection: ConnectionState::Connected,
            server_mode,
            writer,
            permission: ApprovalMode::Ask,
            reasoning_effort: "medium".to_owned(),
            reasoning_efforts: Vec::new(),
            effort_before_persistent: None,
            goal: None,
            quality: "balanced".to_owned(),
            agent: None,
            context_used_tokens: 0,
            context_remaining_tokens: 0,
            effective_context_budget_tokens: 0,
            context_window: 0,
            compact_threshold: 0.8,
            usage_input: 0,
            usage_output: 0,
            cost_usd: 0.0,
            items: Vec::new(),
            scroll: 0,
            transcript_page_height: Cell::new(20),
            transcript_text_x: Cell::new(0),
            inline_committed_items: Cell::new(0),
            transcript_cache: RefCell::new(TranscriptCache::default()),
            transcript_images: RefCell::new(ImagePreviewCache::default()),
            follow: true,
            composer: Composer::default(),
            pending_attachments: Vec::new(),
            queue: VecDeque::new(),
            active_turn: None,
            turn_starting: false,
            tool_indices: HashMap::new(),
            projected_item_indices: HashMap::new(),
            streaming_assistant: None,
            streaming_reasoning: None,
            streaming_plan: None,
            modals: VecDeque::new(),
            pending_modals: None,
            overlay: None,
            overlay_return: None,
            model_discovery: None,
            terminal_cols: 80,
            terminal_rows: 24,
            popup: None,
            backtrack: BacktrackState::default(),
            queue_edit: QueueEditState::default(),
            history_next_cursor: None,
            detailed_transcript: false,
            focused_activity: None,
            focused_activity_expanded: false,
            raw_output: false,
            rollout_path: None,
            daemon_info: None,
            daemon_lifecycle: false,
            retained_warnings: Vec::new(),
            notification_settings: NotificationSettings::default(),
            pending_notification: None,
            server_version: String::new(),
            server_features: Vec::new(),
            pending_delete_session: None,
            history_recall_index: None,
            history_recall_draft: String::new(),
            history_search: None,
            next_picker_request_id: 1,
            vim_enabled: false,
            vim_mode: VimMode::Insert,
            vim_operator: None,
            vim_text_scope: None,
            vim_find: None,
            vim_replace_pending: false,
            vim_replace_edits: Vec::new(),
            vim_search: None,
            vim_last_search: None,
            vim_last_change: None,
            vim_change: None,
            vim_count: 0,
            vim_count_deadline: None,
            vim_operator_count: 1,
            vim_register: String::new(),
            vim_register_linewise: false,
            keymap: RuntimeKeymap::defaults(),
            key_pending: Vec::new(),
            motion: MotionMode::Animated,
            focused: true,
            hit_map: HitMap::default(),
            startup: StartupState::new(),
            empty_state_animation: RefCell::new(EmptyStateAnimation::starting()),
            history,
            trust_prompted: HashSet::new(),
            theme,
            status_line: default_status_line(),
            terminal_title: default_terminal_title(),
            fullscreen_transcript: true,
            graphics: attachments::detect_graphics(),
            terminal_cell_px: None,
            workspace_files,
            auto_approve,
            verbose,
            last_ctrl_c: None,
            next_temp_id: 1,
            review_mode: "standard".to_owned(),
            review_base: None,
            review_strict: false,
            review_instructions: None,
            tick: 0,
        }
    }

    pub fn begin_startup(&self) {
        self.startup.begin();
        self.empty_state_animation.borrow_mut().replay();
    }

    pub fn finish_startup(&self) {
        self.startup.finish();
        self.empty_state_animation.borrow_mut().dismiss();
    }

    pub fn initial_actions(&mut self) -> Vec<AppAction> {
        let workspace = self.snapshot.workspace.clone();
        vec![
            self.rpc_action(
                RpcTag::WorkspaceTrustStatus {
                    workspace: workspace.clone(),
                },
                methods::WORKSPACE_TRUST_GET,
                json!({"workspace": workspace}),
            ),
            self.rpc_action(
                RpcTag::Status,
                methods::SESSION_STATUS,
                json!({"session_id": self.snapshot.session_id}),
            ),
            self.rpc_action(
                RpcTag::History,
                methods::SESSION_ITEM_LIST,
                json!({"session_id": self.snapshot.session_id, "limit": 200}),
            ),
            self.rpc_action(
                RpcTag::QueueList {
                    session_id: self.snapshot.session_id.clone(),
                },
                methods::QUEUE_LIST,
                json!({"session_id": self.snapshot.session_id}),
            ),
        ]
    }

    pub fn status_summary(&self) -> String {
        let summary = self.status_surface_text(&self.status_line);
        if self.snapshot.kind == SessionKind::Side {
            if summary.is_empty() {
                "side".to_owned()
            } else {
                format!("side · {summary}")
            }
        } else {
            summary
        }
    }

    pub fn terminal_title_text(&self) -> String {
        let summary = self.status_surface_text(&self.terminal_title);
        let title = if summary.is_empty() {
            "KL".to_owned()
        } else {
            format!("KL · {summary}")
        };
        title
            .chars()
            .filter(|character| !character.is_control())
            .take(200)
            .collect()
    }

    fn status_surface_text(&self, items: &[StatusLineItem]) -> String {
        let mut parts = Vec::new();
        for item in items {
            let Some(text) = self.status_item_text(*item) else {
                continue;
            };
            if !text.is_empty() && !parts.contains(&text) {
                parts.push(text);
            }
        }
        parts.join(" · ")
    }

    fn status_item_text(&self, item: StatusLineItem) -> Option<String> {
        match item {
            StatusLineItem::Model => Some(format!(
                "{}/{}",
                self.snapshot.provider, self.snapshot.model
            )),
            StatusLineItem::Effort => Some(format!("effort {}", self.reasoning_effort)),
            StatusLineItem::Permissions => Some(if self.server_mode && !self.writer {
                "read-only".to_owned()
            } else {
                self.permission.as_str().to_owned()
            }),
            StatusLineItem::Context => Some(if self.context_window > 0 {
                format!(
                    "ctx {}%",
                    ((self.context_used_tokens * 100) / u64::from(self.context_window)).min(100)
                )
            } else {
                "ctx -".to_owned()
            }),
            StatusLineItem::Session => {
                let name = self
                    .snapshot
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned);
                Some(name.unwrap_or_else(|| self.snapshot.session_id.chars().take(8).collect()))
            }
            StatusLineItem::Workspace => {
                let workspace = Path::new(&self.snapshot.workspace);
                Some(
                    workspace
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(str::to_owned)
                        .unwrap_or_else(|| self.snapshot.workspace.clone()),
                )
            }
            StatusLineItem::Goal => self.goal_status_summary(),
            StatusLineItem::Cost => Some(format!("${:.4}", self.cost_usd.max(0.0))),
            StatusLineItem::State => Some(match self.connection {
                ConnectionState::Reconnecting => "reconnecting".to_owned(),
                ConnectionState::Disconnected => "disconnected".to_owned(),
                ConnectionState::Connected if self.active_turn.is_some() => "working".to_owned(),
                ConnectionState::Connected if self.turn_starting => "starting".to_owned(),
                ConnectionState::Connected => "ready".to_owned(),
            }),
        }
    }

    fn queue_notification(&mut self, kind: NotificationKind, priority: u8, message: String) {
        if !notify::should_emit(&self.notification_settings, kind, self.focused) {
            return;
        }
        if self
            .pending_notification
            .as_ref()
            .is_some_and(|pending| pending.priority > priority)
        {
            return;
        }
        self.pending_notification = Some(PendingNotification { priority, message });
    }

    pub fn take_pending_notification(&mut self) -> Option<String> {
        self.pending_notification
            .take()
            .map(|pending| pending.message)
    }

    pub fn handle(&mut self, event: AppEvent) -> Vec<AppAction> {
        match event {
            AppEvent::Terminal(event) => self.handle_terminal(event),
            AppEvent::Core(value) => {
                let actions = self.handle_core(value);
                self.refresh_transcript_overlay();
                actions
            }
            AppEvent::RpcResult { tag, result } => {
                let actions = self.handle_rpc_result(tag, result);
                self.refresh_transcript_overlay();
                actions
            }
            AppEvent::EditorDone(text) => {
                self.vim_change = None;
                self.vim_last_change = None;
                self.composer.set_text(text);
                self.refresh_popup();
                Vec::new()
            }
            AppEvent::ClipboardResult(result) => self.handle_clipboard(result),
            AppEvent::Reconnected(result) => match result {
                Ok(()) => {
                    self.connection = ConnectionState::Connected;
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info("reconnected to core".to_owned()),
                    });
                    let mut actions = vec![
                        self.rpc_action(
                            RpcTag::Status,
                            methods::SESSION_STATUS,
                            json!({"session_id": self.snapshot.session_id}),
                        ),
                        self.rpc_action(
                            RpcTag::QueueList {
                                session_id: self.snapshot.session_id.clone(),
                            },
                            methods::QUEUE_LIST,
                            json!({"session_id": self.snapshot.session_id}),
                        ),
                    ];
                    if let Some(action) = self.terminal_refresh_after_reconnect() {
                        actions.push(action);
                    }
                    self.refresh_transcript_overlay();
                    actions
                }
                Err(error) => {
                    self.connection = ConnectionState::Disconnected;
                    self.record_warning("reconnect", error.clone());
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("reconnect failed: {error}")),
                    });
                    self.refresh_transcript_overlay();
                    Vec::new()
                }
            },
            AppEvent::DaemonRestarted(result) => {
                self.daemon_lifecycle = false;
                match result {
                    Ok(message) => {
                        self.connection = ConnectionState::Connected;
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Info(message),
                        });
                        let mut actions = vec![
                            self.rpc_action(
                                RpcTag::Status,
                                methods::SESSION_STATUS,
                                json!({"session_id": self.snapshot.session_id}),
                            ),
                            self.rpc_action(
                                RpcTag::QueueList {
                                    session_id: self.snapshot.session_id.clone(),
                                },
                                methods::QUEUE_LIST,
                                json!({"session_id": self.snapshot.session_id}),
                            ),
                        ];
                        if let Some(action) = self.terminal_refresh_after_reconnect() {
                            actions.push(action);
                        }
                        self.refresh_transcript_overlay();
                        actions
                    }
                    Err(error) => {
                        self.connection = ConnectionState::Disconnected;
                        self.record_warning("daemon", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("daemon restart failed: {error}")),
                        });
                        self.refresh_transcript_overlay();
                        Vec::new()
                    }
                }
            }
            AppEvent::SessionSwitched { result, writer } => match result {
                Ok(snapshot) => self.switch_to_snapshot(snapshot, writer),
                Err(error) => {
                    self.pending_delete_session = None;
                    self.record_warning("session", error.clone());
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("session switch failed: {error}")),
                    });
                    Vec::new()
                }
            },
            AppEvent::SideSwitched {
                result,
                writer,
                prompt,
            } => match result {
                Ok(snapshot) => {
                    let mut actions = self.switch_to_snapshot(snapshot, writer);
                    if let Some(prompt) = prompt {
                        self.composer.set_text(prompt);
                        actions.extend(self.submit_composer());
                    }
                    actions
                }
                Err(error) => {
                    self.record_warning("side", error.clone());
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("side conversation failed: {error}")),
                    });
                    Vec::new()
                }
            },
            AppEvent::Notice(result) => {
                match result {
                    Ok(text) => self.items.push(ChatItem {
                        kind: ChatItemKind::Info(text),
                    }),
                    Err(error) => {
                        self.record_warning("runtime", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(error),
                        });
                    }
                }
                self.refresh_transcript_overlay();
                Vec::new()
            }
        }
    }

    fn switch_to_snapshot(&mut self, snapshot: SessionSnapshot, writer: bool) -> Vec<AppAction> {
        let workspace_files = index_workspace_files(&snapshot.workspace);
        let mut info = format!(
            "switched to session {} ({})",
            snapshot.session_id, snapshot.workspace
        );
        if snapshot.kind == SessionKind::Side {
            info.push_str(" · side conversation · Ctrl+C returns to parent");
        }
        self.snapshot = snapshot;
        self.workspace_files = workspace_files;
        self.writer = writer;
        self.connection = ConnectionState::Connected;
        self.clear_activity_focus();
        self.items.clear();
        self.items.push(ChatItem {
            kind: ChatItemKind::Info(info),
        });
        self.scroll = 0;
        self.follow = true;
        self.composer.clear();
        self.vim_change = None;
        self.vim_last_change = None;
        self.pending_attachments.clear();
        self.rollout_path = None;
        self.daemon_info = None;
        self.daemon_lifecycle = false;
        self.queue.clear();
        self.active_turn = None;
        self.turn_starting = false;
        self.tool_indices.clear();
        self.projected_item_indices.clear();
        self.streaming_assistant = None;
        self.streaming_reasoning = None;
        self.streaming_plan = None;
        self.modals.clear();
        self.overlay = None;
        self.overlay_return = None;
        self.goal = None;
        self.reasoning_efforts.clear();
        self.effort_before_persistent = None;
        self.popup = None;
        self.backtrack = BacktrackState::default();
        self.queue_edit = QueueEditState::default();
        self.history_next_cursor = None;
        self.history_recall_index = None;
        self.history_recall_draft.clear();
        self.history_search = None;
        self.context_used_tokens = 0;
        self.context_remaining_tokens = 0;
        self.effective_context_budget_tokens = 0;
        self.context_window = 0;
        self.usage_input = 0;
        self.usage_output = 0;
        self.cost_usd = 0.0;
        let mut actions = self.initial_actions();
        if let Some(session_id) = self.pending_delete_session.take() {
            actions.push(AppAction::DeleteSession { session_id });
        }
        actions
    }

    fn rpc_action(&self, tag: RpcTag, method: &'static str, params: Value) -> AppAction {
        AppAction::Rpc {
            tag,
            method,
            params,
        }
    }

    fn queue_list_action(&self) -> AppAction {
        self.rpc_action(
            RpcTag::QueueList {
                session_id: self.snapshot.session_id.clone(),
            },
            methods::QUEUE_LIST,
            json!({"session_id": self.snapshot.session_id}),
        )
    }

    fn queue_run_next_action(&self) -> AppAction {
        self.rpc_action(
            RpcTag::QueueRunNext {
                session_id: self.snapshot.session_id.clone(),
            },
            methods::QUEUE_RUN_NEXT,
            json!({"session_id": self.snapshot.session_id}),
        )
    }

    fn apply_queue(&mut self, entries: Vec<QueuedTurn>) {
        let mut attachments: HashMap<String, Vec<PendingAttachment>> = self
            .queue
            .drain(..)
            .map(|queued| (queued.id, queued.attachments))
            .collect();
        self.queue = entries
            .into_iter()
            .map(|entry| QueuedPrompt {
                attachments: attachments.remove(&entry.id).unwrap_or_default(),
                id: entry.id,
                text: entry.prompt,
                attachment_ids: entry.attachment_ids,
            })
            .collect();
    }

    fn handle_terminal(&mut self, event: Event) -> Vec<AppAction> {
        input::handle_terminal(self, event)
    }

    fn handle_paste(&mut self, text: &str) -> Vec<AppAction> {
        if let Some(modal) = self.modals.front_mut() {
            match modal {
                Modal::Prompt(prompt) => {
                    prompt.input.push_str(text);
                    prompt.error = None;
                }
                Modal::UserInput(input) => {
                    if let Some(question) = input.questions.get(input.index) {
                        if question.options.is_empty() || question.allow_other {
                            input.custom[input.index].push_str(text);
                            input.custom_focus = true;
                        }
                    }
                }
                Modal::Approval(_) | Modal::Permission(_) | Modal::Confirm(_) => {}
            }
            return Vec::new();
        }
        if self.overlay.is_some() {
            return Vec::new();
        }
        self.pasted_text(text)
    }

    fn pasted_text(&mut self, text: &str) -> Vec<AppAction> {
        if let Some(path) = attachments::extract_path_from_paste(text) {
            return self.queue_attachment_from_path(&path);
        }
        let before = self.composer.text.len();
        self.composer.insert_str(text);
        if self.composer.text.len() != before {
            input::record_vim_inserted_text(self, text);
        }
        self.refresh_popup();
        Vec::new()
    }

    fn handle_clipboard(&mut self, result: Result<ClipboardContent, String>) -> Vec<AppAction> {
        match result {
            Ok(ClipboardContent::Image {
                name,
                media_type,
                bytes,
            }) => self.queue_attachment_bytes(name, media_type, bytes),
            Ok(ClipboardContent::Text(text)) => self.pasted_text(&text),
            Err(error) => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!("clipboard paste failed: {error}")),
                });
                Vec::new()
            }
        }
    }

    fn handle_ctrl_c(&mut self) -> Vec<AppAction> {
        if self.active_turn.is_some() || self.turn_starting {
            return self.cancel_active_turn();
        }
        if !self.composer.text.is_empty() {
            self.composer.clear();
            self.popup = None;
            self.last_ctrl_c = None;
            return Vec::new();
        }
        if self.snapshot.kind == SessionKind::Side {
            if let Some(parent_session_id) = self.snapshot.parent_session_id.clone() {
                self.last_ctrl_c = None;
                return vec![AppAction::SwitchSession(parent_session_id)];
            }
        }
        let now = Instant::now();
        if self
            .last_ctrl_c
            .is_some_and(|previous| now.duration_since(previous) <= Duration::from_secs(2))
        {
            return vec![AppAction::Quit];
        }
        self.last_ctrl_c = Some(now);
        self.items.push(ChatItem {
            kind: ChatItemKind::Info("press Ctrl+C again to quit".to_owned()),
        });
        Vec::new()
    }

    fn cancel_active_turn(&mut self) -> Vec<AppAction> {
        if let Some(turn_id) = self.active_turn.clone() {
            vec![AppAction::CancelTurn { turn_id }]
        } else {
            self.turn_starting = false;
            Vec::new()
        }
    }

    fn scroll_up(&mut self, amount: usize) {
        if let Some(overlay) = self.overlay.as_mut() {
            if let Some(transcript) = overlay.transcript.as_mut() {
                transcript.scroll = transcript.scroll.saturating_sub(amount);
                transcript.cursor = transcript.cursor.saturating_sub(amount);
            } else {
                overlay.selected = overlay.selected.saturating_sub(amount);
            }
            return;
        }
        self.follow = false;
        self.scroll = self.scroll.saturating_sub(amount);
        if self.scroll == 0 {
            self.follow = true;
            self.scroll = 0;
        }
    }

    fn scroll_down(&mut self, amount: usize) {
        if let Some(overlay) = self.overlay.as_mut() {
            if let Some(transcript) = overlay.transcript.as_mut() {
                let max = transcript.lines.len().saturating_sub(1);
                transcript.cursor = (transcript.cursor + amount).min(max);
                transcript.scroll = (transcript.scroll + amount).min(max);
            } else {
                overlay.selected =
                    (overlay.selected + amount).min(overlay.items.len().saturating_sub(1));
            }
            return;
        }
        self.scroll = self.scroll.saturating_add(amount);
    }

    fn refresh_popup(&mut self) {
        if self.composer.text.starts_with('/') && !self.composer.text.contains('\n') {
            let prefix = &self.composer.text;
            if prefix.contains(' ') {
                self.popup = None;
                return;
            }
            let query = prefix.to_ascii_lowercase();
            let items = slash_commands()
                .into_iter()
                .filter(|(command, _)| command.starts_with(&query))
                .map(|(command, description)| PopupItem {
                    label: command.to_owned(),
                    insert: command.to_owned(),
                    description: description.to_owned(),
                })
                .collect::<Vec<_>>();
            self.popup = (!items.is_empty()).then_some(Popup {
                kind: PopupKind::Command,
                items,
                selected: 0,
                start_byte: 0,
            });
            return;
        }
        let before = &self.composer.text[..self.composer.cursor];
        let token_start = before
            .char_indices()
            .rev()
            .find(|(_, value)| value.is_whitespace())
            .map(|(index, value)| index + value.len_utf8())
            .unwrap_or(0);
        let token = &before[token_start..];
        let Some(query) = token.strip_prefix('@') else {
            self.popup = None;
            return;
        };
        let query = query.to_ascii_lowercase();
        let items = self
            .workspace_files
            .iter()
            .filter(|path| path.to_ascii_lowercase().contains(&query))
            .take(50)
            .map(|path| PopupItem {
                label: path.clone(),
                insert: format!("@{path}"),
                description: String::new(),
            })
            .collect::<Vec<_>>();
        self.popup = (!items.is_empty()).then_some(Popup {
            kind: PopupKind::File,
            items,
            selected: 0,
            start_byte: token_start,
        });
    }

    fn move_popup(&mut self, delta: isize) {
        let Some(popup) = self.popup.as_mut() else {
            return;
        };
        let count = popup.items.len();
        if count == 0 {
            return;
        }
        popup.selected = if delta < 0 {
            popup.selected.saturating_sub(delta.unsigned_abs())
        } else {
            (popup.selected + delta as usize).min(count - 1)
        };
    }

    fn complete_popup(&mut self) -> bool {
        let Some(popup) = self.popup.clone() else {
            return false;
        };
        let Some(item) = popup.items.get(popup.selected) else {
            return false;
        };
        let end = self.composer.cursor;
        if popup.start_byte <= end && self.composer.text.is_char_boundary(popup.start_byte) {
            self.composer
                .text
                .replace_range(popup.start_byte..end, &item.insert);
            self.composer.cursor = popup.start_byte + item.insert.len();
            if popup.kind == PopupKind::File {
                self.composer.insert_str(" ");
            }
            self.popup = None;
            return true;
        }
        false
    }

    fn submit_composer(&mut self) -> Vec<AppAction> {
        if let Some(popup) = &self.popup {
            if let Some(item) = popup.items.get(popup.selected) {
                if self.composer.text != item.insert {
                    self.complete_popup();
                    return Vec::new();
                }
            }
        }
        let text = self.composer.text.trim().to_owned();
        if text.is_empty() {
            return Vec::new();
        }
        self.finish_startup();
        self.reset_history_recall();
        if text.starts_with('/') {
            self.composer.clear();
            self.vim_change = None;
            self.popup = None;
            self.reset_queue_edit();
            return self.execute_command(&text);
        }
        let Some((text, attachment_ids, attachments)) = self.take_composer_submission() else {
            return Vec::new();
        };
        let mut actions = vec![AppAction::PersistHistory];
        if self.active_turn.is_some() && !self.turn_starting {
            let queued = self.make_queued_prompt(text.clone(), attachment_ids.clone(), attachments);
            actions.push(self.rpc_action(
                RpcTag::TurnSteer {
                    session_id: self.snapshot.session_id.clone(),
                    queued: queued.clone(),
                },
                methods::TURN_STEER,
                json!({
                    "session_id": self.snapshot.session_id,
                    "queue_id": queued.id,
                    "prompt": queued.text,
                    "attachment_ids": queued.attachment_ids,
                }),
            ));
        } else if self.active_turn.is_some() || self.turn_starting {
            let queued = self.make_queued_prompt(text, attachment_ids, attachments);
            self.queue.push_back(queued.clone());
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(format!("queued ({} pending)", self.queue.len())),
            });
            actions.push(self.queue_enqueue_action(queued));
        } else {
            self.turn_starting = true;
            actions.push(AppAction::SendTurn {
                prompt: text,
                attachment_ids,
            });
        }
        actions
    }

    fn queue_composer(&mut self) -> Vec<AppAction> {
        if self.active_turn.is_none() && !self.turn_starting {
            return Vec::new();
        }
        let Some((text, attachment_ids, attachments)) = self.take_composer_submission() else {
            return Vec::new();
        };
        let queued = self.make_queued_prompt(text, attachment_ids, attachments);
        self.queue.push_back(queued.clone());
        self.items.push(ChatItem {
            kind: ChatItemKind::Info(format!("queued ({} pending)", self.queue.len())),
        });
        vec![AppAction::PersistHistory, self.queue_enqueue_action(queued)]
    }

    fn take_composer_submission(
        &mut self,
    ) -> Option<(String, Vec<String>, Vec<PendingAttachment>)> {
        let text = self.composer.text.trim().to_owned();
        if text.is_empty() {
            return None;
        }
        if self
            .pending_attachments
            .iter()
            .any(|attachment| attachment.uploading)
        {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info("wait for attachments to finish uploading".to_owned()),
            });
            return None;
        }
        self.finish_startup();
        self.reset_history_recall();
        let attachments = self.pending_attachments.clone();
        let attachment_ids = attachments
            .iter()
            .filter_map(|attachment| attachment.attachment_id.clone())
            .collect();
        self.pending_attachments.clear();
        self.composer.clear();
        self.vim_change = None;
        self.popup = None;
        self.reset_queue_edit();
        self.record_history(&text);
        Some((text, attachment_ids, attachments))
    }

    fn record_history(&mut self, text: &str) {
        self.history.push(text.to_owned());
        if self.history.len() > MAX_HISTORY {
            let excess = self.history.len() - MAX_HISTORY;
            self.history.drain(..excess);
        }
    }

    fn make_queued_prompt(
        &mut self,
        text: String,
        attachment_ids: Vec<String>,
        attachments: Vec<PendingAttachment>,
    ) -> QueuedPrompt {
        self.next_temp_id = self.next_temp_id.wrapping_add(1);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        QueuedPrompt {
            id: format!("q-{}-{stamp}-{}", std::process::id(), self.next_temp_id),
            text,
            attachment_ids,
            attachments,
        }
    }

    fn queue_enqueue_action(&self, queued: QueuedPrompt) -> AppAction {
        let params = json!({
            "session_id": self.snapshot.session_id,
            "id": queued.id.clone(),
            "prompt": queued.text.clone(),
            "attachment_ids": queued.attachment_ids.clone(),
        });
        self.rpc_action(
            RpcTag::QueueEnqueue {
                session_id: self.snapshot.session_id.clone(),
                queued,
            },
            methods::QUEUE_ENQUEUE,
            params,
        )
    }

    fn toggle_vim_mode(&mut self) {
        self.vim_enabled = !self.vim_enabled;
        self.vim_mode = VimMode::Insert;
        self.vim_operator = None;
        self.vim_text_scope = None;
        self.vim_find = None;
        self.vim_replace_pending = false;
        self.vim_replace_edits.clear();
        self.vim_search = None;
        self.vim_last_search = None;
        self.vim_last_change = None;
        self.vim_change = None;
        self.vim_count = 0;
        self.vim_count_deadline = None;
        self.vim_operator_count = 1;
        self.items.push(ChatItem {
            kind: ChatItemKind::Info(format!(
                "vim mode {}",
                if self.vim_enabled {
                    "enabled"
                } else {
                    "disabled"
                }
            )),
        });
    }

    fn execute_command(&mut self, text: &str) -> Vec<AppAction> {
        let (command, args) = match text.split_once(char::is_whitespace) {
            Some((command, args)) => (command, args.trim()),
            None => (text, ""),
        };
        if let Some(actions) = self.handle_side_command(command, args) {
            return actions;
        }
        match command {
            "/exit" | "/quit" => vec![AppAction::Quit],
            "/help" => self.open_overlay(OverlayKind::Help),
            "/keymap" => self.open_keymap_overlay(),
            "/status" => self.open_overlay(OverlayKind::Status),
            "/cost" => self.open_overlay(OverlayKind::Status),
            "/context" => self.open_overlay(OverlayKind::Context),
            "/new-context" => self.command_new_context(),
            "/sessions" | "/resume" => {
                if matches!(args, "fork" | "--fork") {
                    self.open_session_picker(SessionPickerMode::Fork)
                } else {
                    self.open_session_picker(SessionPickerMode::Resume)
                }
            }
            "/search" => self.open_session_search(args),
            "/model" => self.open_overlay(OverlayKind::Models),
            "/provider" => self.open_overlay(OverlayKind::Providers),
            "/auth" => self.command_auth(args),
            "/permissions" => self.command_permissions(args),
            "/plan" => self.command_plan(args),
            "/goal" => self.command_goal(args),
            "/persistent" => self.command_persistent(args),
            "/recap" => self.open_overlay(OverlayKind::Recap),
            "/memory" => self.command_memory(args),
            "/skills" => self.open_overlay(OverlayKind::Skills),
            "/plugins" => self.open_overlay(OverlayKind::Plugins),
            "/mcp" => self.open_overlay(OverlayKind::Mcp),
            "/hooks" => self.open_overlay(OverlayKind::Hooks),
            "/agents" => self.open_agent_center(),
            "/subagents" => self.open_subagents_overlay(),
            "/subagent" => {
                if args.trim().is_empty() {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info("usage: /subagent <prompt>".to_owned()),
                    });
                    Vec::new()
                } else {
                    let parent_session_id = self.snapshot.session_id.clone();
                    vec![self.rpc_action(
                        RpcTag::SubagentAction {
                            label: "subagent spawned".to_owned(),
                            open_overlay: true,
                        },
                        methods::SUBAGENT_SPAWN,
                        json!({
                            "parent_session_id": parent_session_id,
                            "prompt": args,
                        }),
                    )]
                }
            }
            "/presets" => self.open_overlay(OverlayKind::Agents),
            "/pwd" => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Info(format!("workspace: {}", self.snapshot.workspace)),
                });
                Vec::new()
            }
            "/ps" => self.open_overlay(OverlayKind::Ps),
            "/stop" => {
                let session_id = self.snapshot.session_id.clone();
                vec![self.rpc_action(
                    RpcTag::ProcessClean {
                        session_id: session_id.clone(),
                    },
                    methods::PROCESS_CLEAN,
                    json!({"session_id": session_id}),
                )]
            }
            "/cd" => self.command_cd(args),
            "/diff" => self.command_diff(args),
            "/worktree" => self.command_worktree(args),
            "/review" => {
                self.review_instructions = (!args.is_empty()).then(|| args.to_owned());
                self.open_overlay(OverlayKind::Review)
            }
            "/audit" => self.open_overlay(OverlayKind::Audit),
            "/config" => self.open_agent_config_overlay(),
            "/debug-config" => self.open_overlay(OverlayKind::Config),
            "/vim" => {
                self.toggle_vim_mode();
                Vec::new()
            }
            "/theme" => self.command_theme(args),
            "/tui" => self.command_tui_mode(args),
            "/statusline" => self.command_status_surface(SurfaceTarget::StatusLine, args),
            "/title" => self.command_status_surface(SurfaceTarget::TerminalTitle, args),
            "/raw" => self.command_raw(args),
            "/features" => self.open_overlay(OverlayKind::Features),
            "/daemon" => self.open_overlay(OverlayKind::Daemon),
            "/warnings" => self.open_overlay(OverlayKind::Warnings),
            "/archive" => self.command_archive(),
            "/delete" => self.command_delete(),
            "/rollout" => self.command_rollout(),
            "/mention" => self.command_mention(args),
            "/export" => self.command_export(args),
            "/attach" => {
                if args.is_empty() {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info("usage: /attach <path>".to_owned()),
                    });
                    Vec::new()
                } else {
                    let path = resolve_workspace_path(&self.snapshot.workspace, args);
                    self.queue_attachment_from_path(&path)
                }
            }
            "/compact" => vec![self.rpc_action(
                RpcTag::Action("session compacted".to_owned()),
                methods::SESSION_COMPACT,
                json!({"session_id": self.snapshot.session_id}),
            )],
            "/fork" => vec![AppAction::ForkSession(
                (!args.is_empty()).then(|| args.to_owned()),
            )],
            "/new" => vec![AppAction::CreateSession],
            "/rename" => {
                if args.is_empty() {
                    self.modals.push_back(Modal::Prompt(PromptModal {
                        kind: PromptKind::Rename,
                        title: "Rename session".to_owned(),
                        input: String::new(),
                        cursor: 0,
                        mask: false,
                        error: None,
                    }));
                    Vec::new()
                } else {
                    vec![self.rpc_action(
                        RpcTag::Action("session renamed".to_owned()),
                        methods::SESSION_RENAME,
                        json!({"session_id": self.snapshot.session_id, "name": args}),
                    )]
                }
            }
            "/effort" => self.command_effort(args),
            "/clear" => {
                self.clear_activity_focus();
                self.items.clear();
                self.scroll = 0;
                self.follow = true;
                self.scroll = 0;
                Vec::new()
            }
            "/init" => {
                let force = args
                    .split_whitespace()
                    .any(|arg| matches!(arg, "force" | "--force"));
                vec![self.rpc_action(
                    RpcTag::WorkspaceInit,
                    methods::WORKSPACE_INIT,
                    json!({ "force": force }),
                )]
            }
            "/transcript" => self.open_transcript(),
            "/history" => self.open_history_search(),
            "/copy" => self.open_copy_picker(),
            "/queue" => {
                let text = if self.queue.is_empty() {
                    "queue is empty".to_owned()
                } else {
                    self.queue
                        .iter()
                        .enumerate()
                        .map(|(index, item)| format!("{}. {}", index + 1, item.text))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                self.items.push(ChatItem {
                    kind: ChatItemKind::Info(text),
                });
                Vec::new()
            }
            other => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!("unknown command: {other}")),
                });
                Vec::new()
            }
        }
    }

    fn command_export(&mut self, args: &str) -> Vec<AppAction> {
        let requested = (!args.trim().is_empty()).then(|| args.trim());
        match export_output_path(
            &self.snapshot.workspace,
            &self.snapshot.session_id,
            requested,
        ) {
            Ok(path) => vec![AppAction::ExportMarkdown {
                path,
                content: self.export_markdown(),
            }],
            Err(error) => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!("export failed: {error}")),
                });
                Vec::new()
            }
        }
    }

    fn command_cd(&mut self, args: &str) -> Vec<AppAction> {
        let path = if args.trim().is_empty() {
            "~"
        } else {
            args.trim()
        };
        let session_id = self.snapshot.session_id.clone();
        vec![self.rpc_action(
            RpcTag::SessionCd {
                session_id: session_id.clone(),
            },
            methods::SESSION_CD,
            json!({"session_id": session_id, "path": path}),
        )]
    }

    fn command_worktree(&mut self, args: &str) -> Vec<AppAction> {
        let mut parts = args.split_whitespace();
        let action = parts.next().unwrap_or("list");
        let name = parts.collect::<Vec<_>>().join(" ");
        match action {
            "list" if name.is_empty() => self.open_overlay(OverlayKind::Worktree),
            "create" if name.is_empty() => {
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::WorktreeCreate,
                    title: "Create worktree (name)".to_owned(),
                    input: String::new(),
                    cursor: 0,
                    mask: false,
                    error: None,
                }));
                Vec::new()
            }
            "create" => vec![self.worktree_rpc(WorkspaceWorktreeAction::Create, Some(name), false)],
            "remove" if !name.is_empty() => {
                self.modals.push_back(Modal::Confirm(ConfirmModal {
                    title: "Remove worktree".to_owned(),
                    message: format!(
                        "Remove managed worktree {name}? Uncommitted changes in it will be discarded."
                    ),
                    confirm_label: "Remove".to_owned(),
                    action: ConfirmAction::WorktreeRemove { name },
                    selected: 0,
                    dangerous: true,
                }));
                Vec::new()
            }
            _ => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(
                        "usage: /worktree [list|create <name>|remove <name>]".to_owned(),
                    ),
                });
                Vec::new()
            }
        }
    }

    fn worktree_rpc(
        &self,
        action: WorkspaceWorktreeAction,
        name: Option<String>,
        refresh_overlay: bool,
    ) -> AppAction {
        let mut params = json!({
            "session_id": self.snapshot.session_id,
            "action": action,
        });
        if let Some(name) = name {
            params["name"] = json!(name);
        }
        self.rpc_action(
            RpcTag::Worktree {
                action,
                refresh_overlay,
            },
            methods::WORKSPACE_WORKTREE,
            params,
        )
    }

    fn command_diff(&mut self, args: &str) -> Vec<AppAction> {
        let mut params = json!({"session_id": self.snapshot.session_id});
        if !args.trim().is_empty() {
            params["base"] = json!(args.trim());
        }
        self.overlay = Some(Overlay::loading(OverlayKind::Diff));
        vec![self.rpc_action(
            RpcTag::Overlay(OverlayKind::Diff),
            methods::WORKSPACE_DIFF,
            params,
        )]
    }

    fn command_raw(&mut self, args: &str) -> Vec<AppAction> {
        let mode = args.trim().to_ascii_lowercase();
        if mode == "status" {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(if self.raw_output {
                    "Raw output mode on.".to_owned()
                } else {
                    "Raw output mode off.".to_owned()
                }),
            });
            return Vec::new();
        }
        let enabled = match mode.as_str() {
            "" => !self.raw_output,
            "on" => true,
            "off" => false,
            _ => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error("usage: /raw [on|off|status]".to_owned()),
                });
                return Vec::new();
            }
        };
        self.raw_output = enabled;
        self.items.push(ChatItem {
            kind: ChatItemKind::Info(if enabled {
                "Raw output mode on: transcript text is shown for clean terminal selection."
                    .to_owned()
            } else {
                "Raw output mode off: rich transcript rendering restored.".to_owned()
            }),
        });
        Vec::new()
    }

    fn command_mention(&mut self, args: &str) -> Vec<AppAction> {
        let args = args.trim();
        let text = if args.is_empty() {
            "@".to_owned()
        } else {
            format!("@{args}")
        };
        self.composer.insert_str(&text);
        self.refresh_popup();
        Vec::new()
    }

    fn command_rollout(&mut self) -> Vec<AppAction> {
        let text = match &self.rollout_path {
            Some(path) => format!("Current rollout path: {path}"),
            None => "Rollout path is not available yet.".to_owned(),
        };
        self.items.push(ChatItem {
            kind: ChatItemKind::Info(text),
        });
        Vec::new()
    }

    fn command_archive(&mut self) -> Vec<AppAction> {
        if self.active_turn.is_some() || self.turn_starting {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(
                    "stop or cancel the active turn before archiving the session".to_owned(),
                ),
            });
            return Vec::new();
        }
        self.modals.push_back(Modal::Confirm(ConfirmModal {
            title: "Archive session".to_owned(),
            message: format!(
                "Archive session {}? You can restore it from the session picker.",
                self.snapshot.session_id
            ),
            confirm_label: "Archive".to_owned(),
            action: ConfirmAction::ArchiveCurrent,
            selected: 0,
            dangerous: false,
        }));
        Vec::new()
    }

    fn command_new_context(&mut self) -> Vec<AppAction> {
        if self.active_turn.is_some() || self.turn_starting {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(
                    "stop or cancel the active turn before starting a new context window"
                        .to_owned(),
                ),
            });
            return Vec::new();
        }
        self.modals.push_back(Modal::Confirm(ConfirmModal {
            title: "New context window".to_owned(),
            message: "Start a fresh model context window? Previous messages stay in session history and the rollout."
                .to_owned(),
            confirm_label: "Start".to_owned(),
            action: ConfirmAction::NewContext,
            selected: 0,
            dangerous: false,
        }));
        Vec::new()
    }

    fn command_delete(&mut self) -> Vec<AppAction> {
        if self.active_turn.is_some() || self.turn_starting {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(
                    "stop or cancel the active turn before deleting the session".to_owned(),
                ),
            });
            return Vec::new();
        }
        self.modals.push_back(Modal::Confirm(ConfirmModal {
            title: "Delete session".to_owned(),
            message: format!(
                "Permanently delete session {}? This cannot be undone. A new empty session will be opened first.",
                self.snapshot.session_id
            ),
            confirm_label: "Delete".to_owned(),
            action: ConfirmAction::DeleteCurrent,
            selected: 0,
            dangerous: true,
        }));
        Vec::new()
    }

    fn command_auth(&mut self, args: &str) -> Vec<AppAction> {
        let mut parts = args.split_whitespace();
        let Some(provider) = parts.next() else {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info("usage: /auth <provider> [api-key]".to_owned()),
            });
            return Vec::new();
        };
        if let Some(key) = parts.next() {
            return vec![self.rpc_action(
                RpcTag::Action(format!("API key saved for {provider}")),
                methods::PROVIDER_SET_API_KEY,
                json!({"id": provider, "key": key}),
            )];
        }
        self.modals.push_back(Modal::Prompt(PromptModal {
            kind: PromptKind::AuthKey(provider.to_owned()),
            title: format!("API key for {provider}"),
            input: String::new(),
            cursor: 0,
            mask: true,
            error: None,
        }));
        Vec::new()
    }

    fn command_plan(&mut self, args: &str) -> Vec<AppAction> {
        self.agent = Some("plan".to_owned());
        let mut actions = vec![AppAction::SetAgent(Some("plan".to_owned()))];
        if args.trim().is_empty() {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(
                    "plan mode: agent preset `plan` active (read-only)".to_owned(),
                ),
            });
            return actions;
        }
        self.composer.set_text(args.trim().to_owned());
        if self.active_turn.is_some() || self.turn_starting {
            actions.extend(self.queue_composer());
        } else {
            actions.extend(self.submit_composer());
        }
        actions
    }

    fn command_permissions(&mut self, args: &str) -> Vec<AppAction> {
        if args.is_empty() {
            return self.open_overlay(OverlayKind::Permissions);
        }
        let Some(mode) = parse_approval_mode(args) else {
            self.items.push(ChatItem {
                kind: ChatItemKind::Error(format!("unknown permission mode: {args}")),
            });
            return Vec::new();
        };
        vec![self.rpc_action(
            RpcTag::SetPermission { mode },
            methods::PERMISSIONS_SET,
            json!({"approval_mode": mode}),
        )]
    }

    fn command_memory(&mut self, args: &str) -> Vec<AppAction> {
        let mut parts = args.split_whitespace();
        match parts.next() {
            None | Some("list") => self.open_overlay(OverlayKind::Memory),
            Some("read") => {
                let Some(name) = parts.next() else {
                    return Vec::new();
                };
                let (scope, name) = split_memory_scope(name);
                vec![self.rpc_action(
                    RpcTag::Detail(OverlayKind::Memory),
                    methods::MEMORY_READ,
                    json!({"session_id": self.snapshot.session_id, "name": name, "scope": scope}),
                )]
            }
            Some("delete") => {
                let Some(name) = parts.next() else {
                    return Vec::new();
                };
                let (scope, name) = split_memory_scope(name);
                vec![self.rpc_action(
                    RpcTag::Action("memory deleted".to_owned()),
                    methods::MEMORY_DELETE,
                    json!({"session_id": self.snapshot.session_id, "name": name, "scope": scope}),
                )]
            }
            Some("write") => {
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::MemoryWrite,
                    title: "Memory write (name|content)".to_owned(),
                    input: String::new(),
                    cursor: 0,
                    mask: false,
                    error: None,
                }));
                Vec::new()
            }
            Some(_) => self.open_overlay(OverlayKind::Memory),
        }
    }

    fn command_theme(&mut self, args: &str) -> Vec<AppAction> {
        if args.is_empty() {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(
                    "themes: codex, light, solarized, mono (set ~/.kl/tui.toml for colors)"
                        .to_owned(),
                ),
            });
            return Vec::new();
        }
        if let Some(theme) = crate::theme::builtin(args) {
            self.theme = theme;
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(format!("theme: {}", self.theme.name)),
            });
        } else {
            self.items.push(ChatItem {
                kind: ChatItemKind::Error(format!("unknown theme: {args}")),
            });
        }
        Vec::new()
    }

    fn command_status_surface(&mut self, target: SurfaceTarget, args: &str) -> Vec<AppAction> {
        if args.trim().is_empty() {
            return self.open_status_surface_overlay(target.kind());
        }
        let items = if args.trim().eq_ignore_ascii_case("default") {
            match target {
                SurfaceTarget::StatusLine => default_status_line(),
                SurfaceTarget::TerminalTitle => default_terminal_title(),
            }
        } else {
            match parse_status_items(args) {
                Ok(items) => items,
                Err(message) => {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(message),
                    });
                    return Vec::new();
                }
            }
        };
        match target {
            SurfaceTarget::StatusLine => self.status_line = items,
            SurfaceTarget::TerminalTitle => self.terminal_title = items,
        }
        let label = match target {
            SurfaceTarget::StatusLine => "status line",
            SurfaceTarget::TerminalTitle => "terminal title",
        };
        let items = match target {
            SurfaceTarget::StatusLine => &self.status_line,
            SurfaceTarget::TerminalTitle => &self.terminal_title,
        };
        self.items.push(ChatItem {
            kind: ChatItemKind::Info(if items.is_empty() {
                format!("{label} cleared")
            } else {
                format!(
                    "{label}: {}",
                    items
                        .iter()
                        .map(|item| item.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }),
        });
        vec![AppAction::SaveUiPreferences {
            status_line: self.status_line.clone(),
            terminal_title: self.terminal_title.clone(),
        }]
    }

    fn command_effort(&mut self, args: &str) -> Vec<AppAction> {
        let levels = self.available_efforts();
        let next = if args.is_empty() {
            let index = levels
                .iter()
                .position(|level| level == &self.reasoning_effort)
                .map(|index| (index + 1) % levels.len())
                .unwrap_or_else(|| {
                    levels
                        .iter()
                        .position(|level| level == "medium")
                        .unwrap_or(0)
                });
            levels[index].clone()
        } else if levels.iter().any(|level| level == args) {
            args.to_owned()
        } else {
            self.items.push(ChatItem {
                kind: ChatItemKind::Error(format!(
                    "unknown effort {args}; use {}",
                    levels.join("|")
                )),
            });
            return Vec::new();
        };
        self.apply_effort(next)
    }

    fn step_effort(&mut self, increase: bool) -> Vec<AppAction> {
        let levels = self.available_efforts();
        let current = levels
            .iter()
            .position(|level| level == &self.reasoning_effort)
            .or_else(|| levels.iter().position(|level| level == "medium"))
            .unwrap_or(0);
        let next = if increase {
            current.checked_add(1).and_then(|index| levels.get(index))
        } else {
            current.checked_sub(1).and_then(|index| levels.get(index))
        };
        let Some(next) = next.cloned() else {
            let level = levels.get(current).cloned().unwrap_or_default();
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(format!(
                    "reasoning effort is already at the {} level ({level})",
                    if increase { "highest" } else { "lowest" }
                )),
            });
            return Vec::new();
        };
        self.apply_effort(next)
    }

    fn apply_effort(&mut self, next: String) -> Vec<AppAction> {
        if next == "persistent" {
            if self.reasoning_effort != "persistent" {
                self.effort_before_persistent = Some(self.reasoning_effort.clone());
            }
        } else {
            self.effort_before_persistent = None;
        }
        self.reasoning_effort = next.clone();
        self.items.push(ChatItem {
            kind: ChatItemKind::Info(format!("reasoning effort: {next}")),
        });
        vec![AppAction::SetEffort(Some(next))]
    }

    fn queue_attachment_from_path(&mut self, path: &Path) -> Vec<AppAction> {
        match attachments::prepare_file(path) {
            Ok((name, media_type, bytes)) => self.queue_attachment_bytes(name, media_type, bytes),
            Err(error) => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(error),
                });
                Vec::new()
            }
        }
    }

    fn queue_attachment_bytes(
        &mut self,
        name: String,
        media_type: String,
        bytes: Vec<u8>,
    ) -> Vec<AppAction> {
        let temp_id = self.next_temp_id;
        self.next_temp_id += 1;
        let kind = attachments::kind_for_media(&media_type);
        let preview = (kind == AttachmentKind::Image)
            .then(|| {
                attachments::build_image_preview(
                    self.graphics,
                    &bytes,
                    0x4b00_0000 | (temp_id as u32 & 0x00ff_ffff),
                    self.terminal_cell_px,
                )
            })
            .flatten();
        self.pending_attachments.push(PendingAttachment {
            temp_id,
            name: name.clone(),
            media_type: media_type.clone(),
            kind,
            byte_len: bytes.len() as u64,
            attachment_id: None,
            uploading: true,
            preview,
        });
        vec![AppAction::UploadBytes {
            temp_id,
            name,
            media_type,
            bytes,
        }]
    }

    fn cycle_permissions(&mut self) -> Vec<AppAction> {
        self.step_permissions(true)
    }

    fn step_permissions(&mut self, forward: bool) -> Vec<AppAction> {
        let index = APPROVAL_CYCLE
            .iter()
            .position(|mode| *mode == self.permission)
            .unwrap_or(0);
        let next = if forward {
            (index + 1) % APPROVAL_CYCLE.len()
        } else {
            (index + APPROVAL_CYCLE.len() - 1) % APPROVAL_CYCLE.len()
        };
        let mode = APPROVAL_CYCLE[next];
        vec![self.rpc_action(
            RpcTag::SetPermission { mode },
            methods::PERMISSIONS_SET,
            json!({"approval_mode": mode}),
        )]
    }

    fn open_agent_config_overlay(&mut self) -> Vec<AppAction> {
        self.overlay = Some(Overlay::loading(OverlayKind::Config));
        vec![self.rpc_action(
            RpcTag::Overlay(OverlayKind::Config),
            methods::AGENT_CONFIG_GET,
            json!({}),
        )]
    }

    fn open_overlay(&mut self, kind: OverlayKind) -> Vec<AppAction> {
        if kind == OverlayKind::Sessions {
            return self.open_session_picker(SessionPickerMode::Resume);
        }
        if kind == OverlayKind::AgentCenter {
            return self.open_agent_center();
        }
        if kind == OverlayKind::Subagents {
            return self.open_subagents_overlay();
        }
        if matches!(kind, OverlayKind::StatusLine | OverlayKind::TerminalTitle) {
            return self.open_status_surface_overlay(kind);
        }
        if kind == OverlayKind::TuiMode {
            return self.open_tui_mode_overlay();
        }
        if kind == OverlayKind::Models {
            self.model_discovery = None;
        }
        let mut overlay = Overlay::loading(kind);
        let action = match kind {
            OverlayKind::Help => {
                overlay.loading = false;
                overlay.detail = Some(help_text().to_owned());
                overlay.footer = "Esc close".to_owned();
                None
            }
            OverlayKind::Sessions => None,
            OverlayKind::AgentCenter => None,
            OverlayKind::Subagents => None,
            OverlayKind::Models => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::PROVIDER_LIST, json!({})))
            }
            OverlayKind::Providers => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::PROVIDER_LIST, json!({})))
            }
            OverlayKind::Permissions => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::PERMISSIONS_GET, json!({})))
            }
            OverlayKind::Recap => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::SESSION_RECAP,
                json!({"session_id": self.snapshot.session_id}),
            )),
            OverlayKind::Memory => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::MEMORY_LIST,
                json!({"session_id": self.snapshot.session_id}),
            )),
            OverlayKind::Skills => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::SKILL_LIST,
                json!({"session_id": self.snapshot.session_id}),
            )),
            OverlayKind::Plugins => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::PLUGIN_LIST, json!({})))
            }
            OverlayKind::Mcp => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::MCP_INSPECT, json!({})))
            }
            OverlayKind::Agents => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::AGENT_LIST, json!({})))
            }
            OverlayKind::Hooks => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::HOOK_LIST, json!({})))
            }
            OverlayKind::Review => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::REVIEW_RUN,
                review_params(self),
            )),
            OverlayKind::Audit => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::AUDIT_TAIL,
                json!({"limit": 100}),
            )),
            OverlayKind::Config => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::CONFIG_GET, json!({})))
            }
            OverlayKind::Status => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::SESSION_STATUS,
                json!({"session_id": self.snapshot.session_id}),
            )),
            OverlayKind::Context => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::SESSION_CONTEXT,
                json!({"session_id": self.snapshot.session_id}),
            )),
            OverlayKind::Goal => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::SESSION_GOAL_GET,
                json!({"session_id": self.snapshot.session_id}),
            )),
            OverlayKind::Ps => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::PROCESS_LIST,
                json!({
                    "session_id": self.snapshot.session_id,
                    "include_finished": true
                }),
            )),
            OverlayKind::Features => {
                overlay.loading = false;
                overlay.items = self
                    .server_features
                    .iter()
                    .map(|feature| OverlayItem {
                        label: feature.clone(),
                        detail: "advertised by the Core handshake".to_owned(),
                        data: json!({"feature": feature}),
                    })
                    .collect();
                overlay.detail = Some(if self.server_version.is_empty() {
                    format!("{} Core feature(s) advertised", overlay.items.len())
                } else {
                    format!(
                        "Core {} · {} handshake feature(s)",
                        self.server_version,
                        overlay.items.len()
                    )
                });
                overlay.footer = "↑↓ browse · r refresh · Esc close".to_owned();
                None
            }
            OverlayKind::Daemon => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::SERVER_INFO, json!({})))
            }
            OverlayKind::Warnings => {
                Some(self.rpc_action(RpcTag::Overlay(kind), methods::DOCTOR, json!({})))
            }
            OverlayKind::Worktree => Some(self.rpc_action(
                RpcTag::Overlay(kind),
                methods::WORKSPACE_WORKTREE,
                json!({"session_id": self.snapshot.session_id, "action": "list"}),
            )),
            OverlayKind::Diff
            | OverlayKind::Transcript
            | OverlayKind::History
            | OverlayKind::Copy
            | OverlayKind::Keymap
            | OverlayKind::Terminal
            | OverlayKind::SessionSearch
            | OverlayKind::StatusLine
            | OverlayKind::TerminalTitle
            | OverlayKind::TuiMode => None,
        };
        overlay.footer = overlay_footer(kind).to_owned();
        self.overlay = Some(overlay);
        action.into_iter().collect()
    }

    fn command_tui_mode(&mut self, args: &str) -> Vec<AppAction> {
        if !args.trim().is_empty() {
            self.items.push(ChatItem {
                kind: ChatItemKind::Error("usage: /tui".to_owned()),
            });
            return Vec::new();
        }
        self.open_tui_mode_overlay()
    }

    fn open_tui_mode_overlay(&mut self) -> Vec<AppAction> {
        let mut overlay = Overlay::loading(OverlayKind::TuiMode);
        overlay.loading = false;
        overlay.items = vec![
            OverlayItem {
                label: "Scrollback".to_owned(),
                detail: "Native terminal copy, paste and scrollback".to_owned(),
                data: json!({
                    "fullscreen": false,
                    "current": !self.fullscreen_transcript,
                }),
            },
            OverlayItem {
                label: "Fullscreen".to_owned(),
                detail: "Scroll within KL's fullscreen view".to_owned(),
                data: json!({
                    "fullscreen": true,
                    "current": self.fullscreen_transcript,
                }),
            },
        ];
        overlay.selected = usize::from(self.fullscreen_transcript);
        overlay.detail = Some("Restart to apply. Launch overrides still apply.".to_owned());
        overlay.footer = "↑↓ choose · Enter save · Esc close".to_owned();
        self.overlay = Some(overlay);
        Vec::new()
    }

    fn handle_tui_mode_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> (bool, Vec<AppAction>) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => (false, Vec::new()),
            KeyCode::Up => {
                overlay.selected = overlay.selected.saturating_sub(1);
                (true, Vec::new())
            }
            KeyCode::Down => {
                overlay.selected =
                    (overlay.selected + 1).min(overlay.items.len().saturating_sub(1));
                (true, Vec::new())
            }
            KeyCode::Home => {
                overlay.selected = 0;
                (true, Vec::new())
            }
            KeyCode::End => {
                overlay.selected = overlay.items.len().saturating_sub(1);
                (true, Vec::new())
            }
            KeyCode::Enter => {
                let enabled = overlay
                    .items
                    .get(overlay.selected)
                    .and_then(|item| item.data.get("fullscreen"))
                    .and_then(Value::as_bool)
                    .unwrap_or(self.fullscreen_transcript);
                (false, vec![AppAction::SaveFullscreenTranscript { enabled }])
            }
            _ => (true, Vec::new()),
        }
    }

    fn open_status_surface_overlay(&mut self, kind: OverlayKind) -> Vec<AppAction> {
        let selected = match kind {
            OverlayKind::StatusLine => &self.status_line,
            OverlayKind::TerminalTitle => &self.terminal_title,
            _ => return Vec::new(),
        };
        let mut overlay = Overlay::loading(kind);
        overlay.loading = false;
        overlay.items = StatusLineItem::ALL
            .into_iter()
            .map(|item| OverlayItem {
                label: item.label().to_owned(),
                detail: item.description().to_owned(),
                data: json!({
                    "item": item.as_str(),
                    "enabled": selected.contains(&item),
                }),
            })
            .collect();
        overlay.detail = Some("Space toggles · Enter saves · Esc cancels".to_owned());
        overlay.footer = "↑↓ choose · Space toggle · Enter save · Esc close".to_owned();
        self.overlay = Some(overlay);
        Vec::new()
    }

    fn open_keymap_overlay(&mut self) -> Vec<AppAction> {
        let mut overlay = Overlay::loading(OverlayKind::Keymap);
        overlay.loading = false;
        overlay.footer = "Up/Down browse | Esc close | edit tui.toml to remap".to_owned();
        overlay.items = self
            .keymap
            .summary()
            .into_iter()
            .map(|(context, action, bindings)| OverlayItem {
                label: format!("{context:<10} {action}"),
                detail: bindings,
                data: Value::Null,
            })
            .collect();
        self.overlay = Some(overlay);
        Vec::new()
    }

    fn open_history_search(&mut self) -> Vec<AppAction> {
        let mut overlay = Overlay::loading(OverlayKind::History);
        overlay.loading = false;
        overlay.footer =
            "type to search all sessions ? ?? choose ? enter insert ? esc close".to_owned();
        overlay.items = history_items(&self.history, "");
        overlay.selected = overlay.items.len().saturating_sub(1);
        self.overlay = Some(overlay);
        vec![AppAction::SearchPromptHistory {
            query: String::new(),
            cursor: None,
            limit: 50,
            append: false,
        }]
    }

    fn daemon_socket(&self) -> Option<String> {
        self.daemon_info
            .as_ref()
            .filter(|info| matches!(info.transport.as_str(), "named-pipe" | "unix-socket"))
            .map(|info| info.endpoint.clone())
    }

    fn record_warning(&mut self, source: &str, message: impl Into<String>) {
        let message = message.into();
        if message.trim().is_empty() {
            return;
        }
        if let Some(existing) = self
            .retained_warnings
            .iter_mut()
            .find(|warning| warning.source == source && warning.message == message)
        {
            existing.count = existing.count.saturating_add(1);
            return;
        }
        if self.retained_warnings.len() >= 100 {
            self.retained_warnings.remove(0);
        }
        self.retained_warnings.push(RetainedWarning {
            source: source.to_owned(),
            message,
            count: 1,
        });
    }

    fn reset_history_recall(&mut self) {
        self.history_recall_index = None;
        self.history_recall_draft.clear();
    }

    fn copy_last_response(&mut self) -> Vec<AppAction> {
        let text = self.items.iter().rev().find_map(|item| match &item.kind {
            ChatItemKind::Assistant(text) if !text.is_empty() => Some(text.clone()),
            _ => None,
        });
        match text {
            Some(text) => vec![AppAction::CopyText(text)],
            None => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Info("no assistant response to copy".to_owned()),
                });
                Vec::new()
            }
        }
    }

    fn handle_modal_key(&mut self, key: KeyEvent) -> Vec<AppAction> {
        let Some(mut modal) = self.modals.pop_front() else {
            return Vec::new();
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match &mut modal {
            Modal::Approval(approval) => match key.code {
                KeyCode::Esc if approval.fullscreen => {
                    approval.fullscreen = false;
                    approval.detail_scroll = 0;
                }
                KeyCode::Esc | KeyCode::Char('n' | 'c') => {
                    return self.cancel_approval_or_deny(approval);
                }
                KeyCode::Char('d') => {
                    return self.answer_approval(approval, ApprovalDecision::Deny);
                }
                KeyCode::Char('y') => {
                    return self.answer_approval(approval, ApprovalDecision::Allow);
                }
                KeyCode::Char('p') if approval.prefix().is_some() => {
                    return self.answer_approval(approval, ApprovalDecision::AllowPrefix);
                }
                KeyCode::Char('a' | 's') => {
                    return self.answer_approval(approval, ApprovalDecision::AllowSession);
                }
                KeyCode::Left | KeyCode::BackTab => {
                    approval.selected = approval.selected.saturating_sub(1);
                }
                KeyCode::Right | KeyCode::Tab => {
                    approval.selected =
                        (approval.selected + 1).min(approval.option_count().saturating_sub(1));
                }
                KeyCode::PageUp if approval.fullscreen => {
                    approval.detail_scroll = approval.detail_scroll.saturating_sub(10);
                }
                KeyCode::PageDown if approval.fullscreen => {
                    approval.detail_scroll = approval.detail_scroll.saturating_add(10);
                }
                KeyCode::Enter => {
                    if approval.cancel_for_index(approval.selected) {
                        return self.cancel_approval_or_deny(approval);
                    }
                    let decision = approval.decision_for_index(approval.selected);
                    return self.answer_approval(approval, decision);
                }
                _ => {}
            },
            Modal::Permission(permission) => match key.code {
                KeyCode::Esc if permission.fullscreen => {
                    permission.fullscreen = false;
                    permission.detail_scroll = 0;
                }
                KeyCode::Esc | KeyCode::Char('d' | 'n' | 'c') => {
                    return self.answer_permission(permission, None);
                }
                KeyCode::Char('y') => {
                    return self.answer_permission(permission, Some(PermissionGrantScope::Turn));
                }
                KeyCode::Char('a' | 's') => {
                    return self.answer_permission(permission, Some(PermissionGrantScope::Session));
                }
                KeyCode::Left | KeyCode::BackTab => {
                    permission.selected = permission.selected.saturating_sub(1);
                }
                KeyCode::Right | KeyCode::Tab => {
                    permission.selected =
                        (permission.selected + 1).min(permission.option_count().saturating_sub(1));
                }
                KeyCode::PageUp if permission.fullscreen => {
                    permission.detail_scroll = permission.detail_scroll.saturating_sub(10);
                }
                KeyCode::PageDown if permission.fullscreen => {
                    permission.detail_scroll = permission.detail_scroll.saturating_add(10);
                }
                KeyCode::Enter => {
                    let scope = permission.scope_for_index(permission.selected);
                    return self.answer_permission(permission, scope);
                }
                _ => {}
            },
            Modal::Prompt(prompt) => match key.code {
                KeyCode::Esc => return Vec::new(),
                KeyCode::Enter => {
                    let input = prompt.input.trim().to_owned();
                    if input.is_empty()
                        && matches!(
                            prompt.kind,
                            PromptKind::AuthKey(_)
                                | PromptKind::Rename
                                | PromptKind::AgentRename { .. }
                                | PromptKind::AgentNewWorktree
                                | PromptKind::PluginInstall
                                | PromptKind::GoalEdit
                                | PromptKind::SubagentMessage(_)
                        )
                    {
                        prompt.error = Some("value must not be empty".to_owned());
                        self.modals.push_front(modal);
                        return Vec::new();
                    }
                    return self.submit_prompt(&prompt.kind, &input);
                }
                KeyCode::Backspace => {
                    delete_before_cursor(&mut prompt.input, &mut prompt.cursor);
                    prompt.error = None;
                }
                KeyCode::Delete => {
                    delete_at_cursor(&mut prompt.input, &mut prompt.cursor);
                    prompt.error = None;
                }
                KeyCode::Left => {
                    prompt.cursor = previous_char_boundary(&prompt.input, prompt.cursor);
                }
                KeyCode::Right => {
                    prompt.cursor = next_char_boundary(&prompt.input, prompt.cursor);
                }
                KeyCode::Home => prompt.cursor = 0,
                KeyCode::End => prompt.cursor = prompt.input.len(),
                KeyCode::Char('a') if ctrl => prompt.cursor = 0,
                KeyCode::Char('e') if ctrl => prompt.cursor = prompt.input.len(),
                KeyCode::Char(value) if !ctrl => {
                    insert_at_cursor(&mut prompt.input, &mut prompt.cursor, value);
                    prompt.error = None;
                }
                _ => {}
            },
            Modal::UserInput(input) => {
                if let Some(actions) = self.handle_user_input_key(input, key) {
                    return actions;
                }
            }
            Modal::Confirm(confirm) => match key.code {
                KeyCode::Esc | KeyCode::Char('n' | 'N') => return Vec::new(),
                KeyCode::Char('y' | 'Y') => {
                    return self.confirm_modal_action(&confirm.action);
                }
                KeyCode::Left => confirm.selected = 0,
                KeyCode::Right | KeyCode::Tab => confirm.selected = 1,
                KeyCode::BackTab => confirm.selected = 0,
                KeyCode::Enter if confirm.selected == 1 => {
                    return self.confirm_modal_action(&confirm.action);
                }
                _ => {}
            },
        }
        self.modals.push_front(modal);
        Vec::new()
    }

    fn confirm_modal_action(&mut self, action: &ConfirmAction) -> Vec<AppAction> {
        match action {
            ConfirmAction::ArchiveCurrent => {
                let session_id = self.snapshot.session_id.clone();
                vec![self.rpc_action(
                    RpcTag::SessionArchive {
                        session_id: session_id.clone(),
                        archived: true,
                    },
                    methods::SESSION_ARCHIVE,
                    json!({"session_id": session_id, "archived": true}),
                )]
            }
            ConfirmAction::DeleteCurrent => {
                self.pending_delete_session = Some(self.snapshot.session_id.clone());
                vec![AppAction::CreateSession]
            }
            ConfirmAction::NewContext => {
                let session_id = self.snapshot.session_id.clone();
                vec![self.rpc_action(
                    RpcTag::NewContext,
                    methods::SESSION_NEW_CONTEXT,
                    json!({"session_id": session_id}),
                )]
            }
            ConfirmAction::DaemonStop => {
                let socket = self.daemon_socket();
                vec![AppAction::DaemonStop { socket }]
            }
            ConfirmAction::DaemonRestart => {
                let socket = self.daemon_socket();
                self.daemon_lifecycle = true;
                vec![AppAction::DaemonRestart { socket }]
            }
            ConfirmAction::WorktreeRemove { name } => {
                let refresh_overlay = self
                    .overlay
                    .as_ref()
                    .is_some_and(|overlay| overlay.kind == OverlayKind::Worktree);
                vec![self.worktree_rpc(
                    WorkspaceWorktreeAction::Remove,
                    Some(name.clone()),
                    refresh_overlay,
                )]
            }
            ConfirmAction::ReplaceGoal { objective } => {
                self.goal_set_action(objective.clone(), GoalStatus::Active)
            }
            ConfirmAction::CloseSubagent { session_id } => vec![self.rpc_action(
                RpcTag::SubagentAction {
                    label: "subagent closed".to_owned(),
                    open_overlay: false,
                },
                methods::SUBAGENT_CLOSE,
                json!({"session_id": session_id}),
            )],
            ConfirmAction::CloseSide {
                session_id,
                parent_session_id,
            } => vec![AppAction::CloseSide {
                session_id: session_id.clone(),
                parent_session_id: parent_session_id.clone(),
            }],
            ConfirmAction::TrustProject {
                workspace,
                project_root,
            } => vec![self.rpc_action(
                RpcTag::WorkspaceTrust {
                    workspace: workspace.clone(),
                    project_root: project_root.clone(),
                },
                methods::WORKSPACE_TRUST,
                json!({"workspace": workspace}),
            )],
        }
    }

    fn answer_approval(
        &self,
        approval: &ApprovalModal,
        decision: ApprovalDecision,
    ) -> Vec<AppAction> {
        vec![AppAction::RespondApproval {
            approval_id: approval.approval_id.clone(),
            decision,
        }]
    }

    fn answer_permission(
        &self,
        permission: &PermissionModal,
        scope: Option<PermissionGrantScope>,
    ) -> Vec<AppAction> {
        vec![AppAction::RespondPermissions {
            request_id: permission.request_id.clone(),
            permissions: scope
                .map(|_| permission.permissions.clone())
                .unwrap_or_default(),
            scope: scope.unwrap_or(PermissionGrantScope::Turn),
            strict_auto_review: false,
        }]
    }

    fn handle_modal_action(&mut self, action: Action) -> Vec<AppAction> {
        let Some(modal) = self.modals.pop_front() else {
            return Vec::new();
        };
        match modal {
            Modal::Approval(approval) => match action {
                Action::Approve => self.answer_approval(&approval, ApprovalDecision::Allow),
                Action::ApprovePrefix if approval.prefix().is_some() => {
                    self.answer_approval(&approval, ApprovalDecision::AllowPrefix)
                }
                Action::ApproveSession => {
                    self.answer_approval(&approval, ApprovalDecision::AllowSession)
                }
                Action::Deny => self.answer_approval(&approval, ApprovalDecision::Deny),
                Action::Decline | Action::Cancel | Action::Close => {
                    self.cancel_approval_or_deny(&approval)
                }
                _ => {
                    self.modals.push_front(Modal::Approval(approval));
                    Vec::new()
                }
            },
            Modal::Permission(permission) => match action {
                Action::Approve => {
                    self.answer_permission(&permission, Some(PermissionGrantScope::Turn))
                }
                Action::ApproveSession => {
                    self.answer_permission(&permission, Some(PermissionGrantScope::Session))
                }
                Action::Deny | Action::Decline | Action::Cancel | Action::Close => {
                    self.answer_permission(&permission, None)
                }
                _ => {
                    self.modals.push_front(Modal::Permission(permission));
                    Vec::new()
                }
            },
            other => {
                self.modals.push_front(other);
                Vec::new()
            }
        }
    }

    fn cancel_approval_or_deny(&mut self, approval: &ApprovalModal) -> Vec<AppAction> {
        if self.active_turn.as_deref() != Some(approval.turn_id.as_str()) {
            return self.answer_approval(approval, ApprovalDecision::Deny);
        }
        let turn_id = approval.turn_id.clone();
        self.modals.retain(|modal| match modal {
            Modal::Approval(queued) => queued.turn_id != turn_id,
            Modal::Permission(queued) => queued.turn_id != turn_id,
            _ => true,
        });
        self.cancel_active_turn()
    }

    fn submit_prompt(&mut self, kind: &PromptKind, input: &str) -> Vec<AppAction> {
        match kind {
            PromptKind::AuthKey(provider) => vec![self.rpc_action(
                RpcTag::Action(format!("API key saved for {provider}")),
                methods::PROVIDER_SET_API_KEY,
                json!({"id": provider, "key": input}),
            )],
            PromptKind::Rename => vec![self.rpc_action(
                RpcTag::Action("session renamed".to_owned()),
                methods::SESSION_RENAME,
                json!({"session_id": self.snapshot.session_id, "name": input}),
            )],
            PromptKind::AgentRename { session_id, .. } => vec![self.rpc_action(
                RpcTag::AgentCenterAction {
                    label: "session renamed".to_owned(),
                },
                methods::SESSION_RENAME,
                json!({"session_id": session_id, "name": input}),
            )],
            PromptKind::AgentNewWorktree => vec![AppAction::CreateWorktreeSession {
                name: input.to_owned(),
            }],
            PromptKind::PluginInstall => vec![self.rpc_action(
                RpcTag::Action("plugin installed".to_owned()),
                methods::PLUGIN_INSTALL,
                json!({"path": input}),
            )],
            PromptKind::MemoryWrite => {
                let (name, content) = input
                    .split_once('|')
                    .map(|(name, content)| (name.trim(), content.trim()))
                    .unwrap_or(("notes", input));
                let (scope, name) = split_memory_scope(name);
                if name.is_empty() {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error("memory write requires a name".to_owned()),
                    });
                    return Vec::new();
                }
                vec![self.rpc_action(
                    RpcTag::Action(format!("memory written: {name}")),
                    methods::MEMORY_WRITE,
                    json!({
                        "session_id": self.snapshot.session_id,
                        "name": name,
                        "content": content,
                        "scope": scope
                    }),
                )]
            }
            PromptKind::ReviewInstructions => {
                self.review_instructions = (!input.is_empty()).then(|| input.to_owned());
                vec![self.rpc_action(
                    RpcTag::Overlay(OverlayKind::Review),
                    methods::REVIEW_RUN,
                    review_params(self),
                )]
            }
            PromptKind::WorktreeCreate => {
                let name = input.trim();
                if name.is_empty() {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error("worktree name is required".to_owned()),
                    });
                    return Vec::new();
                }
                let refresh_overlay = self
                    .overlay
                    .as_ref()
                    .is_some_and(|overlay| overlay.kind == OverlayKind::Worktree);
                vec![self.worktree_rpc(
                    WorkspaceWorktreeAction::Create,
                    Some(name.to_owned()),
                    refresh_overlay,
                )]
            }
            PromptKind::GoalEdit => self.submit_goal_edit(input),
            PromptKind::SubagentMessage(session_id) => vec![self.rpc_action(
                RpcTag::SubagentAction {
                    label: "subagent message accepted".to_owned(),
                    open_overlay: false,
                },
                methods::SUBAGENT_MESSAGE,
                json!({"session_id": session_id, "prompt": input}),
            )],
        }
    }

    fn handle_user_input_key(
        &mut self,
        input: &mut UserInputModal,
        key: KeyEvent,
    ) -> Option<Vec<AppAction>> {
        if input.questions.is_empty() {
            return Some(vec![AppAction::RespondUserInput {
                request_id: input.request_id.clone(),
                action: UserInputAction::Cancel,
                answers: BTreeMap::new(),
            }]);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let alt_gr = ctrl && alt;
        match key.code {
            KeyCode::Esc => {
                self.modals.pop_front();
                return Some(vec![AppAction::RespondUserInput {
                    request_id: input.request_id.clone(),
                    action: UserInputAction::Cancel,
                    answers: BTreeMap::new(),
                }]);
            }
            KeyCode::Tab if input.questions[input.index].allow_other => {
                input.custom_focus = !input.custom_focus;
                input.error = None;
            }
            KeyCode::Backspace if input.custom_focus => {
                let cursor = input.custom_cursors[input.index];
                let mut value = std::mem::take(&mut input.custom[input.index]);
                let mut cursor = cursor.min(value.len());
                delete_before_cursor(&mut value, &mut cursor);
                input.custom[input.index] = value;
                input.custom_cursors[input.index] = cursor;
                input.error = None;
            }
            KeyCode::Delete if input.custom_focus => {
                let cursor = input.custom_cursors[input.index];
                let mut value = std::mem::take(&mut input.custom[input.index]);
                let mut cursor = cursor.min(value.len());
                delete_at_cursor(&mut value, &mut cursor);
                input.custom[input.index] = value;
                input.custom_cursors[input.index] = cursor;
                input.error = None;
            }
            KeyCode::Left if input.custom_focus => {
                let value = &input.custom[input.index];
                let cursor = input.custom_cursors[input.index].min(value.len());
                input.custom_cursors[input.index] = previous_char_boundary(value, cursor);
            }
            KeyCode::Right if input.custom_focus => {
                let value = &input.custom[input.index];
                let cursor = input.custom_cursors[input.index].min(value.len());
                input.custom_cursors[input.index] = next_char_boundary(value, cursor);
            }
            KeyCode::Home if input.custom_focus => input.custom_cursors[input.index] = 0,
            KeyCode::End if input.custom_focus => {
                input.custom_cursors[input.index] = input.custom[input.index].len();
            }
            KeyCode::Char(ch) if input.custom_focus && (!ctrl || alt_gr) => {
                let text = &mut input.custom[input.index];
                let cursor = &mut input.custom_cursors[input.index];
                insert_at_cursor(text, cursor, ch);
                input.skipped[input.index] = false;
                input.error = None;
            }
            KeyCode::Char(' ') if !input.custom_focus => {
                let question = &input.questions[input.index];
                let options = &question.options;
                input.skipped[input.index] = false;
                if let Some(option) = options.get(input.selected) {
                    if question.multiple {
                        let selections = &mut input.selections[input.index];
                        if let Some(index) =
                            selections.iter().position(|label| label == &option.label)
                        {
                            selections.remove(index);
                        } else {
                            selections.push(option.label.clone());
                        }
                    } else {
                        input.selections[input.index] = vec![option.label.clone()];
                    }
                }
            }
            KeyCode::Up => {
                input.selected = input.selected.saturating_sub(1);
            }
            KeyCode::Down => {
                let max = input.questions[input.index].options.len().saturating_sub(1);
                input.selected = (input.selected + 1).min(max);
            }
            KeyCode::Char(value @ '1'..='9') if !input.custom_focus => {
                let index = value as usize - '1' as usize;
                if index < input.questions[input.index].options.len() {
                    input.selected = index;
                    input.skipped[input.index] = false;
                    if !input.questions[input.index].multiple {
                        input.selections[input.index] =
                            vec![input.questions[input.index].options[index].label.clone()];
                    }
                }
            }
            KeyCode::Enter => {
                input.skipped[input.index] = false;
                if input.custom_focus
                    && input.custom[input.index].trim().is_empty()
                    && input.questions[input.index].options.is_empty()
                {
                    input.error = Some("type an answer".to_owned());
                    return None;
                }
                if input.questions[input.index].options.is_empty() && !input.custom_focus {
                    input.custom_focus = true;
                    return None;
                }
                if input.questions[input.index].options.is_empty()
                    && input.custom[input.index].trim().is_empty()
                {
                    input.error = Some("type an answer".to_owned());
                    return None;
                }
                if !input.custom_focus
                    && input.selections[input.index].is_empty()
                    && input.custom[input.index].trim().is_empty()
                {
                    if let Some(option) = input.questions[input.index].options.get(input.selected) {
                        input.selections[input.index] = vec![option.label.clone()];
                    }
                }
                if input.index + 1 < input.questions.len() {
                    input.index += 1;
                    input.selected = 0;
                    input.custom_focus = input.questions[input.index].options.is_empty();
                    input.error = None;
                    return None;
                }
                let answers = match input.collected_answers() {
                    Ok(answers) => answers,
                    Err(error) => {
                        input.error = Some(error);
                        return None;
                    }
                };
                self.modals.pop_front();
                return Some(vec![AppAction::RespondUserInput {
                    request_id: input.request_id.clone(),
                    action: UserInputAction::Submit,
                    answers,
                }]);
            }
            _ => {}
        }
        None
    }

    fn move_user_input_question(&mut self, delta: isize) {
        let Some(Modal::UserInput(input)) = self.modals.front_mut() else {
            return;
        };
        let next = if delta < 0 {
            input.index.saturating_sub(delta.unsigned_abs())
        } else {
            input.index.saturating_add(delta as usize)
        };
        let Some(index) = (next < input.questions.len()).then_some(next) else {
            return;
        };
        input.index = index;
        input.selected = 0;
        input.custom_focus = input.questions[index].options.is_empty();
        input.error = None;
    }

    fn skip_user_input_question(&mut self) -> Vec<AppAction> {
        let submission = {
            let Some(Modal::UserInput(input)) = self.modals.front_mut() else {
                return Vec::new();
            };
            if input.questions.is_empty() {
                return Vec::new();
            }
            input.skipped[input.index] = true;
            input.error = None;
            if input.index + 1 < input.questions.len() {
                input.index += 1;
                input.selected = 0;
                input.custom_focus = input.questions[input.index].options.is_empty();
                return Vec::new();
            }
            match input.collected_answers() {
                Ok(answers) => Some((input.request_id.clone(), answers)),
                Err(error) => {
                    input.error = Some(error);
                    None
                }
            }
        };
        let Some((request_id, answers)) = submission else {
            return Vec::new();
        };
        self.modals.pop_front();
        vec![AppAction::RespondUserInput {
            request_id,
            action: UserInputAction::Submit,
            answers,
        }]
    }

    fn handle_overlay_key(&mut self, key: KeyEvent) -> Vec<AppAction> {
        let Some(mut overlay) = self.overlay.take() else {
            return Vec::new();
        };
        if overlay.picker.is_some() {
            let (keep, actions) = self.handle_session_picker_key(&mut overlay, key);
            if keep {
                self.overlay = Some(overlay);
            }
            return actions;
        }
        if overlay.search.is_some() {
            let (keep, actions) = self.handle_session_search_key(&mut overlay, key);
            if keep {
                self.overlay = Some(overlay);
            }
            return actions;
        }
        if overlay.kind == OverlayKind::Terminal {
            self.overlay = Some(overlay);
            return self.terminal_key(key);
        }
        if matches!(overlay.kind, OverlayKind::Transcript | OverlayKind::Diff) {
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            if overlay.kind == OverlayKind::Transcript
                && ctrl
                && matches!(key.code, KeyCode::Char('t'))
            {
                self.detailed_transcript = !self.detailed_transcript;
                self.overlay = Some(overlay);
                self.refresh_transcript_overlay();
                return Vec::new();
            }
            if key.code == KeyCode::Esc && key.modifiers == KeyModifiers::NONE {
                if overlay.kind == OverlayKind::Transcript
                    && let Some(transcript) = overlay.transcript.as_mut()
                {
                    if transcript.find_input {
                        transcript.find_input = false;
                        self.overlay = Some(overlay);
                        return Vec::new();
                    }
                    if transcript.anchor.is_some() || transcript.marked_block.is_some() {
                        transcript.anchor = None;
                        transcript.marked_block = None;
                        transcript.preferred_column = None;
                        transcript.last_click = None;
                        transcript.selection_unit = TranscriptSelectionUnit::Character;
                        self.overlay = Some(overlay);
                        return Vec::new();
                    }
                }
                if overlay.kind == OverlayKind::Diff {
                    return Vec::new();
                }
                if let Some(previous) = self.overlay_return.take() {
                    self.overlay = Some(*previous);
                } else if let Some(modals) = self.pending_modals.take() {
                    self.modals = modals;
                } else if self.backtrack.active {
                    self.cancel_backtrack();
                }
                return Vec::new();
            }
            let (keep, actions) = self.handle_transcript_key(&mut overlay, key);
            if keep {
                self.overlay = Some(overlay);
            }
            return actions;
        }
        if overlay.kind == OverlayKind::Help
            && matches!(
                self.keymap.resolve(
                    &[KeyContext::Composer, KeyContext::Global],
                    &[],
                    &KeyChord::from_event(&key),
                ),
                crate::keymap::Resolution::Matched(Action::ToggleShortcuts)
            )
        {
            return Vec::new();
        }
        if overlay.kind == OverlayKind::History {
            if key.code == KeyCode::Esc {
                return Vec::new();
            }
            let (keep, actions) = self.handle_history_key(&mut overlay, key);
            if keep {
                self.overlay = Some(overlay);
            }
            return actions;
        }
        if overlay.kind == OverlayKind::Subagents {
            if let Some((keep, actions)) = self.handle_subagents_key(&mut overlay, key) {
                if keep {
                    self.overlay = Some(overlay);
                }
                return actions;
            }
        }
        if overlay.kind == OverlayKind::TuiMode {
            let (keep, actions) = self.handle_tui_mode_key(&mut overlay, key);
            if keep {
                self.overlay = Some(overlay);
            }
            return actions;
        }
        if matches!(
            overlay.kind,
            OverlayKind::StatusLine | OverlayKind::TerminalTitle
        ) {
            let (keep, actions) = self.handle_status_surface_key(&mut overlay, key);
            if keep {
                self.overlay = Some(overlay);
            }
            return actions;
        }
        if key.code == KeyCode::Esc {
            if let Some(previous) = self.overlay_return.take() {
                self.overlay = Some(*previous);
            }
            return Vec::new();
        }
        match key.code {
            KeyCode::Up => overlay.selected = overlay.selected.saturating_sub(1),
            KeyCode::Down => {
                overlay.selected =
                    (overlay.selected + 1).min(overlay.items.len().saturating_sub(1));
            }
            KeyCode::PageUp => overlay.selected = overlay.selected.saturating_sub(10),
            KeyCode::PageDown => {
                overlay.selected =
                    (overlay.selected + 10).min(overlay.items.len().saturating_sub(1));
            }
            KeyCode::Char('r') if overlay.kind == OverlayKind::Review => {
                let action = self.rpc_action(
                    RpcTag::Overlay(OverlayKind::Review),
                    methods::REVIEW_RUN,
                    review_params(self),
                );
                self.overlay = Some(Overlay::loading(OverlayKind::Review));
                return vec![action];
            }
            KeyCode::Char('d')
                if matches!(overlay.kind, OverlayKind::Models | OverlayKind::Providers) =>
            {
                let provider = overlay
                    .items
                    .get(overlay.selected)
                    .and_then(|item| item.data.get("provider"))
                    .and_then(Value::as_str)
                    .filter(|provider| !provider.is_empty())
                    .map(str::to_owned);
                let Some(provider) = provider else {
                    self.overlay = Some(overlay);
                    return Vec::new();
                };
                let origin = overlay.kind;
                overlay.detail = Some(format!("discovering models for {provider}..."));
                self.overlay = Some(overlay);
                return vec![self.rpc_action(
                    RpcTag::DiscoverModels {
                        provider: provider.clone(),
                        origin,
                    },
                    methods::PROVIDER_MODELS,
                    json!({"id": provider}),
                )];
            }
            KeyCode::Char('a') if overlay.kind == OverlayKind::Providers => {
                if let Some(provider) = overlay
                    .items
                    .get(overlay.selected)
                    .and_then(|item| item.data.get("provider"))
                    .and_then(Value::as_str)
                {
                    self.modals.push_back(Modal::Prompt(PromptModal {
                        kind: PromptKind::AuthKey(provider.to_owned()),
                        title: format!("API key for {provider}"),
                        input: String::new(),
                        cursor: 0,
                        mask: true,
                        error: None,
                    }));
                    return Vec::new();
                }
            }
            KeyCode::Char('t') if overlay.kind == OverlayKind::Providers => {
                if let Some(item) = overlay.items.get_mut(overlay.selected) {
                    let provider = item.data["provider"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned();
                    let enabled = item.data["enabled"].as_bool().unwrap_or(false);
                    item.data["enabled"] = json!(!enabled);
                    self.overlay = Some(overlay);
                    return vec![self.rpc_action(
                        RpcTag::Action(format!("provider {provider}: enabled={}", !enabled)),
                        methods::PROVIDER_SET_ENABLED,
                        json!({"id": provider, "enabled": !enabled}),
                    )];
                }
            }
            KeyCode::Char('i') if overlay.kind == OverlayKind::Plugins => {
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::PluginInstall,
                    title: "Install plugin directory".to_owned(),
                    input: String::new(),
                    cursor: 0,
                    mask: false,
                    error: None,
                }));
                return Vec::new();
            }
            KeyCode::Char('r') if overlay.kind == OverlayKind::Plugins => {
                if let Some(id) = overlay
                    .items
                    .get(overlay.selected)
                    .and_then(|item| item.data.get("id"))
                    .and_then(Value::as_str)
                {
                    let id = id.to_owned();
                    self.overlay = Some(overlay);
                    return vec![self.rpc_action(
                        RpcTag::Action(format!("plugin reloaded: {id}")),
                        methods::PLUGIN_RELOAD,
                        json!({"id": id}),
                    )];
                }
            }
            KeyCode::Char('t') if overlay.kind == OverlayKind::Skills => {
                if let Some(item) = overlay.items.get(overlay.selected) {
                    let name = item.data["name"].as_str().unwrap_or_default().to_owned();
                    let enabled = item.data["enabled"].as_bool().unwrap_or(false);
                    if !name.is_empty() {
                        self.overlay = Some(overlay);
                        return vec![self.rpc_action(
                            RpcTag::SkillToggle {
                                name: name.clone(),
                                enabled: !enabled,
                            },
                            methods::SKILL_SET_ENABLED,
                            json!({
                                "session_id": self.snapshot.session_id,
                                "name": name,
                                "enabled": !enabled
                            }),
                        )];
                    }
                }
            }
            KeyCode::Char('d') if overlay.kind == OverlayKind::Memory => {
                if let Some(item) = overlay.items.get(overlay.selected) {
                    let name = item.data["name"].as_str().unwrap_or_default().to_owned();
                    let scope = item.data.get("scope").cloned();
                    self.overlay = Some(overlay);
                    return vec![self.rpc_action(
                        RpcTag::Action(format!("memory deleted: {name}")),
                        methods::MEMORY_DELETE,
                        json!({"session_id": self.snapshot.session_id, "name": name, "scope": scope}),
                    )];
                }
            }
            KeyCode::Char('w') if overlay.kind == OverlayKind::Memory => {
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::MemoryWrite,
                    title: "Memory write (name|content)".to_owned(),
                    input: String::new(),
                    cursor: 0,
                    mask: false,
                    error: None,
                }));
                return Vec::new();
            }
            KeyCode::Char('n') if overlay.kind == OverlayKind::Worktree => {
                self.overlay = Some(overlay);
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::WorktreeCreate,
                    title: "Create worktree (name)".to_owned(),
                    input: String::new(),
                    cursor: 0,
                    mask: false,
                    error: None,
                }));
                return Vec::new();
            }
            KeyCode::Char('d') if overlay.kind == OverlayKind::Worktree => {
                let Some(name) = overlay
                    .items
                    .get(overlay.selected)
                    .and_then(|item| item.data.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                else {
                    self.overlay = Some(overlay);
                    return Vec::new();
                };
                self.overlay = Some(overlay);
                self.modals.push_back(Modal::Confirm(ConfirmModal {
                    title: "Remove worktree".to_owned(),
                    message: format!(
                        "Remove managed worktree {name}? Uncommitted changes in it will be discarded."
                    ),
                    confirm_label: "Remove".to_owned(),
                    action: ConfirmAction::WorktreeRemove { name },
                    selected: 0,
                    dangerous: true,
                }));
                return Vec::new();
            }
            KeyCode::Char('d') if overlay.kind == OverlayKind::Warnings => {
                let Some(item) = overlay.items.get(overlay.selected) else {
                    self.overlay = Some(overlay);
                    return Vec::new();
                };
                if item.data.get("retained").and_then(Value::as_bool) != Some(true) {
                    self.overlay = Some(overlay);
                    return Vec::new();
                }
                let source = item.data["source"].as_str().unwrap_or_default();
                let message = item.data["message"].as_str().unwrap_or_default();
                self.retained_warnings
                    .retain(|warning| warning.source != source || warning.message != message);
                return self.open_overlay(OverlayKind::Warnings);
            }
            KeyCode::Char('s') if overlay.kind == OverlayKind::Mcp => {
                let Some(item) = overlay.items.get(overlay.selected) else {
                    self.overlay = Some(overlay);
                    return Vec::new();
                };
                let kind = item.data["kind"].as_str().unwrap_or_default();
                if kind != "resource" && kind != "subscription" {
                    self.overlay = Some(overlay);
                    return Vec::new();
                }
                let server = item.data["server"].as_str().unwrap_or_default().to_owned();
                let uri = item.data["uri"].as_str().unwrap_or_default().to_owned();
                if server.is_empty() || uri.is_empty() {
                    self.overlay = Some(overlay);
                    return Vec::new();
                }
                let subscribe = !item.data["subscribed"].as_bool().unwrap_or(false);
                self.overlay = Some(overlay);
                return vec![self.rpc_action(
                    RpcTag::McpSubscription {
                        server: server.clone(),
                        uri: uri.clone(),
                        subscribe,
                    },
                    if subscribe {
                        methods::MCP_RESOURCE_SUBSCRIBE
                    } else {
                        methods::MCP_RESOURCE_UNSUBSCRIBE
                    },
                    json!({"server": server, "uri": uri}),
                )];
            }
            KeyCode::Char('r') if overlay.kind == OverlayKind::Mcp => {
                let action = self.rpc_action(
                    RpcTag::Overlay(OverlayKind::Mcp),
                    methods::MCP_RELOAD,
                    json!({}),
                );
                self.overlay = Some(Overlay::loading(OverlayKind::Mcp));
                return vec![action];
            }
            KeyCode::Char('r')
                if matches!(
                    overlay.kind,
                    OverlayKind::Features
                        | OverlayKind::Daemon
                        | OverlayKind::Warnings
                        | OverlayKind::Context
                        | OverlayKind::Hooks
                        | OverlayKind::Worktree
                        | OverlayKind::Goal
                        | OverlayKind::Ps
                ) =>
            {
                return self.open_overlay(overlay.kind);
            }
            KeyCode::Enter => {
                return self.activate_overlay_item(overlay);
            }
            _ => {}
        }
        self.overlay = Some(overlay);
        Vec::new()
    }

    fn handle_status_surface_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> (bool, Vec<AppAction>) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => (false, Vec::new()),
            KeyCode::Up => {
                overlay.selected = overlay.selected.saturating_sub(1);
                (true, Vec::new())
            }
            KeyCode::Down => {
                overlay.selected =
                    (overlay.selected + 1).min(overlay.items.len().saturating_sub(1));
                (true, Vec::new())
            }
            KeyCode::Home => {
                overlay.selected = 0;
                (true, Vec::new())
            }
            KeyCode::End => {
                overlay.selected = overlay.items.len().saturating_sub(1);
                (true, Vec::new())
            }
            KeyCode::Char(' ') => {
                if let Some(item) = overlay.items.get_mut(overlay.selected) {
                    let enabled = item.data["enabled"].as_bool().unwrap_or(false);
                    item.data["enabled"] = json!(!enabled);
                }
                (true, Vec::new())
            }
            KeyCode::Enter => {
                let items = overlay
                    .items
                    .iter()
                    .filter(|item| item.data["enabled"].as_bool() == Some(true))
                    .filter_map(|item| item.data["item"].as_str().and_then(StatusLineItem::parse))
                    .collect::<Vec<_>>();
                let label = overlay.kind.title();
                if overlay.kind == OverlayKind::StatusLine {
                    self.status_line = items;
                } else {
                    self.terminal_title = items;
                }
                self.items.push(ChatItem {
                    kind: ChatItemKind::Info(format!("{label} updated")),
                });
                (
                    false,
                    vec![AppAction::SaveUiPreferences {
                        status_line: self.status_line.clone(),
                        terminal_title: self.terminal_title.clone(),
                    }],
                )
            }
            _ => (true, Vec::new()),
        }
    }

    pub(super) fn toggle_status_surface_item(&mut self, index: usize) {
        let Some(overlay) = self.overlay.as_mut() else {
            return;
        };
        if !matches!(
            overlay.kind,
            OverlayKind::StatusLine | OverlayKind::TerminalTitle
        ) {
            return;
        }
        if let Some(item) = overlay.items.get_mut(index) {
            let enabled = item.data["enabled"].as_bool().unwrap_or(false);
            item.data["enabled"] = json!(!enabled);
        }
    }

    fn activate_overlay_item(&mut self, overlay: Overlay) -> Vec<AppAction> {
        let Some(item) = overlay.items.get(overlay.selected).cloned() else {
            self.overlay = Some(overlay);
            return Vec::new();
        };
        match overlay.kind {
            OverlayKind::Goal => self.activate_goal_overlay(overlay, &item),
            OverlayKind::Sessions => {
                if let Some(id) = item.data.get("session_id").and_then(Value::as_str) {
                    vec![AppAction::SwitchSession(id.to_owned())]
                } else {
                    Vec::new()
                }
            }
            OverlayKind::Subagents => {
                if let Some(id) = item.data.get("session_id").and_then(Value::as_str) {
                    vec![AppAction::SwitchSession(id.to_owned())]
                } else {
                    self.overlay = Some(overlay);
                    Vec::new()
                }
            }
            OverlayKind::SessionSearch => {
                if let Some(id) = item.data.get("session_id").and_then(Value::as_str) {
                    vec![AppAction::SwitchSession(id.to_owned())]
                } else {
                    self.overlay = Some(overlay);
                    Vec::new()
                }
            }
            OverlayKind::Models => {
                let provider = item.data["provider"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                let model = item.data["model"].as_str().unwrap_or_default().to_owned();
                if item.data["discovered"].as_bool() == Some(true) {
                    let protocol = item.data["protocol"].as_str().unwrap_or_default();
                    if protocol.is_empty() {
                        self.overlay = Some(overlay);
                        return Vec::new();
                    }
                    return vec![self.rpc_action(
                        RpcTag::UpsertDiscoveredModel {
                            provider: provider.clone(),
                            model: model.clone(),
                        },
                        methods::PROVIDER_MODEL_UPSERT,
                        json!({
                            "provider": provider,
                            "model": {
                                "id": model,
                                "protocol": protocol,
                                "context_window": 128000,
                                "compact_threshold": 0.8,
                                "max_output_tokens": 8192,
                                "enabled": true
                            }
                        }),
                    )];
                }
                vec![self.rpc_action(
                    RpcTag::SetDefaultModel {
                        provider: provider.clone(),
                        model: model.clone(),
                    },
                    methods::CONFIG_SET_DEFAULT_MODEL,
                    json!({"provider": provider, "model": model}),
                )]
            }
            OverlayKind::Config => {
                let field = item.data["field"].as_str().unwrap_or_default();
                let current = item.data["value"].as_str().unwrap_or_default();
                let (field, next) = match field {
                    "output_verbosity" => {
                        const VALUES: [&str; 3] = ["default", "concise", "detailed"];
                        let index = VALUES
                            .iter()
                            .position(|value| *value == current)
                            .map(|index| (index + 1) % VALUES.len())
                            .unwrap_or(0);
                        ("output_verbosity", VALUES[index])
                    }
                    "reasoning_summary" => {
                        const VALUES: [&str; 3] = ["auto", "off", "detailed"];
                        let index = VALUES
                            .iter()
                            .position(|value| *value == current)
                            .map(|index| (index + 1) % VALUES.len())
                            .unwrap_or(0);
                        ("reasoning_summary", VALUES[index])
                    }
                    _ => {
                        self.overlay = Some(overlay);
                        return Vec::new();
                    }
                };
                let params = if field == "output_verbosity" {
                    json!({"output_verbosity": next})
                } else {
                    json!({"reasoning_summary": next})
                };
                self.overlay = Some(Overlay::loading(OverlayKind::Config));
                vec![self.rpc_action(
                    RpcTag::Overlay(OverlayKind::Config),
                    methods::AGENT_CONFIG_SET,
                    params,
                )]
            }
            OverlayKind::Providers => {
                let provider = item.data["provider"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::AuthKey(provider.clone()),
                    title: format!("API key for {provider}"),
                    input: String::new(),
                    cursor: 0,
                    mask: true,
                    error: None,
                }));
                Vec::new()
            }
            OverlayKind::Permissions => {
                let mode = item.data["mode"].as_str().and_then(parse_approval_mode);
                self.overlay = Some(overlay);
                mode.map(|mode| {
                    vec![self.rpc_action(
                        RpcTag::SetPermission { mode },
                        methods::PERMISSIONS_SET,
                        json!({"approval_mode": mode}),
                    )]
                })
                .unwrap_or_default()
            }
            OverlayKind::Memory => {
                let name = item.data["name"].as_str().unwrap_or_default().to_owned();
                let scope = item.data.get("scope").cloned();
                self.overlay = Some(overlay);
                vec![self.rpc_action(
                    RpcTag::Detail(OverlayKind::Memory),
                    methods::MEMORY_READ,
                    json!({"session_id": self.snapshot.session_id, "name": name, "scope": scope}),
                )]
            }
            OverlayKind::Skills => {
                let name = item.data["name"].as_str().unwrap_or_default().to_owned();
                self.overlay = Some(overlay);
                vec![self.rpc_action(
                    RpcTag::Detail(OverlayKind::Skills),
                    methods::SKILL_GET,
                    json!({"session_id": self.snapshot.session_id, "name": name}),
                )]
            }
            OverlayKind::Plugins => {
                let mut overlay = overlay;
                let id = item.data["id"].as_str().unwrap_or_default().to_owned();
                let enabled = item.data["enabled"].as_bool().unwrap_or(false);
                if let Some(selected) = overlay.items.get_mut(overlay.selected) {
                    selected.data["enabled"] = json!(!enabled);
                }
                self.overlay = Some(overlay);
                vec![self.rpc_action(
                    RpcTag::Action(format!("plugin {id}: enabled={}", !enabled)),
                    if enabled {
                        methods::PLUGIN_DISABLE
                    } else {
                        methods::PLUGIN_ENABLE
                    },
                    json!({"id": id}),
                )]
            }
            OverlayKind::Ps => {
                let Ok(info) = serde_json::from_value::<ProcessInfo>(item.data) else {
                    self.overlay = Some(overlay);
                    return Vec::new();
                };
                self.open_terminal_pane(info)
            }
            OverlayKind::Mcp | OverlayKind::Review | OverlayKind::Audit => {
                let mut overlay = overlay;
                overlay.detail = Some(item.detail);
                self.overlay = Some(overlay);
                Vec::new()
            }
            OverlayKind::Agents => {
                let id = item.data["id"].as_str().unwrap_or_default().to_owned();
                self.agent = Some(id.clone());
                self.items.push(ChatItem {
                    kind: ChatItemKind::Info(format!("agent preset: {id}")),
                });
                vec![AppAction::SetAgent(Some(id))]
            }
            OverlayKind::Copy => {
                let text = item.data["text"].as_str().unwrap_or_default().to_owned();
                if text.is_empty() {
                    self.overlay = Some(overlay);
                    Vec::new()
                } else {
                    vec![AppAction::CopyText(text)]
                }
            }
            OverlayKind::Worktree => {
                let mut overlay = overlay;
                if item.data.get("worktree_action").and_then(Value::as_str) == Some("create") {
                    self.overlay = Some(overlay);
                    self.modals.push_back(Modal::Prompt(PromptModal {
                        kind: PromptKind::WorktreeCreate,
                        title: "Create worktree (name)".to_owned(),
                        input: String::new(),
                        cursor: 0,
                        mask: false,
                        error: None,
                    }));
                } else {
                    let name = item.data["name"].as_str().unwrap_or_default();
                    let path = item.data["path"].as_str().unwrap_or_default();
                    let head = item.data["head"].as_str().unwrap_or_default();
                    let branch = item
                        .data
                        .get("branch")
                        .and_then(Value::as_str)
                        .unwrap_or("detached");
                    overlay.detail = Some(format!(
                        "{name}\npath: {path}\nhead: {head}\nbranch: {branch}"
                    ));
                    self.overlay = Some(overlay);
                }
                Vec::new()
            }
            OverlayKind::Daemon => {
                let action = item
                    .data
                    .get("daemon_action")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let endpoint = self
                    .daemon_info
                    .as_ref()
                    .map(|info| info.endpoint.clone())
                    .unwrap_or_default();
                let pid = self
                    .daemon_info
                    .as_ref()
                    .map(|info| info.pid.to_string())
                    .unwrap_or_else(|| "unknown".to_owned());
                self.overlay = Some(overlay);
                match action.as_str() {
                    "restart" => self.modals.push_back(Modal::Confirm(ConfirmModal {
                        title: "Restart daemon".to_owned(),
                        message: format!(
                            "Restart the local daemon (pid {pid}, {endpoint}) and reconnect this session?"
                        ),
                        confirm_label: "Restart".to_owned(),
                        action: ConfirmAction::DaemonRestart,
                        selected: 0,
                        dangerous: true,
                    })),
                    "stop" => self.modals.push_back(Modal::Confirm(ConfirmModal {
                        title: "Stop daemon".to_owned(),
                        message: format!(
                            "Stop the local daemon (pid {pid}, {endpoint})? This TUI will close."
                        ),
                        confirm_label: "Stop daemon".to_owned(),
                        action: ConfirmAction::DaemonStop,
                        selected: 0,
                        dangerous: true,
                    })),
                    _ => {}
                }
                Vec::new()
            }
            _ => {
                self.overlay = Some(overlay);
                Vec::new()
            }
        }
    }

    fn handle_transcript_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> (bool, Vec<AppAction>) {
        let is_transcript = overlay.kind == OverlayKind::Transcript;
        let Some(transcript) = overlay.transcript.as_mut() else {
            return (false, Vec::new());
        };
        if transcript.find_input {
            match key.code {
                KeyCode::Esc => transcript.find_input = false,
                KeyCode::Enter => {
                    transcript.find_input = false;
                    if let Some(first) = transcript.matches.first() {
                        transcript.cursor = *first;
                        transcript.scroll = transcript.cursor.saturating_sub(10);
                    }
                }
                KeyCode::Backspace => {
                    transcript.find_query.pop();
                    transcript.matches = find_lines(&transcript.lines, &transcript.find_query);
                }
                KeyCode::Char(value)
                    if !key.modifiers.contains(KeyModifiers::CONTROL)
                        && !key.modifiers.contains(KeyModifiers::ALT) =>
                {
                    transcript.find_query.push(value);
                    transcript.matches = find_lines(&transcript.lines, &transcript.find_query);
                    transcript.match_index = 0;
                }
                _ => {}
            }
            return (true, Vec::new());
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if !matches!(key.code, KeyCode::Char('y')) && !matches!(key.code, KeyCode::Char('m')) {
            transcript.marked_block = None;
        }
        if shift
            && !ctrl
            && !alt
            && matches!(
                key.code,
                KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Home
                    | KeyCode::End
            )
            && transcript.anchor.is_none()
        {
            transcript.anchor = Some(transcript_cursor_point(transcript));
            transcript.selection_unit = TranscriptSelectionUnit::Character;
            transcript.last_click = None;
        }
        let table_motion = if !ctrl && !alt {
            match key.code {
                KeyCode::Left | KeyCode::Char('h') => Some((-1, 0)),
                KeyCode::Right | KeyCode::Char('l') => Some((1, 0)),
                KeyCode::Up | KeyCode::Char('k') => Some((0, -1)),
                KeyCode::Down | KeyCode::Char('j') => Some((0, 1)),
                _ => None,
            }
        } else {
            None
        };
        if let Some((dx, dy)) = table_motion {
            let anchored_table = transcript
                .anchor
                .is_some_and(|point| table::cell_key(&transcript.lines, point).is_some());
            if transcript.selection_unit == TranscriptSelectionUnit::Table
                || (shift && anchored_table)
            {
                if transcript.selection_unit != TranscriptSelectionUnit::Table {
                    transcript.anchor = Some(transcript_cursor_point(transcript));
                    transcript.selection_unit = TranscriptSelectionUnit::Table;
                    transcript.last_click = None;
                }
                if table::move_cell(transcript, dx, dy) {
                    let page = self.transcript_page_height.get().max(1);
                    if dy < 0 {
                        transcript.scroll = transcript.scroll.min(transcript.cursor);
                    } else if dy > 0 {
                        transcript.scroll = transcript
                            .scroll
                            .max(transcript.cursor.saturating_sub(page));
                    }
                    return (true, Vec::new());
                }
            }
        }
        if !ctrl
            && !alt
            && transcript.anchor.is_none()
            && transcript.allow_rewind
            && !transcript.prompt_lines.is_empty()
        {
            match key.code {
                KeyCode::Left | KeyCode::Char('h') => {
                    if self.backtrack.active {
                        let actions = self.move_backtrack(-1);
                        if let Some((line, _)) = self
                            .backtrack
                            .selected_seq
                            .and_then(|seq| {
                                transcript
                                    .prompt_lines
                                    .iter()
                                    .find(|(_, candidate)| *candidate == seq)
                            })
                            .copied()
                        {
                            transcript_set_cursor_line(transcript, line);
                            transcript.scroll = transcript.scroll.min(line);
                        }
                        return (true, actions);
                    }
                    let current = transcript
                        .prompt_lines
                        .iter()
                        .rposition(|(line, _)| *line <= transcript.cursor)
                        .unwrap_or(0);
                    let next = transcript
                        .prompt_lines
                        .iter()
                        .position(|(line, _)| *line == transcript.cursor)
                        .map(|index| index.saturating_sub(1))
                        .unwrap_or(current);
                    let (line, seq) = transcript.prompt_lines[next];
                    transcript_set_cursor_line(transcript, line);
                    transcript.scroll = transcript.scroll.min(line);
                    self.backtrack.selected_seq = Some(seq);
                    return (true, Vec::new());
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    if self.backtrack.active {
                        let actions = self.move_backtrack(1);
                        if let Some((line, _)) = self
                            .backtrack
                            .selected_seq
                            .and_then(|seq| {
                                transcript
                                    .prompt_lines
                                    .iter()
                                    .find(|(_, candidate)| *candidate == seq)
                            })
                            .copied()
                        {
                            transcript_set_cursor_line(transcript, line);
                            transcript.scroll = transcript.scroll.min(line);
                        }
                        return (true, actions);
                    }
                    let current = transcript
                        .prompt_lines
                        .iter()
                        .rposition(|(line, _)| *line <= transcript.cursor)
                        .unwrap_or(0);
                    let next = transcript
                        .prompt_lines
                        .iter()
                        .position(|(line, _)| *line == transcript.cursor)
                        .map(|index| {
                            (index + 1).min(transcript.prompt_lines.len().saturating_sub(1))
                        })
                        .unwrap_or(current);
                    let (line, seq) = transcript.prompt_lines[next];
                    transcript_set_cursor_line(transcript, line);
                    transcript.scroll = transcript.scroll.min(line);
                    self.backtrack.selected_seq = Some(seq);
                    return (true, Vec::new());
                }
                KeyCode::Enter => {
                    let current = transcript
                        .prompt_lines
                        .iter()
                        .rposition(|(line, _)| *line <= transcript.cursor)
                        .unwrap_or(0);
                    let seq = transcript.prompt_lines[current].1;
                    return (true, self.request_rewind(seq));
                }
                _ => {}
            }
        }
        let handled = match (key.code, ctrl, alt) {
            (KeyCode::Left, true, false)
            | (KeyCode::Left, false, true)
            | (KeyCode::Char('b'), false, true) => {
                transcript_move_word(transcript, true, false);
                true
            }
            (KeyCode::Right, true, false) | (KeyCode::Right, false, true) => {
                transcript_move_word(transcript, false, false);
                true
            }
            (KeyCode::Char('f'), false, true) => {
                transcript_move_word(transcript, false, true);
                true
            }
            (KeyCode::Left, false, false) | (KeyCode::Char('h'), false, false) => {
                transcript_move_horizontal(transcript, false);
                true
            }
            (KeyCode::Right, false, false) | (KeyCode::Char('l'), false, false) => {
                transcript_move_horizontal(transcript, true);
                true
            }
            (KeyCode::Char('w'), false, false) => {
                transcript_move_word(transcript, false, false);
                true
            }
            (KeyCode::Char('b'), false, false) => {
                transcript_move_word(transcript, true, false);
                true
            }
            (KeyCode::Char('e'), false, false) => {
                transcript_move_word(transcript, false, true);
                true
            }
            (KeyCode::Home, false, false) | (KeyCode::Char('0'), false, false) => {
                transcript.cursor_column = 0;
                transcript.preferred_column = None;
                true
            }
            (KeyCode::End, false, false) | (KeyCode::Char('$'), false, false) => {
                transcript.cursor_column = transcript
                    .lines
                    .get(transcript.cursor)
                    .map_or(0, String::len);
                transcript.preferred_column = None;
                true
            }
            _ => false,
        };
        if handled {
            table::sync_selection_unit(transcript);
            return (true, Vec::new());
        }
        let page = self.transcript_page_height.get().max(1);
        match key.code {
            KeyCode::Char('j') if !ctrl && !alt => {
                transcript_move_rows(transcript, 1);
                transcript.scroll = transcript
                    .scroll
                    .max(transcript.cursor.saturating_sub(page));
            }
            KeyCode::Down => {
                transcript_move_rows(transcript, 1);
                transcript.scroll = transcript
                    .scroll
                    .max(transcript.cursor.saturating_sub(page));
            }
            KeyCode::Char('k') if !ctrl && !alt => {
                transcript_move_rows(transcript, -1);
                transcript.scroll = transcript.scroll.min(transcript.cursor);
            }
            KeyCode::Up => {
                transcript_move_rows(transcript, -1);
                transcript.scroll = transcript.scroll.min(transcript.cursor);
            }
            KeyCode::PageDown => {
                transcript_move_rows(transcript, page as isize);
                transcript.scroll = transcript.cursor.saturating_sub(page);
            }
            KeyCode::PageUp => {
                transcript_move_rows(transcript, -(page as isize));
                transcript.scroll = transcript.cursor.saturating_sub(page);
            }
            KeyCode::Char('g') if !ctrl && !alt => {
                transcript_set_cursor_line(transcript, 0);
                transcript.cursor_column = 0;
                transcript.scroll = 0;
            }
            KeyCode::Char('G') if !ctrl && !alt => {
                transcript_set_cursor_line(transcript, transcript.lines.len().saturating_sub(1));
                transcript.scroll = transcript.cursor.saturating_sub(page);
            }
            KeyCode::Char('m') if !ctrl && !alt && is_transcript => {
                if transcript.selection_unit == TranscriptSelectionUnit::Table
                    && transcript.anchor.is_some()
                {
                    transcript.anchor = None;
                    transcript.selection_unit = TranscriptSelectionUnit::Character;
                    transcript.preferred_column = None;
                    transcript.last_click = None;
                } else {
                    let cursor = transcript_cursor_point(transcript);
                    if let Some(point) = table::snap_to_cell(&transcript.lines, cursor) {
                        transcript.anchor = Some(point);
                        transcript.cursor = point.line;
                        transcript.cursor_column = point.column;
                        transcript.selection_unit = TranscriptSelectionUnit::Table;
                        transcript.marked_block = None;
                        transcript.preferred_column = None;
                        transcript.last_click = None;
                    } else if let Some(index) = copy_block_at_cursor(transcript) {
                        transcript.marked_block = Some(index);
                        transcript.anchor = None;
                        transcript.preferred_column = None;
                        transcript.last_click = None;
                    }
                }
            }
            KeyCode::Char('v') if !ctrl && !alt && shift => {
                if transcript.anchor.is_some()
                    && transcript.selection_unit == TranscriptSelectionUnit::Line
                {
                    transcript.anchor = None;
                    transcript.preferred_column = None;
                    transcript.last_click = None;
                } else if transcript.selection_unit == TranscriptSelectionUnit::Table {
                    transcript.anchor = None;
                    transcript.selection_unit = TranscriptSelectionUnit::Character;
                    transcript.preferred_column = None;
                    transcript.last_click = None;
                } else {
                    transcript.anchor = Some(transcript_cursor_point(transcript));
                    transcript.selection_unit = TranscriptSelectionUnit::Line;
                    transcript.last_click = None;
                }
            }
            KeyCode::Char('V') if !ctrl && !alt => {
                if transcript.anchor.is_some()
                    && transcript.selection_unit == TranscriptSelectionUnit::Line
                {
                    transcript.anchor = None;
                    transcript.preferred_column = None;
                    transcript.last_click = None;
                } else if transcript.selection_unit == TranscriptSelectionUnit::Table {
                    transcript.anchor = None;
                    transcript.selection_unit = TranscriptSelectionUnit::Character;
                    transcript.preferred_column = None;
                    transcript.last_click = None;
                } else {
                    transcript.anchor = Some(transcript_cursor_point(transcript));
                    transcript.selection_unit = TranscriptSelectionUnit::Line;
                    transcript.last_click = None;
                }
            }
            KeyCode::Char('v') if !ctrl && !alt => {
                if transcript.selection_unit == TranscriptSelectionUnit::Table {
                    transcript.anchor = None;
                    transcript.selection_unit = TranscriptSelectionUnit::Character;
                    transcript.preferred_column = None;
                    transcript.last_click = None;
                } else if transcript.anchor.is_some() {
                    transcript.anchor = None;
                    transcript.preferred_column = None;
                    transcript.last_click = None;
                } else {
                    transcript.anchor = Some(transcript_cursor_point(transcript));
                    transcript.selection_unit = TranscriptSelectionUnit::Character;
                    transcript.last_click = None;
                }
            }
            KeyCode::Char('y') if !ctrl && !alt => {
                if let Some((text, message)) = transcript_copy_payload(transcript) {
                    let _ = attachments::copy_text(&text);
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info(message),
                    });
                }
                transcript.anchor = None;
                transcript.marked_block = None;
                if transcript.selection_unit == TranscriptSelectionUnit::Table {
                    transcript.selection_unit = TranscriptSelectionUnit::Character;
                }
                transcript.preferred_column = None;
                transcript.last_click = None;
            }
            KeyCode::Char('/') if !ctrl && !alt => {
                transcript.find_input = true;
            }
            KeyCode::Char('n') if !ctrl && !alt && !transcript.matches.is_empty() => {
                transcript.match_index = (transcript.match_index + 1) % transcript.matches.len();
                transcript_set_cursor_line(transcript, transcript.matches[transcript.match_index]);
                transcript.cursor_column = 0;
                transcript.scroll = transcript.cursor.saturating_sub(10);
            }
            KeyCode::Char('N') if !ctrl && !alt && !transcript.matches.is_empty() => {
                transcript.match_index = if transcript.match_index == 0 {
                    transcript.matches.len() - 1
                } else {
                    transcript.match_index - 1
                };
                transcript_set_cursor_line(transcript, transcript.matches[transcript.match_index]);
                transcript.cursor_column = 0;
                transcript.scroll = transcript.cursor.saturating_sub(10);
            }
            KeyCode::Char('r') if !ctrl && !alt && is_transcript => self.theme = Theme::default(),
            KeyCode::Esc => return (false, Vec::new()),
            _ => {}
        }
        table::sync_selection_unit(transcript);
        let load_older = is_transcript
            && transcript.scroll == 0
            && ((matches!(key.code, KeyCode::Up | KeyCode::Char('k')) && !ctrl && !alt)
                || key.code == KeyCode::PageUp
                || (key.code == KeyCode::Char('g') && !ctrl && !alt));
        let actions = if load_older {
            self.load_older_transcript_history()
        } else {
            Vec::new()
        };
        (true, actions)
    }
    fn handle_history_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> (bool, Vec<AppAction>) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let mut query_changed = false;
        let mut load_more = false;
        match key.code {
            KeyCode::Esc => return (false, Vec::new()),
            KeyCode::Enter => {
                if let Some(item) = overlay.items.get(overlay.selected) {
                    self.composer.set_text(item.label.clone());
                    self.refresh_popup();
                }
                return (false, Vec::new());
            }
            KeyCode::Up => overlay.selected = overlay.selected.saturating_sub(1),
            KeyCode::Down => {
                overlay.selected =
                    (overlay.selected + 1).min(overlay.items.len().saturating_sub(1));
                load_more = overlay.selected + 4 >= overlay.items.len();
            }
            KeyCode::PageUp => overlay.selected = overlay.selected.saturating_sub(10),
            KeyCode::PageDown => {
                overlay.selected =
                    (overlay.selected + 10).min(overlay.items.len().saturating_sub(1));
                load_more = overlay.selected + 4 >= overlay.items.len();
            }
            KeyCode::Left => {
                overlay.filter_cursor =
                    previous_char_boundary(&overlay.filter, overlay.filter_cursor);
            }
            KeyCode::Right => {
                overlay.filter_cursor = next_char_boundary(&overlay.filter, overlay.filter_cursor);
            }
            KeyCode::Home => overlay.filter_cursor = 0,
            KeyCode::End => overlay.filter_cursor = overlay.filter.len(),
            KeyCode::Backspace => {
                let cursor = overlay.filter_cursor.min(overlay.filter.len());
                let previous = previous_char_boundary(&overlay.filter, cursor);
                if previous < cursor {
                    overlay.filter.replace_range(previous..cursor, "");
                    overlay.filter_cursor = previous;
                    query_changed = true;
                }
            }
            KeyCode::Delete => {
                let cursor = overlay.filter_cursor.min(overlay.filter.len());
                let next = next_char_boundary(&overlay.filter, cursor);
                if cursor < next {
                    overlay.filter.replace_range(cursor..next, "");
                    query_changed = true;
                }
            }
            KeyCode::Char('a') if ctrl => overlay.filter_cursor = 0,
            KeyCode::Char('e') if ctrl => overlay.filter_cursor = overlay.filter.len(),
            KeyCode::Char(value) if !ctrl && !alt && !value.is_control() => {
                insert_at_cursor(&mut overlay.filter, &mut overlay.filter_cursor, value);
                query_changed = true;
            }
            _ => {}
        }
        let mut actions = Vec::new();
        if query_changed {
            overlay.items = history_items(&self.history, &overlay.filter);
            overlay.selected = overlay.items.len().saturating_sub(1);
            overlay.next_cursor = None;
            overlay.loading_more = false;
            overlay.detail = None;
            actions.push(AppAction::SearchPromptHistory {
                query: overlay.filter.clone(),
                cursor: None,
                limit: 50,
                append: false,
            });
        } else if load_more && !overlay.loading_more {
            if let Some(cursor) = overlay.next_cursor {
                overlay.loading_more = true;
                actions.push(AppAction::SearchPromptHistory {
                    query: overlay.filter.clone(),
                    cursor: Some(cursor),
                    limit: 50,
                    append: true,
                });
            }
        }
        (true, actions)
    }

    fn handle_rpc_result(&mut self, tag: RpcTag, result: Result<Value, String>) -> Vec<AppAction> {
        match tag {
            RpcTag::Overlay(kind) => {
                if let Some(mut overlay) = self.overlay.take() {
                    if overlay.kind == kind {
                        match result {
                            Ok(result) => {
                                self.populate_overlay(&mut overlay, result);
                                self.overlay = Some(overlay);
                            }
                            Err(error) => {
                                overlay.loading = false;
                                overlay.detail = Some(format!("error: {error}"));
                                self.overlay = Some(overlay);
                            }
                        }
                    } else {
                        self.overlay = Some(overlay);
                    }
                }
                Vec::new()
            }
            RpcTag::Detail(kind) => {
                match result {
                    Ok(result) => {
                        let detail = result
                            .get("content")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                            .unwrap_or_else(|| pretty_json(&result));
                        if let Some(overlay) = self.overlay.as_mut() {
                            if overlay.kind == kind {
                                overlay.detail = Some(detail);
                                overlay.loading = false;
                            }
                        }
                    }
                    Err(error) => {
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(error),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::Attachment { temp_id } => {
                match result {
                    Ok(result) => {
                        match serde_json::from_value::<SessionAttachmentPutResult>(result) {
                            Ok(result) => {
                                if let Some(attachment) = self
                                    .pending_attachments
                                    .iter_mut()
                                    .find(|attachment| attachment.temp_id == temp_id)
                                {
                                    attachment.attachment_id =
                                        Some(result.attachment.attachment_id);
                                    attachment.uploading = false;
                                    attachment.kind = result.attachment.kind;
                                    attachment.byte_len = result.attachment.byte_len;
                                }
                            }
                            Err(error) => self.items.push(ChatItem {
                                kind: ChatItemKind::Error(format!("attachment response: {error}")),
                            }),
                        }
                    }
                    Err(error) => {
                        self.pending_attachments
                            .retain(|attachment| attachment.temp_id != temp_id);
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("attachment upload failed: {error}")),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::TurnStart => {
                self.turn_starting = false;
                match result {
                    Ok(result) => {
                        if let Ok(started) = serde_json::from_value::<TurnStartResult>(result) {
                            self.snapshot.provider = started.provider;
                            self.snapshot.model = started.model;
                            let _ = started.turn_id;
                        }
                    }
                    Err(error) => {
                        self.record_warning("turn", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("turn failed to start: {error}")),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::TurnCancel => {
                if let Err(error) = result {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("cancel failed: {error}")),
                    });
                }
                Vec::new()
            }
            RpcTag::ApprovalResponse => {
                if let Err(error) = result {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("approval response failed: {error}")),
                    });
                }
                Vec::new()
            }
            RpcTag::UserInputResponse => {
                if let Err(error) = result {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("input response failed: {error}")),
                    });
                }
                Vec::new()
            }
            RpcTag::PermissionResponse => {
                if let Err(error) = result {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("permission response failed: {error}")),
                    });
                }
                Vec::new()
            }
            RpcTag::DiscoverModels { provider, origin } => {
                if self.overlay.as_ref().map(|overlay| overlay.kind) != Some(origin) {
                    return Vec::new();
                }
                let discovered = result.and_then(|value| {
                    serde_json::from_value::<ProviderModelsResult>(value)
                        .map_err(|error| format!("invalid model discovery response: {error}"))
                });
                match discovered {
                    Ok(discovery) => {
                        self.model_discovery = Some(discovery);
                        self.overlay = Some(Overlay::loading(OverlayKind::Models));
                        vec![self.rpc_action(
                            RpcTag::Overlay(OverlayKind::Models),
                            methods::PROVIDER_LIST,
                            json!({}),
                        )]
                    }
                    Err(error) => {
                        if let Some(overlay) = self.overlay.as_mut() {
                            overlay.detail =
                                Some(format!("model discovery failed for {provider}: {error}"));
                        }
                        Vec::new()
                    }
                }
            }
            RpcTag::UpsertDiscoveredModel { provider, model } => match result {
                Ok(_) => vec![self.rpc_action(
                    RpcTag::SetDefaultModel {
                        provider: provider.clone(),
                        model: model.clone(),
                    },
                    methods::CONFIG_SET_DEFAULT_MODEL,
                    json!({"provider": provider, "model": model}),
                )],
                Err(error) => {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("model add failed: {error}")),
                    });
                    Vec::new()
                }
            },
            RpcTag::SetDefaultModel { provider, model } => match result {
                Ok(_) => {
                    self.snapshot.provider = provider.clone();
                    self.snapshot.model = model.clone();
                    self.model_discovery = None;
                    self.overlay = None;
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info(format!("default model: {provider}/{model}")),
                    });
                    vec![AppAction::SetModelPrefs {
                        provider: Some(provider),
                        model: Some(model),
                    }]
                }
                Err(error) => {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("model update failed: {error}")),
                    });
                    Vec::new()
                }
            },
            RpcTag::SetPermission { mode } => {
                match result {
                    Ok(_) => {
                        self.permission = mode;
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Info(format!("permissions: {}", mode.as_str())),
                        });
                        self.overlay = None;
                    }
                    Err(error) => {
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!(
                                "permissions update failed: {error}"
                            )),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::WorkspaceTrustStatus { workspace } => {
                if workspace != self.snapshot.workspace {
                    return Vec::new();
                }
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<WorkspaceTrustGetResult>(value)
                        .map_err(|error| format!("invalid trust response: {error}"))
                });
                match outcome {
                    Ok(status) => match status.state {
                        ProjectTrustState::Trusted => {}
                        ProjectTrustState::Untrusted => {
                            if self.trust_prompted.insert(status.project_root.clone()) {
                                self.items.push(ChatItem {
                                    kind: ChatItemKind::Info(format!(
                                        "{} is marked untrusted; project rules stay disabled",
                                        status.project_root
                                    )),
                                });
                            }
                        }
                        ProjectTrustState::Unset => {
                            if self.writer
                                && self.trust_prompted.insert(status.project_root.clone())
                            {
                                self.modals.push_back(Modal::Confirm(ConfirmModal {
                                    title: "Trust this project?".to_owned(),
                                    message: format!(
                                        "Project rules and settings from {} stay disabled until trusted.\n\nTrusted project settings can run code automatically in future sessions. Continue only if you trust these files.\n\nYour trust decision will be saved.",
                                        status.project_root
                                    ),
                                    confirm_label: "Trust and continue".to_owned(),
                                    action: ConfirmAction::TrustProject {
                                        workspace: status.workspace,
                                        project_root: status.project_root,
                                    },
                                    selected: 1,
                                    dangerous: false,
                                }));
                            }
                        }
                    },
                    Err(error) => {
                        self.record_warning("project trust", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!(
                                "project trust check failed: {error}"
                            )),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::WorkspaceTrust {
                workspace,
                project_root,
            } => {
                if workspace == self.snapshot.workspace {
                    match result.and_then(|value| {
                        serde_json::from_value::<WorkspaceTrustResult>(value)
                            .map_err(|error| format!("invalid trust response: {error}"))
                    }) {
                        Ok(result) if result.trusted => {
                            self.trust_prompted.insert(result.project_root.clone());
                            self.items.push(ChatItem {
                                kind: ChatItemKind::Info(format!(
                                    "trusted project {}",
                                    result.project_root
                                )),
                            });
                        }
                        Ok(_) => {
                            self.trust_prompted.remove(&project_root);
                            self.items.push(ChatItem {
                                kind: ChatItemKind::Error(
                                    "project trust was not persisted".to_owned(),
                                ),
                            });
                        }
                        Err(error) => {
                            self.trust_prompted.remove(&project_root);
                            self.record_warning("project trust", error.clone());
                            self.items.push(ChatItem {
                                kind: ChatItemKind::Error(format!("trust project failed: {error}")),
                            });
                        }
                    }
                }
                Vec::new()
            }
            RpcTag::Action(label) => {
                match result {
                    Ok(_) => self.items.push(ChatItem {
                        kind: ChatItemKind::Info(label),
                    }),
                    Err(error) => {
                        self.record_warning(&label, error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("{label}: {error}")),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::McpSubscription {
                server,
                uri,
                subscribe,
            } => {
                let label = if subscribe {
                    format!("subscribed to {uri} on {server}")
                } else {
                    format!("unsubscribed from {uri} on {server}")
                };
                match result {
                    Ok(_) => self.items.push(ChatItem {
                        kind: ChatItemKind::Info(label),
                    }),
                    Err(error) => {
                        self.record_warning("mcp", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("{label}: {error}")),
                        });
                    }
                }
                if self
                    .overlay
                    .as_ref()
                    .is_some_and(|overlay| overlay.kind == OverlayKind::Mcp)
                {
                    self.overlay = Some(Overlay::loading(OverlayKind::Mcp));
                    return vec![self.rpc_action(
                        RpcTag::Overlay(OverlayKind::Mcp),
                        methods::MCP_INSPECT,
                        json!({}),
                    )];
                }
                Vec::new()
            }
            RpcTag::AgentCenterAction { label } => {
                let succeeded = result.is_ok();
                match result {
                    Ok(_) => self.items.push(ChatItem {
                        kind: ChatItemKind::Info(label),
                    }),
                    Err(error) => {
                        self.record_warning("agents", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("{label}: {error}")),
                        });
                        if let Some(overlay) = self.overlay.as_mut()
                            && overlay.kind == OverlayKind::AgentCenter
                        {
                            if let Some(picker) = overlay.picker.as_mut() {
                                picker.status = Some(format!("{label} failed: {error}"));
                            }
                            overlay.footer = agent_center::agent_center_footer(overlay);
                        }
                    }
                }
                if succeeded && let Some(mut overlay) = self.overlay.take() {
                    if overlay.kind == OverlayKind::AgentCenter {
                        let workspace = self.snapshot.workspace.clone();
                        let action = self.reload_session_picker(&mut overlay, &workspace);
                        self.overlay = Some(overlay);
                        return vec![action];
                    }
                    self.overlay = Some(overlay);
                }
                Vec::new()
            }
            RpcTag::SubagentAction {
                label,
                open_overlay,
            } => {
                match result {
                    Ok(_) => {
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Info(label),
                        });
                        let overlay_is_subagents = self
                            .overlay
                            .as_ref()
                            .is_some_and(|overlay| overlay.kind == OverlayKind::Subagents);
                        if open_overlay || overlay_is_subagents {
                            return self.open_subagents_overlay();
                        }
                    }
                    Err(error) => {
                        self.record_warning("subagent", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("{label}: {error}")),
                        });
                        if let Some(overlay) = self.overlay.as_mut()
                            && overlay.kind == OverlayKind::Subagents
                        {
                            overlay.loading = false;
                            overlay.detail = Some(format!("subagent request failed: {error}"));
                        }
                    }
                }
                Vec::new()
            }
            RpcTag::SkillToggle { name, enabled } => {
                match result {
                    Ok(_) => {
                        if let Some(overlay) = self.overlay.as_mut() {
                            if overlay.kind == OverlayKind::Skills {
                                for item in &mut overlay.items {
                                    if item.data["name"].as_str() == Some(name.as_str()) {
                                        item.data["enabled"] = json!(enabled);
                                    }
                                }
                            }
                        }
                    }
                    Err(error) => {
                        self.record_warning("skill", error.clone());
                        if let Some(overlay) = self.overlay.as_mut() {
                            if overlay.kind == OverlayKind::Skills {
                                overlay.detail = Some(format!("skill update failed: {error}"));
                            }
                        }
                    }
                }
                Vec::new()
            }
            RpcTag::GoalSet => {
                self.apply_goal_set_result(result);
                Vec::new()
            }
            RpcTag::GoalClear => {
                self.apply_goal_clear_result(result);
                Vec::new()
            }
            RpcTag::ProcessClean { session_id } => {
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<ProcessCleanResult>(value)
                        .map_err(|error| format!("invalid process clean response: {error}"))
                });
                match outcome {
                    Ok(cleaned) => {
                        if session_id == self.snapshot.session_id {
                            self.items.push(ChatItem {
                                kind: ChatItemKind::Info(format!(
                                    "stopped {} background process(es); removed {}",
                                    cleaned.stopped, cleaned.removed
                                )),
                            });
                        }
                        if self
                            .overlay
                            .as_ref()
                            .is_some_and(|overlay| overlay.kind == OverlayKind::Ps)
                        {
                            return self.open_overlay(OverlayKind::Ps);
                        }
                    }
                    Err(error) => self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!(
                            "stop background processes failed: {error}"
                        )),
                    }),
                }
                Vec::new()
            }
            RpcTag::TerminalRead { process_id } => {
                self.apply_terminal_read_result(&process_id, result)
            }
            RpcTag::TerminalWrite { process_id } => {
                self.apply_terminal_process_result(&process_id, result);
                Vec::new()
            }
            RpcTag::TerminalResize { process_id } => {
                self.apply_terminal_process_result(&process_id, result);
                Vec::new()
            }
            RpcTag::TerminalTerminate { process_id } => {
                self.apply_terminal_process_result(&process_id, result);
                Vec::new()
            }
            RpcTag::Status => {
                self.startup.mark_status_loaded();
                if let Ok(result) = result {
                    self.apply_status(&result);
                }
                Vec::new()
            }
            RpcTag::NewContext => {
                match result.and_then(|value| {
                    serde_json::from_value::<SessionNewContextResult>(value)
                        .map_err(|error| format!("invalid new-context response: {error}"))
                }) {
                    Ok(context) => {
                        self.context_used_tokens = 0;
                        self.context_remaining_tokens = self.effective_context_budget_tokens;
                        self.items.push(ChatItem {
                            kind: ChatItemKind::System(format!(
                                "new context window: {} active message(s) cleared; {} history message(s) preserved",
                                context.window_messages_before, context.preserved_messages
                            )),
                        });
                    }
                    Err(error) => {
                        self.record_warning("context", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("new context failed: {error}")),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::History => {
                self.startup.mark_history_loaded();
                if let Ok(result) = result {
                    self.apply_history(&result);
                }
                Vec::new()
            }
            RpcTag::HistoryOlder => self.apply_history_older(result),
            RpcTag::Rewind => self.apply_rewind_result(result),
            RpcTag::SessionList { request_id, append } => {
                self.apply_session_list_result(request_id, append, result);
                Vec::new()
            }
            RpcTag::SessionSearch { request_id, append } => {
                self.apply_session_search_result(request_id, append, result);
                Vec::new()
            }
            RpcTag::SessionArchive {
                session_id,
                archived,
            } => {
                if self
                    .overlay
                    .as_ref()
                    .is_some_and(|overlay| overlay.kind == OverlayKind::Sessions)
                {
                    self.apply_session_archive_result(&session_id, archived, result);
                } else {
                    let outcome = result.and_then(|value| {
                        serde_json::from_value::<SessionArchiveResult>(value)
                            .map_err(|error| format!("invalid archive response: {error}"))
                    });
                    match outcome {
                        Ok(changed) => self.items.push(ChatItem {
                            kind: ChatItemKind::Info(format!(
                                "session {session_id} {}",
                                if changed.archived {
                                    "archived"
                                } else {
                                    "unarchived"
                                }
                            )),
                        }),
                        Err(error) => self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("session archive failed: {error}")),
                        }),
                    }
                }
                Vec::new()
            }
            RpcTag::SessionDelete { session_id } => {
                if self
                    .overlay
                    .as_ref()
                    .is_some_and(|overlay| overlay.kind == OverlayKind::Sessions)
                {
                    self.apply_session_delete_result(&session_id, result);
                } else {
                    let outcome = result.and_then(|value| {
                        serde_json::from_value::<SessionDeleteResult>(value)
                            .map_err(|error| format!("invalid delete response: {error}"))
                    });
                    match outcome {
                        Ok(deleted) if deleted.deleted => self.items.push(ChatItem {
                            kind: ChatItemKind::Info(format!("deleted session {session_id}")),
                        }),
                        Ok(_) => self.items.push(ChatItem {
                            kind: ChatItemKind::Info("session was not deleted".to_owned()),
                        }),
                        Err(error) => self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("session delete failed: {error}")),
                        }),
                    }
                }
                Vec::new()
            }
            RpcTag::SessionPreview { session_id } => {
                self.apply_session_preview_result(&session_id, result);
                Vec::new()
            }
            RpcTag::SessionCd { session_id } => {
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<SessionCdResult>(value)
                        .map_err(|error| format!("invalid cd response: {error}"))
                });
                let mut actions = Vec::new();
                match outcome {
                    Ok(changed) => {
                        if changed.session_id == self.snapshot.session_id {
                            self.snapshot.workspace = changed.workspace.clone();
                            self.workspace_files = index_workspace_files(&changed.workspace);
                            self.items.push(ChatItem {
                                kind: ChatItemKind::Info(format!(
                                    "workspace: {}",
                                    changed.workspace
                                )),
                            });
                            actions.push(self.rpc_action(
                                RpcTag::WorkspaceTrustStatus {
                                    workspace: changed.workspace.clone(),
                                },
                                methods::WORKSPACE_TRUST_GET,
                                json!({"workspace": changed.workspace}),
                            ));
                        }
                    }
                    Err(error) => {
                        if session_id == self.snapshot.session_id {
                            self.items.push(ChatItem {
                                kind: ChatItemKind::Error(format!("cd failed: {error}")),
                            });
                        }
                    }
                }
                actions
            }
            RpcTag::WorkspaceInit => {
                match result {
                    Ok(value) => {
                        let path = value.get("path").and_then(Value::as_str);
                        let created = value
                            .get("created")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let message = match (created, path) {
                            (true, Some(path)) => format!("created AGENTS.md at {path}"),
                            (true, None) => "created AGENTS.md".to_owned(),
                            (false, Some(path)) => format!("AGENTS.md already exists at {path}"),
                            (false, None) => "AGENTS.md already exists".to_owned(),
                        };
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Info(message),
                        });
                    }
                    Err(error) => self.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("init failed: {error}")),
                    }),
                }
                Vec::new()
            }
            RpcTag::Worktree {
                action,
                refresh_overlay,
            } => {
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<WorkspaceWorktreeResult>(value)
                        .map_err(|error| format!("invalid worktree response: {error}"))
                });
                match outcome {
                    Ok(result) => {
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Info(result.summary),
                        });
                        if refresh_overlay {
                            return self.open_overlay(OverlayKind::Worktree);
                        }
                    }
                    Err(error) => {
                        self.record_warning("worktree", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!(
                                "worktree {} failed: {error}",
                                action.as_str()
                            )),
                        });
                        if refresh_overlay
                            && let Some(overlay) = self.overlay.as_mut()
                            && overlay.kind == OverlayKind::Worktree
                        {
                            overlay.detail = Some(format!("error: {error}"));
                        }
                    }
                }
                Vec::new()
            }
            RpcTag::QueueList { session_id } => {
                if session_id != self.snapshot.session_id {
                    return Vec::new();
                }
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<QueueListResult>(value)
                        .map_err(|error| format!("invalid queue response: {error}"))
                });
                match outcome {
                    Ok(list) => {
                        self.apply_queue(list.queue);
                        if self.writer
                            && !self.queue.is_empty()
                            && self.active_turn.is_none()
                            && !self.turn_starting
                        {
                            self.turn_starting = true;
                            return vec![self.queue_run_next_action()];
                        }
                    }
                    Err(error) => self.record_warning("queue", error),
                }
                Vec::new()
            }
            RpcTag::QueueEnqueue { session_id, queued } => {
                if session_id != self.snapshot.session_id {
                    return Vec::new();
                }
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<QueueEnqueueResult>(value)
                        .map_err(|error| format!("invalid queue response: {error}"))
                });
                match outcome {
                    Ok(enqueued) => self.apply_queue(enqueued.queue),
                    Err(error) => {
                        self.queue.retain(|item| item.id != queued.id);
                        self.record_warning("queue", error.clone());
                        if self.composer.text.trim().is_empty() {
                            self.composer.set_text(queued.text);
                            self.pending_attachments = queued.attachments;
                        }
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("queue failed: {error}")),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::QueueRemove {
                session_id,
                queue_id: _,
            } => {
                if session_id != self.snapshot.session_id {
                    return Vec::new();
                }
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<QueueRemoveResult>(value)
                        .map_err(|error| format!("invalid queue response: {error}"))
                });
                match outcome {
                    Ok(removed) => self.apply_queue(removed.queue),
                    Err(error) => {
                        self.record_warning("queue", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("queue update failed: {error}")),
                        });
                        return vec![self.queue_list_action()];
                    }
                }
                Vec::new()
            }
            RpcTag::QueueRunNext { session_id } => {
                if session_id != self.snapshot.session_id {
                    return Vec::new();
                }
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<QueueRunNextResult>(value)
                        .map_err(|error| format!("invalid queue response: {error}"))
                });
                match outcome {
                    Ok(next) => {
                        self.apply_queue(next.queue);
                        if let Some(turn) = next.turn {
                            self.turn_starting = true;
                            if !turn.provider.is_empty() {
                                self.snapshot.provider = turn.provider;
                            }
                            if !turn.model.is_empty() {
                                self.snapshot.model = turn.model;
                            }
                        } else {
                            self.turn_starting = false;
                        }
                    }
                    Err(error) => {
                        self.turn_starting = false;
                        self.record_warning("queue", error.clone());
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("queued turn failed: {error}")),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::TurnSteer { session_id, queued } => {
                if session_id != self.snapshot.session_id {
                    return Vec::new();
                }
                let outcome = result.and_then(|value| {
                    serde_json::from_value::<TurnSteerResult>(value)
                        .map_err(|error| format!("invalid steer response: {error}"))
                });
                match outcome {
                    Ok(steered) => {
                        self.apply_queue(steered.queue);
                        if steered.steered {
                            self.items.push(ChatItem {
                                kind: ChatItemKind::Info("steering active turn".to_owned()),
                            });
                        } else if steered.queued.is_some() {
                            self.items.push(ChatItem {
                                kind: ChatItemKind::Info(format!(
                                    "queued ({} pending)",
                                    self.queue.len()
                                )),
                            });
                        }
                        if self.writer
                            && !self.queue.is_empty()
                            && self.active_turn.is_none()
                            && !self.turn_starting
                        {
                            self.turn_starting = true;
                            return vec![self.queue_run_next_action()];
                        }
                    }
                    Err(error) => {
                        self.record_warning("steer", error.clone());
                        if self.composer.text.trim().is_empty() {
                            self.composer.set_text(queued.text);
                            self.pending_attachments = queued.attachments;
                        }
                        self.items.push(ChatItem {
                            kind: ChatItemKind::Error(format!("steer failed: {error}")),
                        });
                    }
                }
                Vec::new()
            }
            RpcTag::PromptHistory { query, append } => {
                self.apply_prompt_history_result(&query, append, result);
                Vec::new()
            }
        }
    }

    fn apply_prompt_history_result(
        &mut self,
        query: &str,
        append: bool,
        result: Result<Value, String>,
    ) {
        let Some(overlay) = self.overlay.as_mut() else {
            return;
        };
        if overlay.kind != OverlayKind::History || overlay.filter != query {
            return;
        }
        overlay.loading = false;
        overlay.loading_more = false;
        let result = match result.map_err(|error| error.to_string()).and_then(|value| {
            serde_json::from_value::<PromptHistorySearchResult>(value)
                .map_err(|error| format!("invalid prompt history response: {error}"))
        }) {
            Ok(result) => result,
            Err(error) => {
                overlay.detail = Some(format!("history search failed: {error}"));
                return;
            }
        };
        if !append {
            overlay.items.clear();
        }
        for entry in result.entries {
            let PromptHistoryEntry {
                session_id,
                text,
                timestamp,
            } = entry;
            let exists = overlay.items.iter().any(|item| {
                item.label == text
                    && item.data.get("session_id").and_then(Value::as_str)
                        == Some(session_id.as_str())
            });
            if exists {
                continue;
            }
            let detail = timestamp
                .as_deref()
                .map(|value| format!("{session_id}  ?  {value}"))
                .unwrap_or_else(|| session_id.clone());
            overlay.items.push(OverlayItem {
                label: text.clone(),
                detail,
                data: json!({
                    "session_id": session_id,
                    "prompt": text,
                    "timestamp": timestamp
                }),
            });
        }
        overlay.next_cursor = result.next_cursor;
        overlay.selected = overlay.selected.min(overlay.items.len().saturating_sub(1));
    }

    fn populate_overlay(&mut self, overlay: &mut Overlay, result: Value) {
        overlay.loading = false;
        match overlay.kind {
            OverlayKind::Sessions => {
                overlay.items = result
                    .get("sessions")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|session| {
                        let id = session["session_id"].as_str().unwrap_or_default();
                        let name = session["task"]
                            .as_str()
                            .or_else(|| session["prompt"].as_str())
                            .unwrap_or(id);
                        OverlayItem {
                            label: format!(
                                "{name} · {}/{} · {} msgs · {}",
                                session["provider"].as_str().unwrap_or("?"),
                                session["model"].as_str().unwrap_or("?"),
                                session["message_count"].as_u64().unwrap_or(0),
                                session["updated_at"].as_str().unwrap_or("")
                            ),
                            detail: format!(
                                "{id}\nworkspace: {}\nturn: {}",
                                session["workspace"].as_str().unwrap_or(""),
                                session["turn_state"].as_str().unwrap_or("idle")
                            ),
                            data: json!({"session_id": id}),
                        }
                    })
                    .collect();
            }
            OverlayKind::Models => {
                let active_provider = result["active_provider"].as_str().unwrap_or_default();
                let active_model = result["active_model"].as_str().unwrap_or_default();
                let models = result
                    .get("models")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let configured: Vec<(String, String)> = models
                    .iter()
                    .filter_map(|model| {
                        Some((
                            model["provider"].as_str()?.to_owned(),
                            model["model"].as_str()?.to_owned(),
                        ))
                    })
                    .collect();
                let mut items = models
                    .iter()
                    .map(|model| {
                        let provider = model["provider"].as_str().unwrap_or_default();
                        let model_id = model["model"].as_str().unwrap_or_default();
                        let active = provider == active_provider && model_id == active_model;
                        OverlayItem {
                            label: format!(
                                "{} {provider}/{model_id} [{}] · {} · key={} · {}",
                                if active { "*" } else { " " },
                                model["protocol"].as_str().unwrap_or("?"),
                                if model["available"].as_bool().unwrap_or(false) {
                                    "available"
                                } else {
                                    "unavailable"
                                },
                                if model["key_configured"].as_bool().unwrap_or(false) {
                                    "configured"
                                } else {
                                    "missing"
                                },
                                model["enabled"].as_bool().unwrap_or(false)
                            ),
                            detail: model_overlay_detail(model),
                            data: json!({"provider": provider, "model": model_id}),
                        }
                    })
                    .collect::<Vec<_>>();
                let mut first_new = None;
                let mut new_count = 0usize;
                if let Some(discovery) = &self.model_discovery {
                    for model_id in &discovery.models {
                        let key = (discovery.provider.clone(), model_id.clone());
                        if configured.contains(&key) {
                            continue;
                        }
                        first_new.get_or_insert(items.len());
                        new_count += 1;
                        items.push(OverlayItem {
                            label: format!(
                                "+ {}/{} [new] · {} · discovered",
                                discovery.provider, model_id, discovery.protocol
                            ),
                            detail: format!(
                                "provider: {}\nprotocol: {}\nendpoint: {}\nEnter adds the model and sets it as default",
                                discovery.provider, discovery.protocol, discovery.url
                            ),
                            data: json!({
                                "provider": discovery.provider,
                                "model": model_id,
                                "protocol": discovery.protocol,
                                "discovered": true
                            }),
                        });
                    }
                    overlay.detail = Some(format!(
                        "discovered {} model(s) for {} · {} new",
                        discovery.models.len(),
                        discovery.provider,
                        new_count
                    ));
                }
                overlay.items = items;
                if let Some(index) = first_new {
                    overlay.selected = index;
                } else {
                    overlay.selected = overlay.selected.min(overlay.items.len().saturating_sub(1));
                }
            }
            OverlayKind::Providers => {
                let mut items = Vec::new();
                if let Some(providers) = result.get("providers").and_then(Value::as_array) {
                    for provider in providers {
                        let id = provider["provider"].as_str().unwrap_or_default();
                        let protocols = protocol_summary(&provider["protocols"]);
                        let enabled = result
                            .get("models")
                            .and_then(Value::as_array)
                            .and_then(|models| {
                                models
                                    .iter()
                                    .find(|model| model["provider"].as_str() == Some(id))
                            })
                            .and_then(|model| model["enabled"].as_bool())
                            .unwrap_or(true);
                        items.push(OverlayItem {
                            label: format!("{id}  {protocols}"),
                            detail: format!("{id}\n{protocols}"),
                            data: json!({"provider": id, "enabled": enabled}),
                        });
                    }
                }
                if items.is_empty() {
                    if let Some(models) = result.get("models").and_then(Value::as_array) {
                        for model in models {
                            let id = model["provider"].as_str().unwrap_or_default();
                            if items
                                .iter()
                                .any(|item: &OverlayItem| item.data["provider"] == id)
                            {
                                continue;
                            }
                            items.push(OverlayItem {
                                label: id.to_owned(),
                                detail: id.to_owned(),
                                data: json!({"provider": id, "enabled": model["enabled"]}),
                            });
                        }
                    }
                }
                overlay.items = items;
            }
            OverlayKind::Permissions => {
                self.permission = result["approval_mode"]
                    .as_str()
                    .and_then(parse_approval_mode)
                    .unwrap_or(self.permission);
                overlay.items = APPROVAL_CYCLE
                    .iter()
                    .map(|mode| OverlayItem {
                        label: format!(
                            "{} {}",
                            if *mode == self.permission { "*" } else { " " },
                            mode.as_str()
                        ),
                        detail: permission_description(*mode).to_owned(),
                        data: json!({"mode": mode}),
                    })
                    .collect();
                overlay.detail = Some(format!(
                    "{}\nsandbox: {}\n{}",
                    result["policy_summary"].as_str().unwrap_or(""),
                    result["sandbox"]["backend"].as_str().unwrap_or(""),
                    result["sandbox"]["capabilities"]["notes"]
                        .as_array()
                        .map(|notes| {
                            notes
                                .iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .unwrap_or_default()
                ));
            }
            OverlayKind::Memory => {
                overlay.items = result
                    .get("entries")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|entry| {
                        let name = entry["name"].as_str().unwrap_or_default();
                        let scope = entry["scope"].as_str().unwrap_or("workspace");
                        OverlayItem {
                            label: format!(
                                "{scope}:{name} · {} bytes",
                                entry["size_bytes"].as_u64().unwrap_or(0)
                            ),
                            detail: String::new(),
                            data: json!({"name": name, "scope": scope}),
                        }
                    })
                    .collect();
            }
            OverlayKind::Skills => {
                overlay.items = result
                    .get("skills")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|skill| OverlayItem {
                        label: skill["name"].as_str().unwrap_or_default().to_owned(),
                        detail: skill["description"].as_str().unwrap_or_default().to_owned(),
                        data: json!({
                            "name": skill["name"],
                            "enabled": skill["enabled"]
                        }),
                    })
                    .collect();
            }
            OverlayKind::Plugins => {
                overlay.items = result
                    .get("plugins")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|plugin| {
                        let id = plugin["id"].as_str().unwrap_or_default();
                        OverlayItem {
                            label: format!(
                                "{id} v{} · {} · {} · {}",
                                plugin["version"].as_str().unwrap_or("?"),
                                plugin["kind"].as_str().unwrap_or("?"),
                                if plugin["enabled"].as_bool().unwrap_or(false) {
                                    "enabled"
                                } else {
                                    "disabled"
                                },
                                if plugin["healthy"].as_bool().unwrap_or(false) {
                                    "healthy"
                                } else {
                                    "unhealthy"
                                }
                            ),
                            detail: plugin["detail"].as_str().unwrap_or_default().to_owned(),
                            data: json!({"id": id, "enabled": plugin["enabled"]}),
                        }
                    })
                    .collect();
            }
            OverlayKind::Subagents => self.populate_subagents_overlay(overlay, result),
            OverlayKind::Mcp => match serde_json::from_value::<McpInspectResult>(result) {
                Ok(inspect) => {
                    overlay.detail = Some(format!(
                        "{} server(s) · {} tool(s) · {} resource(s) · {} template(s) · {} prompt(s) · {} subscription(s)",
                        inspect.servers.len(),
                        inspect.tools.len(),
                        inspect.resources.len(),
                        inspect.templates.len(),
                        inspect.prompts.len(),
                        inspect.subscriptions.len()
                    ));
                    let mut items = Vec::new();
                    for server in inspect.servers {
                        let state = if !server.enabled {
                            "disabled"
                        } else if server.connected {
                            "connected"
                        } else {
                            "unavailable"
                        };
                        let mut detail = if server.capabilities.is_empty() {
                            "no capabilities advertised".to_owned()
                        } else {
                            format!("capabilities: {}", server.capabilities.join(", "))
                        };
                        if let Some(error) = &server.error {
                            detail.push_str(&format!("\nerror: {error}"));
                        }
                        items.push(OverlayItem {
                            label: format!(
                                "server {} · {} · {} tools · {} resources · {} templates · {} prompts",
                                server.name,
                                state,
                                server.tool_count,
                                server.resource_count,
                                server.template_count,
                                server.prompt_count
                            ),
                            detail,
                            data: json!({"kind": "server", "name": server.name}),
                        });
                    }
                    for tool in inspect.tools {
                        items.push(OverlayItem {
                            label: format!("tool {} · mcp", tool.name),
                            detail: tool.description,
                            data: json!({"kind": "tool", "name": tool.name}),
                        });
                    }
                    for resource in inspect.resources {
                        let mime = resource
                            .mime_type
                            .as_deref()
                            .map(|mime| format!("\n{mime}"))
                            .unwrap_or_default();
                        let subscribed = inspect.subscriptions.iter().any(|subscription| {
                            subscription.server == resource.server
                                && subscription.uri == resource.uri
                        });
                        items.push(OverlayItem {
                            label: format!(
                                "resource {} · {} · {}",
                                resource.server, resource.uri, resource.name
                            ),
                            detail: format!("{}{mime}", resource.description),
                            data: json!({
                                "kind": "resource",
                                "server": resource.server,
                                "uri": resource.uri,
                                "subscribed": subscribed
                            }),
                        });
                    }
                    for subscription in inspect.subscriptions {
                        items.push(OverlayItem {
                            label: format!(
                                "subscription {} · {}",
                                subscription.server, subscription.uri
                            ),
                            detail: "subscribed to resource update events".to_owned(),
                            data: json!({
                                "kind": "subscription",
                                "server": subscription.server,
                                "uri": subscription.uri,
                                "subscribed": true
                            }),
                        });
                    }
                    for template in inspect.templates {
                        let mime = template
                            .mime_type
                            .as_deref()
                            .map(|mime| format!("\n{mime}"))
                            .unwrap_or_default();
                        items.push(OverlayItem {
                            label: format!(
                                "template {} · {} · {}",
                                template.server, template.uri_template, template.name
                            ),
                            detail: format!("{}{mime}", template.description),
                            data: json!({
                                "kind": "template",
                                "server": template.server,
                                "uri_template": template.uri_template
                            }),
                        });
                    }
                    for prompt in inspect.prompts {
                        let arguments = prompt
                            .arguments
                            .iter()
                            .map(|argument| {
                                format!(
                                    "{}{}",
                                    argument.name,
                                    if argument.required { "*" } else { "" }
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        let mut detail = prompt.description;
                        if !arguments.is_empty() {
                            detail.push_str(&format!("\narguments: {arguments}"));
                        }
                        items.push(OverlayItem {
                            label: format!("prompt {} · {}", prompt.server, prompt.name),
                            detail,
                            data: json!({
                                "kind": "prompt",
                                "server": prompt.server,
                                "name": prompt.name
                            }),
                        });
                    }
                    overlay.items = items;
                }
                Err(error) => {
                    overlay.detail = Some(format!("invalid MCP inspect response: {error}"));
                }
            },
            OverlayKind::Agents => {
                overlay.items = result
                    .get("agents")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|agent| OverlayItem {
                        label: format!(
                            "{} ({}) · {}",
                            agent["name"].as_str().unwrap_or("?"),
                            agent["id"].as_str().unwrap_or("?"),
                            agent["policy"].as_str().unwrap_or("?")
                        ),
                        detail: agent["description"].as_str().unwrap_or_default().to_owned(),
                        data: json!({"id": agent["id"]}),
                    })
                    .collect();
            }
            OverlayKind::Review => {
                overlay.title =
                    format!("Review ({})", result["mode"].as_str().unwrap_or("standard"));
                overlay.detail = Some(format!(
                    "{}\n{} changed file(s)",
                    result["summary"].as_str().unwrap_or(""),
                    result["changed_files"].as_u64().unwrap_or(0)
                ));
                overlay.items = result
                    .get("findings")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|finding| {
                        let file = finding["file"].as_str().unwrap_or("(workspace)");
                        let line = finding["line"].as_u64().unwrap_or(0);
                        OverlayItem {
                            label: format!(
                                "[{}] {}:{} · {} ({:.2})",
                                finding["severity"].as_str().unwrap_or("info"),
                                file,
                                line,
                                finding["rule"].as_str().unwrap_or("unknown"),
                                finding["confidence"].as_f64().unwrap_or(0.0)
                            ),
                            detail: format!(
                                "evidence: {}\nfix: {}",
                                finding["evidence"].as_str().unwrap_or(""),
                                finding["recommendation"].as_str().unwrap_or("")
                            ),
                            data: finding.clone(),
                        }
                    })
                    .collect();
            }
            OverlayKind::Audit => {
                overlay.items = result
                    .get("records")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|record| OverlayItem {
                        label: format!(
                            "{} {} {} {} {}",
                            record["timestamp"].as_str().unwrap_or(""),
                            if record["ok"].as_bool().unwrap_or(false) {
                                "ok"
                            } else {
                                "fail"
                            },
                            record["decision"].as_str().unwrap_or(""),
                            record["tool"].as_str().unwrap_or(""),
                            record["resource"].as_str().unwrap_or("")
                        ),
                        detail: pretty_json(record),
                        data: record.clone(),
                    })
                    .collect();
            }
            OverlayKind::Config => {
                if result.get("output_verbosity").is_some() {
                    let verbosity = result["output_verbosity"].as_str().unwrap_or("default");
                    let summary = result["reasoning_summary"].as_str().unwrap_or("auto");
                    overlay.items = vec![
                        OverlayItem {
                            label: format!("Output verbosity: {verbosity}"),
                            detail: "Enter cycles default, concise, detailed".to_owned(),
                            data: json!({"field": "output_verbosity", "value": verbosity}),
                        },
                        OverlayItem {
                            label: format!("Reasoning summary: {summary}"),
                            detail: "Enter cycles auto, off, detailed".to_owned(),
                            data: json!({"field": "reasoning_summary", "value": summary}),
                        },
                    ];
                    overlay.detail =
                        Some("Changes are persisted by Core through agent.config.set.".to_owned());
                    overlay.footer = "↑↓ choose · Enter cycle · Esc close".to_owned();
                } else {
                    overlay.detail = Some(pretty_json(&result));
                    overlay.footer = "Esc close".to_owned();
                }
            }
            OverlayKind::Ps => match serde_json::from_value::<ProcessListResult>(result) {
                Ok(result) => {
                    let count = result.processes.len();
                    overlay.items = result
                        .processes
                        .into_iter()
                        .map(|process| {
                            let pid = process
                                .pid
                                .map(|pid| pid.to_string())
                                .unwrap_or_else(|| "unknown".to_owned());
                            let exit = process
                                .exit_code
                                .map(|code| code.to_string())
                                .unwrap_or_else(|| "-".to_owned());
                            let started = process.started_at_unix_ms.to_string();
                            let data = serde_json::to_value(&process).unwrap_or(Value::Null);
                            OverlayItem {
                                label: format!(
                                    "{} · {} · {}",
                                    process.id,
                                    process.status.as_str(),
                                    process.command
                                ),
                                detail: format!(
                                    "session: {}\nworkspace: {}\npid: {pid} · pty: {}\nexit: {exit} · started: {started}\noutput truncated: {}",
                                    process.session_id,
                                    process.workspace,
                                    if process.pty { "yes" } else { "no" },
                                    if process.output_truncated { "yes" } else { "no" },
                                ),
                                data,
                            }
                        })
                        .collect();
                    overlay.detail = Some(if count == 0 {
                        "No background processes for this session.".to_owned()
                    } else {
                        format!("{count} background process(es) for this session.")
                    });
                }
                Err(error) => {
                    overlay.detail = Some(format!("invalid process list response: {error}"));
                }
            },
            OverlayKind::Status => {
                self.apply_status(&result);
                overlay.detail = Some(status_text(self));
            }
            OverlayKind::Context => match serde_json::from_value::<SessionContextResult>(result) {
                Ok(context) => {
                    self.context_used_tokens = context.context_used_tokens;
                    self.context_remaining_tokens = context.context_remaining_tokens;
                    self.effective_context_budget_tokens = context.effective_context_budget_tokens;
                    overlay.items = context
                        .sources
                        .iter()
                        .map(|source| {
                            let path = source.path.as_deref().unwrap_or("injected by Core");
                            OverlayItem {
                                label: format!("{} · {}", source.kind.as_str(), source.label),
                                detail: format!(
                                    "{} · {} bytes{}",
                                    path,
                                    source.bytes,
                                    if source.truncated {
                                        " · truncated"
                                    } else {
                                        ""
                                    }
                                ),
                                data: serde_json::to_value(source).unwrap_or(Value::Null),
                            }
                        })
                        .collect();
                    if overlay.items.is_empty() {
                        overlay.items.push(OverlayItem {
                            label: "No injected system context sources.".to_owned(),
                            detail: String::new(),
                            data: Value::Null,
                        });
                    }
                    overlay.detail = Some(format!(
                        "active window: {} used / {} tokens ({} remaining)\nhistory: {} message(s), active window {} message(s), context start {}\nlimits: {} context tokens · compact {:.0}% · {} output reserve",
                        context.context_used_tokens,
                        context.effective_context_budget_tokens,
                        context.context_remaining_tokens,
                        context.history_messages,
                        context.window_messages,
                        context.context_start,
                        context.context_window,
                        context.compact_threshold * 100.0,
                        context.max_output_tokens,
                    ));
                }
                Err(error) => {
                    overlay.detail = Some(format!("invalid context response: {error}"));
                }
            },
            OverlayKind::Features => {}
            OverlayKind::Hooks => match serde_json::from_value::<HookListResult>(result) {
                Ok(list) => {
                    overlay.items = list
                        .hooks
                        .iter()
                        .map(|hook| OverlayItem {
                            label: format!("{} · #{}", hook.event, hook.index),
                            detail: hook.command.clone(),
                            data: serde_json::to_value(hook).unwrap_or(Value::Null),
                        })
                        .collect();
                    if overlay.items.is_empty() {
                        overlay.items.push(OverlayItem {
                            label: "No lifecycle hooks configured.".to_owned(),
                            detail: String::new(),
                            data: Value::Null,
                        });
                    }
                    overlay.detail = Some(format!("{} configured hook(s)", list.hooks.len()));
                }
                Err(error) => {
                    overlay.detail = Some(format!("invalid hook list response: {error}"));
                }
            },
            OverlayKind::Daemon => match serde_json::from_value::<ServerInfoResult>(result) {
                Ok(info) => {
                    let mode = if self.server_mode {
                        if self.writer {
                            "local server (writer lease)"
                        } else {
                            "local server (read-only)"
                        }
                    } else {
                        "embedded stdio (direct writer)"
                    };
                    let lifecycle_available = self.server_mode
                        && matches!(info.transport.as_str(), "named-pipe" | "unix-socket");
                    let mut items = vec![
                        OverlayItem {
                            label: "connection".to_owned(),
                            detail: mode.to_owned(),
                            data: json!({"connection": mode}),
                        },
                        OverlayItem {
                            label: "core".to_owned(),
                            detail: format!(
                                "{} {} · protocol v{}",
                                info.server_name, info.server_version, info.protocol_version
                            ),
                            data: json!({
                                "server_name": info.server_name,
                                "server_version": info.server_version,
                                "protocol_version": info.protocol_version,
                            }),
                        },
                        OverlayItem {
                            label: "transport".to_owned(),
                            detail: info.transport.clone(),
                            data: json!({"transport": info.transport}),
                        },
                        OverlayItem {
                            label: "endpoint".to_owned(),
                            detail: info.endpoint.clone(),
                            data: json!({"endpoint": info.endpoint}),
                        },
                        OverlayItem {
                            label: "pid".to_owned(),
                            detail: info.pid.to_string(),
                            data: json!({"pid": info.pid}),
                        },
                    ];
                    if lifecycle_available {
                        items.push(OverlayItem {
                            label: "restart daemon".to_owned(),
                            detail: "Restart the local daemon and reconnect this session"
                                .to_owned(),
                            data: json!({"daemon_action": "restart"}),
                        });
                        items.push(OverlayItem {
                            label: "stop daemon".to_owned(),
                            detail: "Stop the local daemon and close this TUI".to_owned(),
                            data: json!({"daemon_action": "stop"}),
                        });
                        overlay.footer = "↑↓ choose · enter run · r refresh · esc close".to_owned();
                    } else if !self.server_mode {
                        items.push(OverlayItem {
                            label: "lifecycle".to_owned(),
                            detail:
                                "Embedded stdio Core; use `kl daemon start` for a reusable daemon"
                                    .to_owned(),
                            data: json!({"daemon_action": "none"}),
                        });
                    } else {
                        items.push(OverlayItem {
                            label: "lifecycle".to_owned(),
                            detail: "Daemon lifecycle is controlled on the server host".to_owned(),
                            data: json!({"daemon_action": "none"}),
                        });
                    }
                    overlay.detail = Some(format!(
                        "{} {}\nprotocol: v{}\ntransport: {}\nendpoint: {}\npid: {}\nsession: {mode}",
                        info.server_name,
                        info.server_version,
                        info.protocol_version,
                        info.transport,
                        info.endpoint,
                        info.pid
                    ));
                    overlay.title = "Daemon & Core".to_owned();
                    overlay.items = items;
                    self.daemon_info = Some(info);
                }
                Err(error) => {
                    overlay.detail = Some(format!("invalid server.info response: {error}"));
                }
            },
            OverlayKind::Warnings => match serde_json::from_value::<DoctorResult>(result) {
                Ok(doctor) => {
                    let mut failed = 0usize;
                    let mut items = Vec::new();
                    for check in doctor.checks {
                        if !check.ok {
                            failed += 1;
                            self.record_warning(
                                &format!("doctor/{}", check.name),
                                check.detail.clone(),
                            );
                        }
                        items.push(OverlayItem {
                            label: format!(
                                "{} {}",
                                if check.ok { "ok" } else { "warn" },
                                check.name
                            ),
                            detail: check.detail.clone(),
                            data: json!({"name": check.name, "ok": check.ok, "detail": check.detail}),
                        });
                    }
                    items.sort_by_key(|item| item.label.starts_with("ok "));
                    let retained_items = self
                        .retained_warnings
                        .iter()
                        .filter(|warning| {
                            !items.iter().any(|item| {
                                item.data.get("ok").and_then(Value::as_bool) == Some(false)
                                    && item.data.get("name").and_then(Value::as_str).is_some_and(
                                        |name| warning.source == format!("doctor/{name}"),
                                    )
                            })
                        })
                        .map(|warning| OverlayItem {
                            label: format!("retained {} ×{}", warning.source, warning.count),
                            detail: warning.message.clone(),
                            data: json!({
                                "retained": true,
                                "source": warning.source,
                                "message": warning.message,
                                "count": warning.count,
                            }),
                        })
                        .collect::<Vec<_>>();
                    let diagnostic_count = items.len();
                    let insert_at = items
                        .iter()
                        .position(|item| item.label.starts_with("ok "))
                        .unwrap_or(items.len());
                    items.splice(insert_at..insert_at, retained_items);
                    let retained = self.retained_warnings.len();
                    overlay.title = if retained == 0 {
                        format!("Warnings & diagnostics ({failed})")
                    } else {
                        format!("Warnings & diagnostics ({failed}) · {retained} retained")
                    };
                    overlay.detail = Some(if failed == 0 && retained == 0 {
                        format!(
                            "No active or retained warnings. Core {} reported {diagnostic_count} passing diagnostic check(s).",
                            doctor.core_version
                        )
                    } else {
                        format!(
                            "{failed} active warning(s), {retained} retained issue(s) across {diagnostic_count} Core diagnostic check(s)."
                        )
                    });
                    overlay.items = items;
                }
                Err(error) => {
                    overlay.detail = Some(format!("invalid kl.doctor response: {error}"));
                }
            },
            OverlayKind::Worktree => {
                match serde_json::from_value::<WorkspaceWorktreeResult>(result) {
                    Ok(result) => {
                        let count = result.worktrees.len();
                        let mut items = vec![OverlayItem {
                            label: "new worktree…".to_owned(),
                            detail: "Create an isolated detached git worktree".to_owned(),
                            data: json!({"worktree_action": "create"}),
                        }];
                        items.extend(result.worktrees.into_iter().map(|entry| {
                            let branch = entry
                                .branch
                                .clone()
                                .unwrap_or_else(|| "detached".to_owned());
                            OverlayItem {
                                label: entry.name.clone(),
                                detail: format!("{}\nHEAD {} · {}", entry.path, entry.head, branch),
                                data: json!({
                                    "name": entry.name,
                                    "path": entry.path,
                                    "head": entry.head,
                                    "branch": entry.branch,
                                }),
                            }
                        }));
                        overlay.title = format!("Worktrees · {}", result.workspace);
                        overlay.detail = Some(format!(
                            "{count} managed worktree(s) under {}/.kl/worktrees",
                            result.workspace
                        ));
                        overlay.items = items;
                    }
                    Err(error) => {
                        overlay.detail = Some(format!("invalid worktree response: {error}"));
                    }
                }
            }
            OverlayKind::Diff => {
                let diff = result["diff"].as_str().unwrap_or_default();
                let lines = if diff.trim().is_empty() {
                    vec!["Working tree is clean.".to_owned()]
                } else {
                    diff.lines().map(str::to_owned).collect()
                };
                overlay.title = "Git diff".to_owned();
                overlay.transcript = Some(TranscriptSelection {
                    lines,
                    scroll: 0,
                    cursor: 0,
                    cursor_column: 0,
                    preferred_column: None,
                    anchor: None,
                    selection_unit: TranscriptSelectionUnit::Character,
                    last_click: None,
                    find_input: false,
                    find_query: String::new(),
                    matches: Vec::new(),
                    match_index: 0,
                    prompt_lines: Vec::new(),
                    blocks: Vec::new(),
                    marked_block: None,
                    session_id: self.snapshot.session_id.clone(),
                    allow_rewind: false,
                    detailed: true,
                });
                overlay.footer = "↑↓ scroll · / find · v select · y copy · esc close".to_owned();
            }
            OverlayKind::Recap => {
                let summary = result["summary"].as_str().unwrap_or_default();
                let messages = result["messages"].as_u64().unwrap_or(0);
                let provider = result["provider"].as_str().unwrap_or("?");
                let model = result["model"].as_str().unwrap_or("?");
                let lines = if summary.trim().is_empty() {
                    vec!["No recap returned.".to_owned()]
                } else {
                    summary.lines().map(str::to_owned).collect()
                };
                overlay.title = format!("Session recap · {messages} messages · {provider}/{model}");
                overlay.transcript = Some(TranscriptSelection {
                    lines,
                    scroll: 0,
                    cursor: 0,
                    cursor_column: 0,
                    preferred_column: None,
                    anchor: None,
                    selection_unit: TranscriptSelectionUnit::Character,
                    last_click: None,
                    find_input: false,
                    find_query: String::new(),
                    matches: Vec::new(),
                    match_index: 0,
                    prompt_lines: Vec::new(),
                    blocks: Vec::new(),
                    marked_block: None,
                    session_id: self.snapshot.session_id.clone(),
                    allow_rewind: false,
                    detailed: false,
                });
                overlay.footer = "↑↓ scroll · / find · v select · y copy · esc close".to_owned();
            }
            OverlayKind::Goal => self.populate_goal_overlay(overlay, result),
            _ => {}
        }
        overlay.selected = overlay.selected.min(overlay.items.len().saturating_sub(1));
    }

    fn apply_status(&mut self, result: &Value) {
        self.snapshot.workspace = result["workspace"]
            .as_str()
            .unwrap_or(&self.snapshot.workspace)
            .to_owned();
        self.snapshot.provider = result["provider"]
            .as_str()
            .unwrap_or(&self.snapshot.provider)
            .to_owned();
        self.snapshot.model = result["model"]
            .as_str()
            .unwrap_or(&self.snapshot.model)
            .to_owned();
        self.snapshot.turn_state = result["turn_state"]
            .as_str()
            .unwrap_or(&self.snapshot.turn_state)
            .to_owned();
        self.snapshot.name = result
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| self.snapshot.name.clone());
        if let Some(path) = result.get("rollout_path").and_then(Value::as_str) {
            self.rollout_path = Some(path.to_owned());
        }
        self.context_used_tokens = result["context_used_tokens"].as_u64().unwrap_or(0);
        self.context_window = result["context_window"].as_u64().unwrap_or(0) as u32;
        self.compact_threshold = result["compact_threshold"].as_f64().unwrap_or(0.8) as f32;
        let window = u64::from(self.context_window);
        let threshold_budget = (window as f64 * f64::from(self.compact_threshold)) as u64;
        let output_budget =
            window.saturating_sub(result["max_output_tokens"].as_u64().unwrap_or(0));
        let fallback_budget = if window == 0 {
            0
        } else {
            threshold_budget.min(output_budget).max(1)
        };
        self.effective_context_budget_tokens = result["effective_context_budget_tokens"]
            .as_u64()
            .unwrap_or(fallback_budget);
        self.context_remaining_tokens =
            result["context_remaining_tokens"]
                .as_u64()
                .unwrap_or_else(|| {
                    self.effective_context_budget_tokens
                        .saturating_sub(self.context_used_tokens)
                });
        self.reasoning_effort = result["reasoning_effort"]
            .as_str()
            .unwrap_or(&self.reasoning_effort)
            .to_owned();
        self.reasoning_efforts = result
            .get("reasoning_efforts")
            .and_then(|efforts| {
                serde_json::from_value::<Vec<ReasoningEffort>>(efforts.clone()).ok()
            })
            .unwrap_or_default();
        self.apply_goal_status(result);
        if let Some(mode) = result["approval_mode"]
            .as_str()
            .and_then(parse_approval_mode)
        {
            self.permission = mode;
        }
        if let Some(active) = result["turn_active"].as_bool() {
            if active && self.active_turn.is_none() {
                self.active_turn = Some("active".to_owned());
            } else if !active && self.active_turn.as_deref() == Some("active") {
                self.active_turn = None;
            }
        }
    }

    fn apply_history(&mut self, result: &Value) {
        if let Ok(history) = serde_json::from_value::<SessionItemListResult>(result.clone()) {
            self.clear_activity_focus();
            let (items, indices) = backtrack::history_items_with_indices(&history);
            self.items = items;
            self.projected_item_indices = indices;
            self.tool_indices.clear();
            self.streaming_assistant = None;
            self.streaming_reasoning = None;
            self.streaming_plan = None;
            self.history_next_cursor = history.next_cursor;
            self.follow = true;
            self.scroll = 0;
        }
    }

    fn handle_mcp_event(&mut self, params: Value) -> Vec<AppAction> {
        let Ok(event) = serde_json::from_value::<McpEventParams>(params) else {
            return Vec::new();
        };
        let summary = match event.kind {
            McpEventKind::ResourceUpdated => format!(
                "MCP resource updated: {} · {}",
                event.server,
                event.uri.as_deref().unwrap_or("(unknown uri)")
            ),
            McpEventKind::ResourcesListChanged => {
                format!("MCP resources changed: {}", event.server)
            }
            McpEventKind::ToolsListChanged => format!("MCP tools changed: {}", event.server),
            McpEventKind::PromptsListChanged => {
                format!("MCP prompts changed: {}", event.server)
            }
        };
        let refresh = !matches!(event.kind, McpEventKind::ResourceUpdated);
        if let Some(overlay) = self.overlay.as_mut()
            && overlay.kind == OverlayKind::Mcp
            && !overlay.loading
        {
            let detail = overlay.detail.take().unwrap_or_default();
            overlay.detail = Some(if detail.is_empty() {
                summary
            } else {
                format!("{detail}\n{summary}")
            });
            if refresh {
                self.overlay = Some(Overlay::loading(OverlayKind::Mcp));
                return vec![self.rpc_action(
                    RpcTag::Overlay(OverlayKind::Mcp),
                    methods::MCP_INSPECT,
                    json!({}),
                )];
            }
        }
        Vec::new()
    }

    fn handle_core(&mut self, value: Value) -> Vec<AppAction> {
        if value.get("method").and_then(Value::as_str) == Some("connection.closed") {
            let reason = value["params"]["reason"]
                .as_str()
                .unwrap_or("connection closed")
                .to_owned();
            self.connection = ConnectionState::Reconnecting;
            if self.daemon_lifecycle {
                return Vec::new();
            }
            self.items.push(ChatItem {
                kind: ChatItemKind::Error(format!("connection lost: {reason}")),
            });
            self.record_warning("connection", reason);
            if self.server_mode {
                return vec![AppAction::Reconnect];
            }
            self.connection = ConnectionState::Disconnected;
            return Vec::new();
        }
        let params = value.get("params").cloned().unwrap_or(Value::Null);
        if value.get("method").and_then(Value::as_str) == Some(PROCESS_EVENT_METHOD) {
            return self.handle_process_event(params);
        }
        if value.get("method").and_then(Value::as_str) == Some(MCP_EVENT_METHOD) {
            return self.handle_mcp_event(params);
        }
        let event_seq = params.get("seq").and_then(Value::as_u64);
        let event = params.get("event").cloned().unwrap_or(Value::Null);
        let kind = event
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let data = event.get("data").cloned().unwrap_or(Value::Null);
        let projected_items = params
            .get("items")
            .cloned()
            .and_then(|value| {
                serde_json::from_value::<Vec<crate::protocol::exec::ItemEvent>>(value).ok()
            })
            .unwrap_or_default();
        let projected_actions = if kind == "sandbox.violation" || projected_items.is_empty() {
            Vec::new()
        } else {
            self.apply_projected_items(projected_items.clone(), event_seq)
        };
        if !projected_items.is_empty()
            && matches!(
                kind,
                "user.message"
                    | "turn.delta"
                    | "turn.reasoning"
                    | "subagent.activity"
                    | "web_search"
                    | "plan.delta"
                    | "plan.updated"
                    | "hook.prompt"
                    | "tool.started"
                    | "tool.output"
                    | "tool.completed"
                    | "context.compacted"
            )
        {
            return projected_actions;
        }
        match kind {
            "user.message" => {
                let attachments = serde_json::from_value::<Vec<AttachmentRef>>(
                    data.get("attachments")
                        .cloned()
                        .unwrap_or_else(|| json!([])),
                )
                .unwrap_or_default();
                self.items.push(ChatItem {
                    kind: ChatItemKind::User {
                        seq: event_seq,
                        text: data["text"].as_str().unwrap_or_default().to_owned(),
                        attachments,
                    },
                });
                self.streaming_assistant = None;
                self.streaming_reasoning = None;
                self.streaming_plan = None;
                self.follow = true;
                self.scroll = 0;
                Vec::new()
            }
            "conversation.rewound" => {
                let from_seq = data["from_seq"].as_u64().unwrap_or(0);
                if let Some(index) = self.items.iter().position(|item| {
                    matches!(
                        &item.kind,
                        ChatItemKind::User { seq: Some(seq), .. } if *seq == from_seq
                    )
                }) {
                    self.items.truncate(index);
                }
                self.projected_item_indices.clear();
                self.tool_indices.clear();
                self.clear_activity_focus();
                self.items.push(ChatItem {
                    kind: ChatItemKind::Info(format!("conversation rewound from seq {from_seq}")),
                });
                self.follow = true;
                self.scroll = 0;
                Vec::new()
            }
            "hook.prompt" => {
                let fragments =
                    serde_json::from_value::<Vec<crate::protocol::exec::HookPromptFragment>>(
                        data.get("fragments").cloned().unwrap_or_else(|| json!([])),
                    )
                    .unwrap_or_default();
                if let Some(text) =
                    (!fragments.is_empty()).then(|| backtrack::hook_prompt_text(&fragments))
                {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info(text),
                    });
                    self.follow = true;
                    self.scroll = 0;
                }
                Vec::new()
            }
            "subagent.activity" => {
                let Ok(activity) = serde_json::from_value::<SubagentActivity>(data) else {
                    return Vec::new();
                };
                self.items.push(ChatItem {
                    kind: ChatItemKind::Info(backtrack::subagent_activity_text(&activity)),
                });
                self.follow = true;
                if self
                    .overlay
                    .as_ref()
                    .is_some_and(|overlay| overlay.kind == OverlayKind::Subagents)
                {
                    return self.open_subagents_overlay();
                }
                Vec::new()
            }
            "plan.delta" => {
                let turn_id = data["turn_id"].as_str().unwrap_or_default();
                let delta = data["delta"].as_str().unwrap_or_default();
                if turn_id.is_empty() || delta.is_empty() {
                    return Vec::new();
                }
                let id = plan_item_id(turn_id);
                let index = if let Some(index) = self.projected_item_indices.get(&id).copied() {
                    if let ChatItemKind::ProposedPlan(text) = &mut self.items[index].kind {
                        text.push_str(delta);
                    }
                    index
                } else {
                    let index = self.items.len();
                    self.items.push(ChatItem {
                        kind: ChatItemKind::ProposedPlan(delta.to_owned()),
                    });
                    self.projected_item_indices.insert(id, index);
                    index
                };
                self.streaming_plan = Some(index);
                self.follow = true;
                self.scroll = 0;
                Vec::new()
            }
            "plan.updated" => {
                let Ok(update) = serde_json::from_value::<UpdatePlanArgs>(data) else {
                    return Vec::new();
                };
                self.items.push(ChatItem {
                    kind: ChatItemKind::Plan(update),
                });
                self.follow = true;
                self.scroll = 0;
                Vec::new()
            }
            "turn.started" => {
                let turn_id = data["turn_id"].as_str().unwrap_or_default().to_owned();
                self.active_turn = Some(turn_id);
                self.turn_starting = false;
                self.snapshot.turn_state = "working".to_owned();
                self.streaming_assistant = None;
                self.streaming_reasoning = None;
                self.streaming_plan = None;
                self.tool_indices.clear();
                self.projected_item_indices.clear();
                Vec::new()
            }
            "turn.delta" => {
                let text = data["text"].as_str().unwrap_or_default();
                if let Some(index) = self.streaming_assistant {
                    if let ChatItemKind::Assistant(existing) = &mut self.items[index].kind {
                        existing.push_str(text);
                    }
                } else {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Assistant(text.to_owned()),
                    });
                    self.streaming_assistant = Some(self.items.len() - 1);
                }
                self.follow = true;
                self.scroll = 0;
                Vec::new()
            }
            "turn.reasoning" => {
                let text = data["text"].as_str().unwrap_or_default();
                if let Some(index) = self.streaming_reasoning {
                    if let ChatItemKind::Reasoning(existing) = &mut self.items[index].kind {
                        existing.push_str(text);
                    }
                } else {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Reasoning(text.to_owned()),
                    });
                    self.streaming_reasoning = Some(self.items.len() - 1);
                }
                Vec::new()
            }
            "web_search" => {
                let call_id = data["call_id"].as_str().unwrap_or_default().to_owned();
                if call_id.is_empty() {
                    return Vec::new();
                }
                let query = data["query"]
                    .as_str()
                    .filter(|query| !query.trim().is_empty());
                let (status, summary) = match data["status"].as_str().unwrap_or("in_progress") {
                    "completed" => (ToolStatus::Ok, "search completed"),
                    "failed" | "cancelled" => (ToolStatus::Failed, "search failed"),
                    _ => (ToolStatus::Running, "searching web"),
                };
                if let Some(index) = self.tool_indices.get(&call_id).copied() {
                    if let ChatItemKind::Tool(tool) = &mut self.items[index].kind {
                        if let Some(query) = query {
                            tool.args = query.to_owned();
                        }
                        tool.status = status;
                        tool.summary = summary.to_owned();
                    }
                } else {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Tool(ToolCell {
                            call_id: call_id.clone(),
                            name: "web_search".to_owned(),
                            args: query.unwrap_or_default().to_owned(),
                            summary: summary.to_owned(),
                            output: String::new(),
                            diff: None,
                            status,
                            expanded: false,
                        }),
                    });
                    self.tool_indices.insert(call_id, self.items.len() - 1);
                }
                self.follow = true;
                self.scroll = 0;
                Vec::new()
            }
            "tool.started"
                if data.get("name").and_then(Value::as_str) == Some(UPDATE_PLAN_TOOL_NAME) =>
            {
                Vec::new()
            }
            "tool.started" => {
                let call_id = data["call_id"].as_str().unwrap_or_default().to_owned();
                let tool = ToolCell {
                    call_id: call_id.clone(),
                    name: data["name"].as_str().unwrap_or_default().to_owned(),
                    args: data["args"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| pretty_json(&data["args"])),
                    summary: String::new(),
                    output: String::new(),
                    diff: None,
                    status: ToolStatus::Running,
                    expanded: false,
                };
                self.items.push(ChatItem {
                    kind: ChatItemKind::Tool(tool),
                });
                self.tool_indices.insert(call_id, self.items.len() - 1);
                self.follow = true;
                self.scroll = 0;
                Vec::new()
            }
            "tool.output" => {
                let call_id = data["call_id"].as_str().unwrap_or_default();
                if let Some(index) = self.tool_indices.get(call_id).copied() {
                    if let ChatItemKind::Tool(tool) = &mut self.items[index].kind {
                        tool.output
                            .push_str(data["chunk"].as_str().unwrap_or_default());
                    }
                }
                Vec::new()
            }
            "tool.completed"
                if data.get("name").and_then(Value::as_str) == Some(UPDATE_PLAN_TOOL_NAME) =>
            {
                Vec::new()
            }
            "tool.completed" => {
                let call_id = data["call_id"].as_str().unwrap_or_default();
                let status = if data["ok"].as_bool().unwrap_or(false) {
                    ToolStatus::Ok
                } else {
                    ToolStatus::Failed
                };
                if let Some(index) = self.tool_indices.get(call_id).copied() {
                    if let ChatItemKind::Tool(tool) = &mut self.items[index].kind {
                        tool.status = status;
                        tool.summary = data["summary"].as_str().unwrap_or_default().to_owned();
                        if let Some(output) = data.get("output").and_then(Value::as_str) {
                            tool.output = output.to_owned();
                        }
                        tool.diff = data.get("diff").and_then(Value::as_str).map(str::to_owned);
                        tool.expanded = tool.diff.is_some();
                    }
                } else {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Tool(ToolCell {
                            call_id: call_id.to_owned(),
                            name: data["name"].as_str().unwrap_or_default().to_owned(),
                            args: String::new(),
                            summary: data["summary"].as_str().unwrap_or_default().to_owned(),
                            output: data["output"].as_str().unwrap_or_default().to_owned(),
                            diff: data.get("diff").and_then(Value::as_str).map(str::to_owned),
                            status,
                            expanded: false,
                        }),
                    });
                }
                Vec::new()
            }
            "tool.approval.requested" => {
                let resource = data["resource"].as_str().unwrap_or_default().to_owned();
                let mut resources = data
                    .get("resources")
                    .and_then(Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if resources.is_empty() && !resource.is_empty() {
                    resources.push(resource.clone());
                }
                let approval = ApprovalModal {
                    approval_id: data["approval_id"].as_str().unwrap_or_default().to_owned(),
                    turn_id: data["turn_id"].as_str().unwrap_or_default().to_owned(),
                    call_id: data["call_id"].as_str().unwrap_or_default().to_owned(),
                    name: data["name"].as_str().unwrap_or_default().to_owned(),
                    action: data["action"].as_str().unwrap_or_default().to_owned(),
                    resource,
                    resources,
                    reason: data["reason"].as_str().unwrap_or_default().to_owned(),
                    args: pretty_json(&data["args"]),
                    proposed_execpolicy_amendment: serde_json::from_value::<Vec<String>>(
                        data.get("proposed_execpolicy_amendment")
                            .cloned()
                            .unwrap_or(Value::Null),
                    )
                    .ok()
                    .filter(|tokens| !tokens.is_empty()),
                    selected: 0,
                    fullscreen: false,
                    detail_scroll: 0,
                };
                if self.auto_approve {
                    return vec![AppAction::RespondApproval {
                        approval_id: approval.approval_id,
                        decision: ApprovalDecision::Allow,
                    }];
                }
                let subject = approval
                    .resources
                    .iter()
                    .map(String::as_str)
                    .chain([
                        approval.resource.as_str(),
                        approval.action.as_str(),
                        approval.name.as_str(),
                    ])
                    .map(str::trim)
                    .find(|value| !value.is_empty())
                    .unwrap_or("tool request");
                let extra = approval.resources.len().saturating_sub(1);
                let suffix = if extra > 0 {
                    format!(" (+{extra})")
                } else {
                    String::new()
                };
                self.queue_notification(
                    NotificationKind::ApprovalRequested,
                    1,
                    format!(
                        "Approval requested: {}{suffix}",
                        truncate_chars(&notification_whitespace(subject), 80)
                    ),
                );
                if let Some(modals) = self.pending_modals.as_mut() {
                    modals.push_back(Modal::Approval(approval));
                } else {
                    self.modals.push_back(Modal::Approval(approval));
                }
                Vec::new()
            }
            "tool.approval.resolved" => {
                let approval_id = data["approval_id"].as_str().unwrap_or_default();
                self.modals.retain(|modal| {
                    !matches!(modal, Modal::Approval(value) if value.approval_id == approval_id)
                });
                if let Some(modals) = self.pending_modals.as_mut() {
                    modals.retain(|modal| {
                        !matches!(modal, Modal::Approval(value) if value.approval_id == approval_id)
                    });
                }
                if self.pending_modals.as_ref().is_some_and(VecDeque::is_empty) {
                    self.pending_modals = None;
                }
                Vec::new()
            }
            "user.input.requested" => {
                let questions = serde_json::from_value::<Vec<UserQuestion>>(
                    data.get("questions").cloned().unwrap_or_else(|| json!([])),
                )
                .unwrap_or_default();
                if questions.is_empty() {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info("ignored empty input request".to_owned()),
                    });
                    return vec![AppAction::RespondUserInput {
                        request_id: data["request_id"].as_str().unwrap_or_default().to_owned(),
                        action: UserInputAction::Cancel,
                        answers: BTreeMap::new(),
                    }];
                }
                let custom_focus = questions[0].options.is_empty();
                let input = UserInputModal {
                    request_id: data["request_id"].as_str().unwrap_or_default().to_owned(),
                    turn_id: data["turn_id"].as_str().unwrap_or_default().to_owned(),
                    call_id: data["call_id"].as_str().unwrap_or_default().to_owned(),
                    source: data["source"].as_str().unwrap_or_default().to_owned(),
                    title: data["title"]
                        .as_str()
                        .unwrap_or("KL needs your input")
                        .to_owned(),
                    selections: vec![Vec::new(); questions.len()],
                    custom: vec![String::new(); questions.len()],
                    custom_cursors: vec![0; questions.len()],
                    skipped: vec![false; questions.len()],
                    custom_focus,
                    questions,
                    index: 0,
                    selected: 0,
                    error: None,
                };
                let summary = input
                    .questions
                    .first()
                    .map(|question| {
                        if question.header.trim().is_empty() {
                            question.question.trim()
                        } else {
                            question.header.trim()
                        }
                    })
                    .filter(|value| !value.is_empty())
                    .map(notification_whitespace);
                self.queue_notification(
                    NotificationKind::AsyncQuestion,
                    1,
                    summary.map_or_else(
                        || "Question requested".to_owned(),
                        |summary| format!("Question: {}", truncate_chars(&summary, 30)),
                    ),
                );
                self.modals.push_back(Modal::UserInput(input));
                Vec::new()
            }
            "user.input.resolved" => {
                let request_id = data["request_id"].as_str().unwrap_or_default();
                self.modals.retain(|modal| {
                    !matches!(modal, Modal::UserInput(value) if value.request_id == request_id)
                });
                Vec::new()
            }
            "permissions.requested" => {
                let permissions = serde_json::from_value::<RequestPermissionProfile>(
                    data.get("permissions")
                        .cloned()
                        .unwrap_or_else(|| json!({})),
                )
                .unwrap_or_default();
                let request_id = data["request_id"].as_str().unwrap_or_default().to_owned();
                if permissions.is_empty() {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info("ignored empty permission request".to_owned()),
                    });
                    return vec![AppAction::RespondPermissions {
                        request_id,
                        permissions: RequestPermissionProfile::default(),
                        scope: PermissionGrantScope::Turn,
                        strict_auto_review: false,
                    }];
                }
                let permission = PermissionModal {
                    request_id,
                    turn_id: data["turn_id"].as_str().unwrap_or_default().to_owned(),
                    call_id: data["call_id"].as_str().unwrap_or_default().to_owned(),
                    reason: data["reason"].as_str().map(str::to_owned),
                    permissions,
                    selected: 0,
                    fullscreen: false,
                    detail_scroll: 0,
                };
                if self.auto_approve {
                    return vec![AppAction::RespondPermissions {
                        request_id: permission.request_id,
                        permissions: permission.permissions,
                        scope: PermissionGrantScope::Turn,
                        strict_auto_review: false,
                    }];
                }
                let summary = permission
                    .reason
                    .clone()
                    .filter(|reason| !reason.trim().is_empty())
                    .or_else(|| permission.summary_lines().into_iter().next())
                    .unwrap_or_else(|| "permission request".to_owned());
                self.queue_notification(
                    NotificationKind::ApprovalRequested,
                    1,
                    format!(
                        "Permissions requested: {}",
                        truncate_chars(&notification_whitespace(&summary), 80)
                    ),
                );
                if let Some(modals) = self.pending_modals.as_mut() {
                    modals.push_back(Modal::Permission(permission));
                } else {
                    self.modals.push_back(Modal::Permission(permission));
                }
                Vec::new()
            }
            "permissions.resolved" => {
                let request_id = data["request_id"].as_str().unwrap_or_default();
                self.modals.retain(|modal| {
                    !matches!(modal, Modal::Permission(value) if value.request_id == request_id)
                });
                if let Some(modals) = self.pending_modals.as_mut() {
                    modals.retain(|modal| {
                        !matches!(modal, Modal::Permission(value) if value.request_id == request_id)
                    });
                }
                if self.pending_modals.as_ref().is_some_and(VecDeque::is_empty) {
                    self.pending_modals = None;
                }
                Vec::new()
            }
            "sandbox.violation" => {
                let message = format!(
                    "{}: {}",
                    data["kind"].as_str().unwrap_or("?"),
                    data["message"].as_str().unwrap_or("")
                );
                self.record_warning("sandbox", message.clone());
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!("sandbox violation ({message})")),
                });
                Vec::new()
            }
            "audit.recorded" if self.verbose => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Info(format!(
                        "audit {}",
                        data["record_id"].as_str().unwrap_or("")
                    )),
                });
                Vec::new()
            }
            "context.compacted" => {
                let omitted = data["omitted_messages"].as_u64().unwrap_or(0);
                let estimated = data["estimated_tokens"].as_u64().unwrap_or(0);
                self.items.push(ChatItem {
                    kind: ChatItemKind::System(format!(
                        "context compacted: {omitted} messages omitted, ~{estimated} tokens"
                    )),
                });
                Vec::new()
            }
            "context.sources" => {
                if self.verbose {
                    self.items.push(ChatItem {
                        kind: ChatItemKind::System(format!(
                            "context sources: {} source(s), {} used / {} remaining",
                            data["sources"].as_array().map_or(0, Vec::len),
                            data["used_tokens"].as_u64().unwrap_or(0),
                            data["remaining_tokens"].as_u64().unwrap_or(0)
                        )),
                    });
                }
                Vec::new()
            }
            "context.window_reset" => {
                self.context_used_tokens = 0;
                self.context_remaining_tokens = self.effective_context_budget_tokens;
                self.items.push(ChatItem {
                    kind: ChatItemKind::System(format!(
                        "new context window: {} active message(s) cleared; {} history message(s) preserved",
                        data["window_messages_before"].as_u64().unwrap_or(0),
                        data["preserved_messages"].as_u64().unwrap_or(0)
                    )),
                });
                Vec::new()
            }
            "goal.updated" => {
                self.handle_goal_updated(&data);
                Vec::new()
            }
            "turn.completed" => {
                let text = data["text"].as_str().unwrap_or_default().to_owned();
                self.usage_input = self
                    .usage_input
                    .saturating_add(data["input_tokens"].as_u64().unwrap_or(0));
                self.usage_output = self
                    .usage_output
                    .saturating_add(data["output_tokens"].as_u64().unwrap_or(0));
                self.cost_usd += data["cost_usd"].as_f64().unwrap_or(0.0);
                self.finish_turn(&text, true)
            }
            "turn.failed" => {
                let message = data["message"].as_str().unwrap_or("turn failed").to_owned();
                self.record_warning("turn", message.clone());
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(message),
                });
                self.finish_turn("", false)
            }
            _ => Vec::new(),
        }
    }

    fn finish_turn(&mut self, final_text: &str, completed: bool) -> Vec<AppAction> {
        if let Some(index) = self.streaming_assistant {
            if let ChatItemKind::Assistant(text) = &mut self.items[index].kind {
                if !final_text.is_empty() {
                    *text = final_text.to_owned();
                }
            }
        } else if !final_text.is_empty() {
            self.items.push(ChatItem {
                kind: ChatItemKind::Assistant(final_text.to_owned()),
            });
        }
        let response = self
            .streaming_assistant
            .and_then(|index| match self.items.get(index).map(|item| &item.kind) {
                Some(ChatItemKind::Assistant(text)) => Some(text.as_str()),
                _ => None,
            })
            .unwrap_or(final_text);
        if completed {
            let preview = notification_whitespace(response);
            self.queue_notification(
                NotificationKind::AgentTurnComplete,
                0,
                if preview.is_empty() {
                    "Agent turn complete".to_owned()
                } else {
                    truncate_chars(&preview, 200)
                },
            );
        }
        self.active_turn = None;
        self.turn_starting = false;
        self.streaming_assistant = None;
        self.streaming_reasoning = None;
        self.streaming_plan = None;
        self.tool_indices.clear();
        self.projected_item_indices.clear();
        self.snapshot.turn_state = "idle".to_owned();
        if !self.queue.is_empty() && self.writer {
            self.turn_starting = true;
            vec![self.queue_run_next_action()]
        } else {
            Vec::new()
        }
    }
}

fn previous_char_boundary(text: &str, cursor: usize) -> usize {
    text[..cursor.min(text.len())]
        .char_indices()
        .next_back()
        .map(|(index, _)| index)
        .unwrap_or(0)
}

fn next_char_boundary(text: &str, cursor: usize) -> usize {
    let cursor = cursor.min(text.len());
    text[cursor..]
        .chars()
        .next()
        .map(|ch| cursor + ch.len_utf8())
        .unwrap_or(text.len())
}

fn insert_at_cursor(text: &mut String, cursor: &mut usize, ch: char) {
    let index = (*cursor).min(text.len());
    text.insert(index, ch);
    *cursor = index + ch.len_utf8();
}

fn delete_before_cursor(text: &mut String, cursor: &mut usize) {
    let index = (*cursor).min(text.len());
    let previous = previous_char_boundary(text, index);
    text.replace_range(previous..index, "");
    *cursor = previous;
}

fn delete_at_cursor(text: &mut String, cursor: &mut usize) {
    let index = (*cursor).min(text.len());
    let next = next_char_boundary(text, index);
    text.replace_range(index..next, "");
    *cursor = index;
}

fn slash_commands() -> Vec<(&'static str, &'static str)> {
    vec![
        ("/help", "show keyboard shortcuts"),
        ("/keymap", "show resolved keyboard bindings"),
        ("/status", "show session status and context usage"),
        ("/cost", "show accumulated usage"),
        ("/sessions", "browse and switch sessions"),
        ("/resume", "resume a saved session"),
        ("/search", "search conversation text across sessions"),
        (
            "/context",
            "show context budget, remaining tokens and sources",
        ),
        (
            "/new-context",
            "start a fresh context window without deleting history",
        ),
        ("/model", "choose the default provider/model"),
        ("/provider", "show providers and auth"),
        ("/auth", "save a provider API key"),
        ("/permissions", "choose approval mode"),
        (
            "/plan",
            "switch to the Plan agent preset; /plan <task> starts it",
        ),
        ("/recap", "summarize the session for resuming work"),
        ("/goal", "view or manage the long-running session goal"),
        ("/persistent", "toggle model-advertised persistent mode"),
        ("/memory", "list or read memory"),
        ("/skills", "browse and enable or disable skills"),
        ("/plugins", "manage plugins"),
        (
            "/mcp",
            "browse MCP servers, resources, templates and prompts",
        ),
        ("/hooks", "show configured lifecycle hooks"),
        ("/agents", "open the session and agent command center"),
        (
            "/subagents",
            "switch, message, interrupt or close this session's subagents",
        ),
        (
            "/subagent",
            "spawn a persistent read-only subagent: /subagent <prompt>",
        ),
        (
            "/side",
            "start or return from a side conversation: /side [prompt|close]",
        ),
        ("/btw", "ask a quick side question (alias of /side)"),
        ("/presets", "choose an agent preset"),
        ("/pwd", "show the current workspace"),
        ("/cd", "change the session workspace: /cd [path]"),
        ("/diff", "show git diff including untracked files"),
        ("/worktree", "list, create or remove managed git worktrees"),
        ("/review", "review the current diff"),
        ("/audit", "show recent audit records"),
        ("/config", "edit output verbosity and reasoning summary"),
        ("/debug-config", "show redacted configuration diagnostics"),
        ("/features", "show features advertised by Core"),
        ("/daemon", "show Core server status and connection"),
        ("/warnings", "show Core diagnostic warnings"),
        ("/ps", "list background processes for this session"),
        (
            "/stop",
            "stop and clear background processes for this session",
        ),
        ("/rollout", "show the current session rollout path"),
        ("/archive", "archive the current session"),
        ("/delete", "permanently delete the current session"),
        ("/mention", "insert an @ file mention"),
        ("/vim", "toggle Vim input mode"),
        ("/theme", "switch theme"),
        (
            "/tui",
            "choose fullscreen or scrollback mode for the next launch",
        ),
        (
            "/statusline",
            "configure which items appear in the status line",
        ),
        (
            "/title",
            "configure which items appear in the terminal title",
        ),
        ("/raw", "toggle raw scrollback mode: /raw [on|off|status]"),
        ("/export", "export transcript as markdown: /export [path]"),
        ("/attach", "attach a file: /attach <path>"),
        ("/compact", "compact session history"),
        ("/fork", "fork the current session"),
        ("/new", "create a new session"),
        ("/init", "create AGENTS.md for this workspace"),
        ("/rename", "rename the current session"),
        ("/effort", "set reasoning effort"),
        ("/clear", "clear the transcript view"),
        ("/transcript", "open the full transcript"),
        ("/history", "search input history across sessions"),
        ("/copy", "copy the last response or a Markdown block"),
        ("/queue", "show queued prompts"),
        ("/exit", "quit"),
        ("/quit", "quit"),
    ]
}

fn help_text() -> &'static str {
    "Arrows/Ctrl+B/F move cursor ? Ctrl/Alt+Left/Right by word ? Home/End line; Ctrl+A/E cross at edge\n\
     Backspace/Delete edit ? Ctrl+U/K kill to line start/end ? Ctrl+Y yank last kill ? Ctrl+Z undo ? Ctrl+Shift+Z redo\n\
     Enter send/steer ? Tab queue while busy ? Shift+Enter/Ctrl+J newline ? Esc interrupt/clear\n\
     Esc twice backtracks ? Left/Right or h/l pick a prompt ? Enter rewind ? Esc cancel
\
     Left on empty input opens the agent command center for session history\n\
     Ctrl+C interrupt/return from side ? double Ctrl+C quit ? Ctrl+D quit ? Ctrl+G external editor\n\
     Ctrl+/ toggle side conversation ? /side [prompt|close] ? /btw <question>\n\
     Ctrl+R search input history across sessions ? Ctrl+R/Ctrl+S step ? Up/Down recall history\n\
     Shift+Left/Alt+Up edit queued prompt ? Shift+Right/Alt+Down return queued prompt ? Ctrl+] skip question\n\
     Ctrl+X leader (Ctrl+X a agents ? Ctrl+X c main ? Ctrl+X p presets ? Ctrl+X [ select transcript) ? Ctrl+O copy last response ? Ctrl+V paste image/text\n\
     Ctrl+T transcript ? F3 find transcript ? F2 warnings ? F4 activity\n\
     Transcript: Up/Down/j/k move ? Shift+arrows select ? Ctrl/Alt+Left/Right or w/b/e word ? Home/End edge ? / find ? n/N ? m table cell/markdown ? v char/V line ? y copy\n\
     Approval: y allow ? p prefix ? a/s session ? d deny ? n/c cancel turn ? Ctrl+A fullscreen ? o thread\n\
     Ctrl+L clear terminal ? Ctrl+Space select transcript ? Shift+Tab cycle permissions ? Alt+,/Alt+. effort ? configurable previous/next permission mode (unbound) ? PageUp/PageDown scroll\n\
     ? shortcuts ? / commands (/help, /config, /goal, /persistent, /sessions, /search, /diff, /worktree, /cd, /side, /btw, /ps, /stop, /title, /statusline, /raw, /export, /copy) ? /ps Enter opens a live terminal ? @ workspace files ? /vim Vim mode"
}

fn overlay_footer(kind: OverlayKind) -> &'static str {
    match kind {
        OverlayKind::Sessions => "Enter switch · Esc close",
        OverlayKind::Models => "Enter set default/add · d discover models · Esc close",
        OverlayKind::Providers => "Enter auth · d discover models · t toggle · a auth · Esc close",
        OverlayKind::Permissions => "Enter apply · Esc close",
        OverlayKind::Memory => "Enter read · w write · d delete · Esc close",
        OverlayKind::Skills => "Enter show skill · t enable/disable · Esc close",
        OverlayKind::Plugins => "Enter toggle · r reload · i install · Esc close",
        OverlayKind::Mcp => {
            "↑↓ browse · Enter details · s subscribe/unsubscribe · r reload · Esc close"
        }
        OverlayKind::Agents => "Enter choose preset · Esc close",
        OverlayKind::Subagents => {
            "↑↓ choose · Enter switch · m message · x interrupt · c close · r refresh · Esc close"
        }
        OverlayKind::Copy => "↑↓ choose · Enter copy · Esc close",
        OverlayKind::Review => "r rerun · Enter details · Esc close",
        OverlayKind::Audit => "Enter details · Esc close",
        OverlayKind::Features | OverlayKind::Daemon | OverlayKind::Hooks => "r refresh · Esc close",
        OverlayKind::Warnings => "r refresh · d dismiss retained · Esc close",
        OverlayKind::Goal => "Enter run action · Esc close",
        OverlayKind::Ps => "↑↓ choose · Enter terminal · r refresh · /stop stop all · Esc close",
        OverlayKind::Terminal => {
            "Esc send · Ctrl+] back · Shift+↑↓ scroll · Ctrl+R resize · Ctrl+T stop"
        }
        OverlayKind::SessionSearch => {
            "↑↓ choose · Enter switch · / edit · r rerun · w workspace · a archived · Esc close"
        }
        OverlayKind::Worktree => {
            "↑↓ browse · Enter inspect · n new · d remove · r refresh · Esc close"
        }
        OverlayKind::Diff | OverlayKind::Recap => {
            "↑↓ scroll · / find · v select · y copy · Esc close"
        }
        OverlayKind::Help | OverlayKind::Keymap | OverlayKind::Config | OverlayKind::Status => {
            "Esc close"
        }
        OverlayKind::Context => "↑↓ browse sources · r refresh · Esc close",
        OverlayKind::StatusLine | OverlayKind::TerminalTitle => {
            "↑↓ choose · Space toggle · Enter save · Esc close"
        }
        OverlayKind::TuiMode => "↑↓ choose · Enter save · Esc close",
        _ => "Esc close",
    }
}

fn parse_status_items(value: &str) -> Result<Vec<StatusLineItem>, String> {
    let value = value.trim().to_ascii_lowercase();
    if matches!(value.as_str(), "off" | "none" | "clear") {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for raw in value
        .split(|character: char| character == ',' || character.is_whitespace())
        .filter(|part| !part.is_empty())
    {
        let Some(item) = StatusLineItem::parse(raw) else {
            let available = StatusLineItem::ALL
                .iter()
                .map(|item| item.as_str())
                .collect::<Vec<_>>()
                .join("|");
            return Err(format!(
                "unknown status item: {raw}; use {available}, default, or off"
            ));
        };
        if !items.contains(&item) {
            items.push(item);
        }
    }
    if items.is_empty() {
        return Err("usage: /statusline|/title [item,...|default|off]".to_owned());
    }
    Ok(items)
}

fn history_items(history: &[String], query: &str) -> Vec<OverlayItem> {
    let query = query.to_ascii_lowercase();
    history
        .iter()
        .rev()
        .filter(|entry| query.is_empty() || entry.to_ascii_lowercase().contains(&query))
        .map(|entry| OverlayItem {
            label: entry.clone(),
            detail: String::new(),
            data: Value::Null,
        })
        .collect()
}

fn copy_block_at_cursor(transcript: &TranscriptSelection) -> Option<usize> {
    let cursor = transcript.cursor;
    let mut containing: Option<(usize, usize)> = None;
    for (index, block) in transcript.blocks.iter().enumerate() {
        if cursor < block.start_line || cursor > block.end_line {
            continue;
        }
        let span = block.end_line.saturating_sub(block.start_line);
        if containing.is_none_or(|(best_span, _)| span <= best_span) {
            containing = Some((span, index));
        }
    }
    if let Some((_, index)) = containing {
        return Some(index);
    }
    transcript
        .blocks
        .iter()
        .enumerate()
        .min_by_key(|(_, block)| {
            if cursor < block.start_line {
                block.start_line - cursor
            } else {
                cursor - block.end_line
            }
        })
        .map(|(index, _)| index)
}

fn transcript_copy_payload(transcript: &TranscriptSelection) -> Option<(String, String)> {
    if let Some(block) = transcript
        .marked_block
        .and_then(|index| transcript.blocks.get(index))
    {
        return Some((
            block.text.clone(),
            format!("copied {} as Markdown", block.label),
        ));
    }
    let text = if transcript.anchor.is_some() {
        transcript_selected_text(transcript)?
    } else {
        transcript.lines.get(transcript.cursor)?.clone()
    };
    Some((text, "copied transcript selection".to_owned()))
}

pub(super) fn transcript_cursor_point(transcript: &TranscriptSelection) -> TranscriptPoint {
    transcript_point(
        &transcript.lines,
        transcript.cursor,
        transcript.cursor_column,
    )
}

pub(super) fn transcript_byte_at_display_column(text: &str, column: usize) -> usize {
    if text.is_empty() || column == 0 {
        return 0;
    }
    let mut used = 0;
    for (index, grapheme) in text.grapheme_indices(true) {
        let width = UnicodeWidthStr::width(grapheme);
        if used + width > column {
            return index;
        }
        used += width;
        if used >= column {
            return index + grapheme.len();
        }
    }
    text.len()
}

fn transcript_point(lines: &[String], line: usize, column: usize) -> TranscriptPoint {
    let line = line.min(lines.len().saturating_sub(1));
    let text = lines.get(line).map(String::as_str).unwrap_or_default();
    TranscriptPoint {
        line,
        column: transcript_byte_boundary(text, column),
    }
}

fn transcript_byte_boundary(text: &str, column: usize) -> usize {
    let mut column = column.min(text.len());
    while !text.is_char_boundary(column) {
        column -= 1;
    }
    column
}

fn transcript_grapheme_end(text: &str, column: usize) -> usize {
    let column = transcript_byte_boundary(text, column);
    if column >= text.len() {
        return text.len();
    }
    text.grapheme_indices(true)
        .find(|(start, grapheme)| column >= *start && column < start + grapheme.len())
        .map(|(start, grapheme)| start + grapheme.len())
        .unwrap_or(column)
}

fn transcript_next_grapheme_start(text: &str, column: usize) -> usize {
    let column = transcript_byte_boundary(text, column);
    text.grapheme_indices(true)
        .map(|(start, _)| start)
        .find(|start| *start > column)
        .unwrap_or(text.len())
}

fn transcript_previous_grapheme_start(text: &str, column: usize) -> usize {
    let column = transcript_byte_boundary(text, column);
    text.grapheme_indices(true)
        .map(|(start, _)| start)
        .take_while(|start| *start < column)
        .last()
        .unwrap_or(0)
}

fn transcript_word_range(text: &str, column: usize) -> std::ops::Range<usize> {
    let column = transcript_byte_boundary(text, column);
    let words = transcript_selectable_words(text);
    words
        .iter()
        .find(|word| column >= word.start && column < word.end)
        .or_else(|| words.iter().find(|word| column == word.end))
        .or_else(|| words.iter().find(|word| word.start > column))
        .cloned()
        .unwrap_or(column..column)
}

fn transcript_selectable_words(text: &str) -> Vec<std::ops::Range<usize>> {
    text.split_word_bound_indices()
        .filter(|(_, word)| word.chars().any(char::is_alphanumeric))
        .map(|(start, word)| start..start + word.len())
        .collect()
}

fn transcript_line_range(
    transcript: &TranscriptSelection,
    line: usize,
) -> Option<std::ops::Range<usize>> {
    let anchor = transcript.anchor?;
    let lines = &transcript.lines;
    let text = lines.get(line)?;
    let anchor = transcript_point(lines, anchor.line, anchor.column);
    let cursor = transcript_cursor_point(transcript);
    let (first, last) = if anchor <= cursor {
        (anchor, cursor)
    } else {
        (cursor, anchor)
    };
    if line < first.line || line > last.line {
        return None;
    }
    let (start, end) = match transcript.selection_unit {
        TranscriptSelectionUnit::Table => return None,
        TranscriptSelectionUnit::Character => {
            let start = if line == first.line { first.column } else { 0 };
            let end = if line == last.line {
                transcript_grapheme_end(text, last.column)
            } else {
                text.len()
            };
            (start, end)
        }
        TranscriptSelectionUnit::Word => {
            let anchor_range = transcript_word_range(
                lines
                    .get(anchor.line)
                    .map(String::as_str)
                    .unwrap_or_default(),
                anchor.column,
            );
            let cursor_range = transcript_word_range(
                lines
                    .get(cursor.line)
                    .map(String::as_str)
                    .unwrap_or_default(),
                cursor.column,
            );
            let (start_line, start_column, end_line, end_column) =
                if (anchor.line, anchor_range.start) <= (cursor.line, cursor_range.start) {
                    (
                        anchor.line,
                        anchor_range.start,
                        cursor.line,
                        cursor_range.end,
                    )
                } else {
                    (
                        cursor.line,
                        cursor_range.start,
                        anchor.line,
                        anchor_range.end,
                    )
                };
            if line < start_line || line > end_line {
                return None;
            }
            (
                if line == start_line { start_column } else { 0 },
                if line == end_line {
                    end_column
                } else {
                    text.len()
                },
            )
        }
        TranscriptSelectionUnit::Line => (0, text.len()),
    };
    Some(start.min(text.len())..end.min(text.len()))
}

pub(crate) fn transcript_selection_line_ranges(
    transcript: &TranscriptSelection,
    line: usize,
) -> Option<Vec<std::ops::Range<usize>>> {
    if transcript.selection_unit == TranscriptSelectionUnit::Table {
        return table::line_ranges(transcript, line);
    }
    transcript_line_range(transcript, line).map(|range| vec![range])
}

fn transcript_selected_text(transcript: &TranscriptSelection) -> Option<String> {
    if transcript.selection_unit == TranscriptSelectionUnit::Table
        && let Some(text) = table::selected_text(transcript)
    {
        return Some(text);
    }
    let anchor = transcript_point(
        &transcript.lines,
        transcript.anchor?.line,
        transcript.anchor?.column,
    );
    let cursor = transcript_cursor_point(transcript);
    let (first, last) = if anchor.line <= cursor.line {
        (anchor.line, cursor.line)
    } else {
        (cursor.line, anchor.line)
    };
    let mut text = String::new();
    for line in first..=last {
        let range = transcript_line_range(transcript, line)?;
        text.push_str(transcript.lines.get(line)?.get(range)?);
        if line != last {
            text.push('\n');
        }
    }
    Some(text)
}

fn transcript_display_column(text: &str, column: usize) -> usize {
    UnicodeWidthStr::width(&text[..transcript_byte_boundary(text, column)])
}

fn transcript_move_rows(transcript: &mut TranscriptSelection, delta: isize) {
    if transcript.lines.is_empty() {
        return;
    }
    let preferred = transcript.preferred_column.unwrap_or_else(|| {
        transcript_display_column(
            transcript
                .lines
                .get(transcript.cursor)
                .map(String::as_str)
                .unwrap_or_default(),
            transcript.cursor_column,
        )
    });
    let next = if delta < 0 {
        transcript.cursor.saturating_sub(delta.unsigned_abs())
    } else {
        transcript
            .cursor
            .saturating_add(delta as usize)
            .min(transcript.lines.len() - 1)
    };
    transcript.cursor = next;
    transcript.cursor_column =
        transcript_byte_at_display_column(&transcript.lines[next], preferred);
    transcript.preferred_column = Some(preferred);
}

fn transcript_set_cursor_line(transcript: &mut TranscriptSelection, line: usize) {
    if transcript.lines.is_empty() {
        transcript.cursor = 0;
        transcript.cursor_column = 0;
        transcript.preferred_column = None;
        return;
    }
    transcript.cursor = line.min(transcript.lines.len() - 1);
    transcript.cursor_column = transcript_byte_boundary(
        &transcript.lines[transcript.cursor],
        transcript.cursor_column,
    );
    transcript.preferred_column = None;
}

fn transcript_move_horizontal(transcript: &mut TranscriptSelection, forward: bool) {
    transcript.preferred_column = None;
    let Some(text) = transcript.lines.get(transcript.cursor) else {
        return;
    };
    transcript.cursor_column = if forward {
        transcript_next_grapheme_start(text, transcript.cursor_column)
    } else {
        transcript_previous_grapheme_start(text, transcript.cursor_column)
    };
}

fn transcript_move_word(transcript: &mut TranscriptSelection, backward: bool, to_end: bool) {
    transcript.preferred_column = None;
    if transcript.lines.is_empty() {
        return;
    }
    let current = transcript.cursor;
    let column = transcript_byte_boundary(&transcript.lines[current], transcript.cursor_column);
    let words = transcript_selectable_words(&transcript.lines[current]);
    if backward {
        if let Some(start) = words
            .iter()
            .rev()
            .find(|word| word.start < column)
            .map(|word| word.start)
        {
            transcript.cursor_column = start;
            return;
        }
        for line in (0..current).rev() {
            let words = transcript_selectable_words(&transcript.lines[line]);
            if let Some(start) = words.last().map(|word| word.start) {
                transcript.cursor = line;
                transcript.cursor_column = start;
                return;
            }
        }
        transcript.cursor = 0;
        transcript.cursor_column = 0;
        return;
    }
    let next = if to_end {
        words
            .iter()
            .find(|word| word.end > column && word.start <= column)
            .or_else(|| words.iter().find(|word| word.start > column))
            .map(|word| word.end)
    } else {
        words
            .iter()
            .find(|word| word.start > column)
            .map(|word| word.start)
    };
    if let Some(column) = next {
        transcript.cursor_column = column;
        return;
    }
    for line in current + 1..transcript.lines.len() {
        let words = transcript_selectable_words(&transcript.lines[line]);
        if let Some(word) = words.first() {
            transcript.cursor = line;
            transcript.cursor_column = if to_end { word.end } else { word.start };
            return;
        }
    }
    transcript.cursor = transcript.lines.len() - 1;
    transcript.cursor_column = transcript.lines[transcript.cursor].len();
}

fn notification_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn find_lines(lines: &[String], query: &str) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let query = query.to_ascii_lowercase();
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.to_ascii_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect()
}

fn parse_approval_mode(value: &str) -> Option<ApprovalMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "ask" => Some(ApprovalMode::Ask),
        "plan" => Some(ApprovalMode::Plan),
        "acceptedits" | "accept-edits" | "accept_edits" => Some(ApprovalMode::AcceptEdits),
        "dontask" | "dont-ask" | "dont_ask" => Some(ApprovalMode::DontAsk),
        "auto" => Some(ApprovalMode::Auto),
        "readonly" | "read-only" | "read_only" => Some(ApprovalMode::ReadOnly),
        _ => None,
    }
}

fn permission_description(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Ask => "Ask before tools selected by policy.",
        ApprovalMode::Plan => "Plan-first mode; no edits without approval.",
        ApprovalMode::AcceptEdits => "Accept workspace edits automatically.",
        ApprovalMode::DontAsk => "Deny actions that would need approval.",
        ApprovalMode::Auto => "Auto-approve policy-eligible actions.",
        ApprovalMode::ReadOnly => "Only read-only tools are allowed.",
    }
}

fn split_memory_scope(value: &str) -> (Option<String>, String) {
    if let Some(name) = value.strip_prefix("user:") {
        (Some("user".to_owned()), name.to_owned())
    } else {
        (None, value.to_owned())
    }
}

fn resolve_workspace_path(workspace: &str, raw: &str) -> PathBuf {
    let path = PathBuf::from(raw.trim().trim_matches(['"', '\'']));
    if path.is_absolute() {
        path
    } else {
        Path::new(workspace).join(path)
    }
}

fn export_output_path(
    workspace: &str,
    session_id: &str,
    requested: Option<&str>,
) -> Result<PathBuf, String> {
    let workspace = std::fs::canonicalize(workspace)
        .map_err(|error| format!("workspace is not accessible: {error}"))?;
    let candidate = match requested {
        Some(path) if Path::new(path).is_absolute() => PathBuf::from(path),
        Some(path) => workspace.join(path),
        None => workspace.join(format!(
            "kl-session-{}.md",
            sanitize_file_component(session_id)
        )),
    };
    let file_name = candidate
        .file_name()
        .ok_or_else(|| "export path must include a file name".to_owned())?;
    let parent = candidate
        .parent()
        .ok_or_else(|| "export path has no parent directory".to_owned())?;
    let parent = std::fs::canonicalize(parent)
        .map_err(|error| format!("output directory is not accessible: {error}"))?;
    if !parent.starts_with(&workspace) {
        return Err("export path is outside the workspace".to_owned());
    }
    let target = parent.join(file_name);
    match std::fs::symlink_metadata(&target) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err("export target must not be a symlink".to_owned());
        }
        Ok(metadata) if !metadata.is_file() => {
            return Err("export target must be a regular file".to_owned());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot inspect export target: {error}")),
    }
    Ok(target)
}

fn sanitize_file_component(value: &str) -> String {
    let sanitized = value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    if sanitized.is_empty() {
        "session".to_owned()
    } else {
        sanitized
    }
}

fn review_params(state: &AppState) -> Value {
    json!({
        "workspace": state.snapshot.workspace,
        "base": state.review_base,
        "mode": state.review_mode,
        "strict": state.review_strict,
        "instructions": state.review_instructions,
        "full_files": false
    })
}

fn model_overlay_detail(model: &Value) -> String {
    let capabilities = model["capabilities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "url: {}\ncontext: {} · max output: {} · effort: {}\ncapabilities: {}\n{}",
        model["url"].as_str().unwrap_or(""),
        model["context_window"].as_u64().unwrap_or(0),
        model["max_output_tokens"].as_u64().unwrap_or(0),
        model["reasoning_effort"].as_str().unwrap_or("default"),
        if capabilities.is_empty() {
            "none"
        } else {
            &capabilities
        },
        model["detail"].as_str().unwrap_or("")
    )
}

fn protocol_summary(value: &Value) -> String {
    value
        .as_object()
        .map(|object| {
            object
                .iter()
                .map(|(key, value)| format!("{key}={}", value.as_str().unwrap_or("")))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn status_text(state: &AppState) -> String {
    format!(
        "session: {}\nname: {}\nworkspace: {}\nprovider/model: {}/{}\nreasoning effort: {}\nquality: {}\nagent: {}\nturn state: {}\nactive turn: {}\ncontext: {} / {} tokens ({}%)\ncontext budget: {} / {} tokens ({} remaining)\ncompact threshold: {:.0}%\npermissions: {}\nwriter: {}\nusage: {} input / {} output tokens · ${:.4}\n{}",
        state.snapshot.session_id,
        state.snapshot.name.as_deref().unwrap_or("(unnamed)"),
        state.snapshot.workspace,
        state.snapshot.provider,
        state.snapshot.model,
        state.reasoning_effort,
        state.quality,
        state.agent.as_deref().unwrap_or("(default)"),
        state.snapshot.turn_state,
        state.active_turn.as_deref().unwrap_or("none"),
        state.context_used_tokens,
        state.context_window,
        if state.context_window == 0 {
            0
        } else {
            ((state.context_used_tokens * 100) / u64::from(state.context_window)).min(100)
        },
        state.context_used_tokens,
        state.effective_context_budget_tokens,
        state.context_remaining_tokens,
        state.compact_threshold * 100.0,
        state.permission.as_str(),
        if state.writer { "yes" } else { "no" },
        state.usage_input,
        state.usage_output,
        state.cost_usd,
        state.goal_status_text()
    )
}

pub fn index_workspace_files(workspace: &str) -> Vec<String> {
    fn visit(root: &Path, directory: &Path, output: &mut Vec<String>) {
        if output.len() >= 2000 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        let mut entries = entries.flatten().collect::<Vec<_>>();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if output.len() >= 2000 {
                return;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if matches!(
                name.as_ref(),
                ".git" | "target" | "node_modules" | ".kl" | "dist" | "build" | ".idea" | ".vscode"
            ) {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                visit(root, &path, output);
            } else if let Ok(relative) = path.strip_prefix(root) {
                output.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let root = Path::new(workspace);
    let mut files = Vec::new();
    visit(root, root, &mut files);
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;
    use crossterm::event::KeyModifiers;

    fn state() -> AppState {
        let snapshot = SessionSnapshot {
            session_id: "session-1".to_owned(),
            workspace: ".".to_owned(),
            provider: "scripted".to_owned(),
            model: "scripted".to_owned(),
            message_count: 0,
            turn_state: "idle".to_owned(),
            name: None,
            kind: crate::protocol::SessionKind::Main,
            parent_session_id: None,
        };
        AppState::new(
            snapshot,
            false,
            true,
            Theme::default(),
            Vec::new(),
            Vec::new(),
            false,
            false,
        )
    }

    fn side_state() -> AppState {
        let mut app = state();
        app.snapshot.session_id = "side-1".to_owned();
        app.snapshot.kind = SessionKind::Side;
        app.snapshot.parent_session_id = Some("parent-1".to_owned());
        app
    }

    #[test]
    fn queued_image_attachment_builds_graphics_preview_before_upload() {
        let mut app = state();
        app.graphics = GraphicsProtocol::Kitty;
        app.terminal_cell_px = Some((8, 16));
        let image = image::RgbaImage::from_pixel(64, 64, image::Rgba([36, 90, 180, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let bytes = png.into_inner();
        let byte_len = bytes.len();
        let actions =
            app.queue_attachment_bytes("diagram.png".to_owned(), "image/png".to_owned(), bytes);
        let attachment = app.pending_attachments.first().unwrap();
        let preview = attachment.preview.as_ref().unwrap();
        assert_eq!(attachment.kind, AttachmentKind::Image);
        assert_eq!(preview.protocol, GraphicsProtocol::Kitty);
        assert_eq!((preview.columns, preview.rows), (6, 3));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::UploadBytes { temp_id, name, media_type, bytes }]
                if *temp_id == attachment.temp_id
                    && name == "diagram.png"
                    && media_type == "image/png"
                    && bytes.len() == byte_len
        ));
    }

    #[test]
    fn model_overlay_detail_lists_capabilities_and_empty_fallback() {
        let detail = model_overlay_detail(&json!({
            "url": "https://example.test/chat",
            "context_window": 128000,
            "max_output_tokens": 4096,
            "reasoning_effort": "high",
            "capabilities": ["tools", "vision"],
            "detail": "configured"
        }));
        assert!(detail.contains("capabilities: tools, vision"));
        assert!(detail.contains("configured"));

        let detail = model_overlay_detail(&json!({}));
        assert!(detail.contains("capabilities: none"));
    }

    #[test]
    fn model_discovery_adds_selected_model_and_sets_default() {
        let mut app = state();
        let stale = app.handle(AppEvent::RpcResult {
            tag: RpcTag::DiscoverModels {
                provider: "local".to_owned(),
                origin: OverlayKind::Providers,
            },
            result: Ok(json!({
                "provider": "local",
                "protocol": "openai-responses",
                "url": "https://gateway.example/responses",
                "models": ["stale"]
            })),
        });
        assert!(stale.is_empty());
        assert!(app.overlay.is_none());
        assert!(app.model_discovery.is_none());

        let actions = app.open_overlay(OverlayKind::Models);
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Models),
                method,
                ..
            }] if *method == methods::PROVIDER_LIST
        ));
        let old_model = json!({
            "provider": "local",
            "model": "old-model",
            "protocol": "openai-responses",
            "url": "https://gateway.example/responses",
            "context_window": 128000,
            "compact_threshold": 0.8,
            "max_output_tokens": 8192,
            "enabled": true,
            "reasoning_effort": "default",
            "key_configured": true,
            "available": true,
            "detail": "ready"
        });
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Models),
            result: Ok(json!({
                "active_provider": "local",
                "active_model": "old-model",
                "models": [old_model],
                "providers": [{"provider": "local", "protocols": {"openai-responses": "https://gateway.example/responses"}}]
            })),
        });

        let actions = app.handle(key_event(KeyCode::Char('d'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::DiscoverModels { provider, origin },
                method,
                params,
            }] if provider == "local"
                && *origin == OverlayKind::Models
                && *method == methods::PROVIDER_MODELS
                && params["id"] == "local"
        ));

        let actions = app.handle(AppEvent::RpcResult {
            tag: RpcTag::DiscoverModels {
                provider: "local".to_owned(),
                origin: OverlayKind::Models,
            },
            result: Ok(json!({
                "provider": "local",
                "protocol": "openai-responses",
                "url": "https://gateway.example/responses",
                "models": ["old-model", "new-model"]
            })),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Models),
                method,
                ..
            }] if *method == methods::PROVIDER_LIST
        ));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Models),
            result: Ok(json!({
                "active_provider": "local",
                "active_model": "old-model",
                "models": [old_model],
                "providers": [{"provider": "local", "protocols": {"openai-responses": "https://gateway.example/responses"}}]
            })),
        });
        let overlay = app.overlay.as_ref().unwrap();
        assert_eq!(overlay.items.len(), 2);
        assert_eq!(overlay.selected, 1);
        assert_eq!(overlay.items[1].data["discovered"], true);
        assert_eq!(overlay.items[1].data["model"], "new-model");

        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::UpsertDiscoveredModel { provider, model },
                method,
                params,
            }] if provider == "local"
                && model == "new-model"
                && *method == methods::PROVIDER_MODEL_UPSERT
                && params["provider"] == "local"
                && params["model"]["id"] == "new-model"
                && params["model"]["protocol"] == "openai-responses"
        ));

        let actions = app.handle(AppEvent::RpcResult {
            tag: RpcTag::UpsertDiscoveredModel {
                provider: "local".to_owned(),
                model: "new-model".to_owned(),
            },
            result: Ok(json!({
                "provider": "local",
                "model": "new-model",
                "created": true,
                "path": "providers/local.toml",
                "models": 2
            })),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SetDefaultModel { provider, model },
                method,
                ..
            }] if provider == "local"
                && model == "new-model"
                && *method == methods::CONFIG_SET_DEFAULT_MODEL
        ));

        let actions = app.handle(AppEvent::RpcResult {
            tag: RpcTag::SetDefaultModel {
                provider: "local".to_owned(),
                model: "new-model".to_owned(),
            },
            result: Ok(json!({"provider": "local", "model": "new-model"})),
        });
        assert!(app.overlay.is_none());
        assert!(app.model_discovery.is_none());
        assert_eq!(app.snapshot.provider, "local");
        assert_eq!(app.snapshot.model, "new-model");
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SetModelPrefs {
                provider: Some(provider),
                model: Some(model),
            }] if provider == "local" && model == "new-model"
        ));
    }

    fn event_notification(kind: &str, data: Value) -> AppEvent {
        AppEvent::Core(json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": {"session_id": "session-1", "seq": 1, "event": {"type": kind, "data": data}}
        }))
    }

    fn projected_event_notification(
        kind: &str,
        data: Value,
        items: Vec<Value>,
        seq: u64,
    ) -> AppEvent {
        AppEvent::Core(json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": {
                "session_id": "session-1",
                "seq": seq,
                "event": {"type": kind, "data": data},
                "items": items
            }
        }))
    }

    #[test]
    fn reducer_tracks_hosted_web_search_progress() {
        let mut state = state();
        state.handle(event_notification(
            "web_search",
            json!({"turn_id": "turn-1", "call_id": "ws-1", "status": "in_progress"}),
        ));
        let tool = match state.items.last().map(|item| &item.kind) {
            Some(ChatItemKind::Tool(tool)) => tool,
            other => panic!("expected running search tool, got {other:?}"),
        };
        assert_eq!(tool.name, "web_search");
        assert_eq!(tool.status, ToolStatus::Running);
        assert_eq!(tool.summary, "searching web");
        assert!(tool.args.is_empty());

        state.handle(event_notification(
            "web_search",
            json!({
                "turn_id": "turn-1",
                "call_id": "ws-1",
                "status": "completed",
                "query": "rust news"
            }),
        ));
        let tool = match state.items.last().map(|item| &item.kind) {
            Some(ChatItemKind::Tool(tool)) => tool,
            other => panic!("expected completed search tool, got {other:?}"),
        };
        assert_eq!(tool.args, "rust news");
        assert_eq!(tool.status, ToolStatus::Ok);
        assert_eq!(tool.summary, "search completed");
    }

    #[test]
    fn reducer_projects_plan_updates_without_update_plan_tool_cards() {
        let mut state = state();
        state.handle(event_notification(
            "tool.started",
            json!({
                "turn_id": "turn-1",
                "call_id": "plan-call",
                "name": "update_plan",
                "args": {"plan": []}
            }),
        ));
        assert!(state.items.is_empty());

        let explanation = "Track the migration";
        let plan = json!([
            {"step": "protocol", "status": "completed"},
            {"step": "tui", "status": "in_progress"}
        ]);
        state.handle(projected_event_notification(
            "plan.updated",
            json!({
                "turn_id": "turn-1",
                "explanation": explanation,
                "plan": plan.clone()
            }),
            vec![json!({
                "type": "item.completed",
                "item": {
                    "id": "item_3_plan_update",
                    "type": "plan_update",
                    "explanation": explanation,
                    "plan": plan
                }
            })],
            3,
        ));
        assert!(matches!(
            state.items.as_slice(),
            [ChatItem {
                kind: ChatItemKind::Plan(update)
            }] if update.explanation.as_deref() == Some(explanation)
                && update.plan.len() == 2
                && update.plan[1].status == StepStatus::InProgress
        ));
        assert!(state.follow);
        let markdown = state.export_markdown();
        assert!(markdown.contains("## Updated Plan"));
        assert!(markdown.contains("Track the migration"));
        assert!(markdown.contains("[~] tui"));

        state.handle(event_notification(
            "tool.completed",
            json!({
                "turn_id": "turn-1",
                "call_id": "plan-call",
                "name": "update_plan",
                "ok": true,
                "summary": "Plan updated"
            }),
        ));
        assert_eq!(state.items.len(), 1);
    }

    #[test]
    fn reducer_projects_mcp_tool_call_without_duplicates() {
        let mut state = state();
        let id = "item_tool_63616c6c2d6d6370";
        state.handle(projected_event_notification(
            "tool.started",
            json!({
                "turn_id": "turn-1",
                "call_id": "call-mcp",
                "name": "mcp__github__create_issue",
                "args": {"title": "bug"}
            }),
            vec![json!({
                "type": "item.started",
                "item": {
                    "id": id,
                    "type": "mcp_tool_call",
                    "server": "github",
                    "tool": "create_issue",
                    "arguments": {"title": "bug"},
                    "status": "in_progress"
                }
            })],
            2,
        ));
        assert!(matches!(
            state.items.as_slice(),
            [ChatItem { kind: ChatItemKind::Tool(tool) }]
                if tool.name == "mcp__github__create_issue"
                    && tool.status == ToolStatus::Running
                    && tool.summary == "calling github/create_issue"
        ));

        state.handle(projected_event_notification(
            "tool.completed",
            json!({
                "turn_id": "turn-1",
                "call_id": "call-mcp",
                "name": "mcp__github__create_issue",
                "ok": true,
                "summary": "called mcp tool create_issue",
                "output": r##"{"content":[{"type":"text","text":"#1"}]}"##
            }),
            vec![json!({
                "type": "item.completed",
                "item": {
                    "id": id,
                    "type": "mcp_tool_call",
                    "server": "github",
                    "tool": "create_issue",
                    "arguments": {"title": "bug"},
                    "status": "completed",
                    "result": {"content": [{"type": "text", "text": "#1"}]}
                }
            })],
            3,
        ));
        assert!(matches!(
            state.items.as_slice(),
            [ChatItem { kind: ChatItemKind::Tool(tool) }]
                if tool.name == "mcp__github__create_issue"
                    && tool.status == ToolStatus::Ok
                    && tool.summary == "called mcp tool create_issue"
                    && tool.output == "#1"
        ));
    }

    #[test]
    fn reducer_projects_hook_prompt_and_raw_event_fallback() {
        let mut projected_state = state();
        let id = "item_7_hook_prompt";
        projected_state.handle(projected_event_notification(
            "hook.prompt",
            json!({
                "turn_id": "turn-1",
                "fragments": [{
                    "text": "check generated files",
                    "hook_run_id": "post_tool-7"
                }]
            }),
            vec![
                json!({
                    "type": "item.started",
                    "item": {
                        "id": id,
                        "type": "hook_prompt",
                        "fragments": [{
                            "text": "check generated files",
                            "hook_run_id": "post_tool-7"
                        }]
                    }
                }),
                json!({
                    "type": "item.completed",
                    "item": {
                        "id": id,
                        "type": "hook_prompt",
                        "fragments": [{
                            "text": "check generated files",
                            "hook_run_id": "post_tool-7"
                        }]
                    }
                }),
            ],
            7,
        ));
        assert!(matches!(
            projected_state.items.as_slice(),
            [ChatItem { kind: ChatItemKind::Info(text) }]
                if text == "hook prompt: check generated files"
        ));
        assert!(projected_state.follow);

        let mut legacy = state();
        legacy.handle(event_notification(
            "hook.prompt",
            json!({
                "turn_id": null,
                "fragments": [{
                    "text": "run focused tests",
                    "hook_run_id": "session_start-1"
                }]
            }),
        ));
        assert!(matches!(
            legacy.items.as_slice(),
            [ChatItem { kind: ChatItemKind::Info(text) }]
                if text == "hook prompt: run focused tests"
        ));
    }

    #[test]
    fn reducer_projects_view_image_lifecycle_without_duplicates() {
        let mut state = state();
        let id = "item_tool_63616c6c2d696d616765";
        state.handle(projected_event_notification(
            "tool.started",
            json!({
                "turn_id": "turn-1",
                "call_id": "call-image",
                "name": "view_image",
                "args": {"path": "diagram.png"}
            }),
            vec![json!({
                "type": "item.started",
                "item": {"id": id, "type": "image_view", "path": "diagram.png"}
            })],
            2,
        ));
        assert!(matches!(
            state.items.as_slice(),
            [ChatItem { kind: ChatItemKind::Tool(tool) }]
                if tool.name == "view_image"
                    && tool.status == ToolStatus::Running
                    && tool.args == r#"{"path":"diagram.png"}"#
        ));

        state.handle(projected_event_notification(
            "tool.completed",
            json!({
                "turn_id": "turn-1",
                "call_id": "call-image",
                "name": "view_image",
                "ok": true,
                "summary": "viewed image diagram.png",
                "output": r#"{"path":"diagram.png","media_type":"image/png"}"#
            }),
            vec![json!({
                "type": "item.completed",
                "item": {"id": id, "type": "image_view", "path": "diagram.png"}
            })],
            3,
        ));
        assert!(matches!(
            state.items.as_slice(),
            [ChatItem { kind: ChatItemKind::Tool(tool) }]
                if tool.name == "view_image"
                    && tool.status == ToolStatus::Ok
                    && tool.summary == "viewed image"
                    && tool.args == r#"{"path":"diagram.png"}"#
        ));
    }

    #[test]
    fn reducer_projects_proposed_plan_deltas_without_duplicates() {
        let mut state = state();
        let id = "item_plan_7475726e2d31";
        state.handle(projected_event_notification(
            "plan.delta",
            json!({"turn_id": "turn-1", "delta": "# Final plan\n"}),
            vec![
                json!({
                    "type": "item.started",
                    "item": {"id": id, "type": "plan", "text": ""}
                }),
                json!({
                    "type": "item.updated",
                    "item": {"id": id, "type": "plan", "text": "# Final plan\n"}
                }),
            ],
            3,
        ));
        assert!(matches!(
            state.items.as_slice(),
            [ChatItem {
                kind: ChatItemKind::ProposedPlan(text)
            }] if text == "# Final plan\n"
        ));
        assert_eq!(state.streaming_plan, Some(0));

        state.handle(projected_event_notification(
            "plan.delta",
            json!({"turn_id": "turn-1", "delta": "- verify\n"}),
            vec![json!({
                "type": "item.updated",
                "item": {
                    "id": id,
                    "type": "plan",
                    "text": "# Final plan\n- verify\n"
                }
            })],
            4,
        ));
        assert!(matches!(
            state.items.as_slice(),
            [ChatItem {
                kind: ChatItemKind::ProposedPlan(text)
            }] if text == "# Final plan\n- verify\n"
        ));
        assert_eq!(state.streaming_plan, Some(0));
        let markdown = state.export_markdown();
        assert!(markdown.contains("## Proposed Plan"));
        assert!(markdown.contains("# Final plan\n- verify"));

        let (_, _, blocks) = backtrack::plain_transcript_lines(&state.items, true);
        let block = blocks
            .iter()
            .find(|block| block.label == "Proposed plan")
            .expect("proposed plan copy block");
        assert_eq!(block.text, "# Final plan\n- verify\n");

        state.handle(event_notification(
            "turn.completed",
            json!({
                "turn_id": "turn-1",
                "status": "completed",
                "text": "",
                "input_tokens": 1,
                "output_tokens": 1
            }),
        ));
        assert_eq!(state.streaming_plan, None);
        assert_eq!(state.items.len(), 1);
    }

    #[test]
    fn reducer_prefers_projected_item_lifecycle_over_raw_events() {
        let mut state = state();
        state.handle(projected_event_notification(
            "user.message",
            json!({"turn_id": "turn-1", "text": "hello"}),
            vec![json!({
                "type": "item.completed",
                "item": {"id": "item_1_user_message", "type": "user_message", "text": "hello"}
            })],
            1,
        ));
        assert!(matches!(
            state.items.last().map(|item| &item.kind),
            Some(ChatItemKind::User { seq: Some(1), text, .. }) if text == "hello"
        ));
        state.handle(event_notification(
            "turn.started",
            json!({"turn_id": "turn-1"}),
        ));
        let actions = state.handle(projected_event_notification(
            "turn.delta",
            json!({"turn_id": "turn-1", "text": "answer"}),
            vec![
                json!({
                    "type": "item.started",
                    "item": {"id": "item_agent", "type": "agent_message", "text": ""}
                }),
                json!({
                    "type": "item.updated",
                    "item": {"id": "item_agent", "type": "agent_message", "text": "answer"}
                }),
            ],
            3,
        ));
        assert!(actions.is_empty());
        assert_eq!(
            state
                .items
                .iter()
                .filter(|item| matches!(item.kind, ChatItemKind::Assistant(_)))
                .count(),
            1
        );
        state.handle(projected_event_notification(
            "turn.completed",
            json!({
                "turn_id": "turn-1",
                "status": "completed",
                "text": "answer",
                "input_tokens": 1,
                "output_tokens": 1
            }),
            vec![json!({
                "type": "item.completed",
                "item": {"id": "item_agent", "type": "agent_message", "text": "answer"}
            })],
            4,
        ));
        assert_eq!(
            state
                .items
                .iter()
                .filter(
                    |item| matches!(&item.kind, ChatItemKind::Assistant(text) if text == "answer")
                )
                .count(),
            1
        );
    }

    #[test]
    fn reducer_updates_projected_tools_and_file_changes_without_duplicates() {
        let mut state = state();
        state.handle(projected_event_notification(
            "tool.started",
            json!({
                "turn_id": "turn-1",
                "call_id": "call-1",
                "name": "shell",
                "args": {"command": "echo hi"}
            }),
            vec![json!({
                "type": "item.started",
                "item": {
                    "id": "tool-item",
                    "type": "command_execution",
                    "command": "echo hi",
                    "aggregated_output": "",
                    "exit_code": null,
                    "status": "in_progress"
                }
            })],
            1,
        ));
        state.handle(projected_event_notification(
            "tool.output",
            json!({
                "turn_id": "turn-1",
                "call_id": "call-1",
                "stream": "stdout",
                "chunk": "hi\n"
            }),
            vec![json!({
                "type": "item.updated",
                "item": {
                    "id": "tool-item",
                    "type": "command_execution",
                    "command": "echo hi",
                    "aggregated_output": "hi\n",
                    "exit_code": null,
                    "status": "in_progress"
                }
            })],
            2,
        ));
        state.handle(projected_event_notification(
            "tool.completed",
            json!({
                "turn_id": "turn-1",
                "call_id": "call-1",
                "name": "shell",
                "ok": true,
                "summary": "exit 0"
            }),
            vec![
                json!({
                    "type": "item.completed",
                    "item": {
                        "id": "tool-item",
                        "type": "command_execution",
                        "command": "echo hi",
                        "aggregated_output": "hi\n",
                        "exit_code": 0,
                        "status": "completed"
                    }
                }),
                json!({
                    "type": "item.completed",
                    "item": {
                        "id": "change-item",
                        "type": "file_change",
                        "changes": [{"path": "new.txt", "kind": "add"}],
                        "status": "completed",
                        "diff": "+hi"
                    }
                }),
            ],
            3,
        ));
        assert_eq!(state.items.len(), 2);
        assert!(matches!(
            &state.items[0].kind,
            ChatItemKind::Tool(tool)
                if tool.name == "shell"
                    && tool.status == ToolStatus::Ok
                    && tool.output == "hi\n"
        ));
        assert!(matches!(
            &state.items[1].kind,
            ChatItemKind::Tool(tool)
                if tool.name == "file_change"
                    && tool.status == ToolStatus::Ok
                    && tool.diff.as_deref() == Some("+hi")
        ));
    }

    #[test]
    fn reducer_rehydrates_history_item_ids_for_live_updates() {
        let mut state = state();
        state.handle(AppEvent::RpcResult {
            tag: RpcTag::History,
            result: Ok(json!({
                "session_id": "session-1",
                "items": [
                    {
                        "item_id": "item_agent_message_7475726e2d31",
                        "session_id": "session-1",
                        "turn_id": "turn-1",
                        "seq": 2,
                        "status": "in_progress",
                        "revision": 1,
                        "payload": {"type": "agent_message", "text": "hel"}
                    },
                    {
                        "item_id": "item_tool_63616c6c2d31",
                        "session_id": "session-1",
                        "turn_id": "turn-1",
                        "seq": 3,
                        "status": "in_progress",
                        "revision": 1,
                        "payload": {
                            "type": "command_execution",
                            "command": "echo hi",
                            "aggregated_output": "",
                            "exit_code": null,
                            "status": "in_progress"
                        }
                    }
                ]
            })),
        });
        assert_eq!(state.items.len(), 2);
        state.handle(projected_event_notification(
            "turn.delta",
            json!({"turn_id": "turn-1", "text": "hello"}),
            vec![json!({
                "type": "item.updated",
                "item": {
                    "id": "item_agent_message_7475726e2d31",
                    "type": "agent_message",
                    "text": "hello"
                }
            })],
            4,
        ));
        state.handle(projected_event_notification(
            "tool.output",
            json!({"turn_id": "turn-1", "call_id": "call-1", "stream": "stdout", "chunk": "hi\n"}),
            vec![json!({
                "type": "item.updated",
                "item": {
                    "id": "item_tool_63616c6c2d31",
                    "type": "command_execution",
                    "command": "echo hi",
                    "aggregated_output": "hi\n",
                    "exit_code": null,
                    "status": "in_progress"
                }
            })],
            5,
        ));
        assert_eq!(state.items.len(), 2);
        assert!(matches!(
            &state.items[0].kind,
            ChatItemKind::Assistant(text) if text == "hello"
        ));
        assert!(matches!(
            &state.items[1].kind,
            ChatItemKind::Tool(tool) if tool.output == "hi\n"
        ));
    }

    #[test]
    fn reducer_tracks_turns_tools_and_queue() {
        let mut state = state();
        let actions = state.handle(event_notification(
            "turn.started",
            json!({"turn_id": "turn-1"}),
        ));
        assert!(actions.is_empty());
        state.handle(event_notification(
            "turn.delta",
            json!({"turn_id": "turn-1", "text": "hello"}),
        ));
        state.handle(event_notification(
            "tool.started",
            json!({"turn_id": "turn-1", "call_id": "call-1", "name": "read_file", "args": {"path": "x"}}),
        ));
        state.handle(event_notification(
            "tool.completed",
            json!({"turn_id": "turn-1", "call_id": "call-1", "name": "read_file", "ok": true, "summary": "read", "output": "data"}),
        ));
        state.composer.set_text("follow up");
        state.turn_starting = true;
        let actions = state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        ))));
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, AppAction::SendTurn { .. }))
        );
        assert_eq!(state.queue.len(), 1);
        state.turn_starting = false;
        let actions = state.handle(event_notification(
            "turn.completed",
            json!({"turn_id": "turn-1", "status": "completed", "text": "hello", "input_tokens": 3, "output_tokens": 2}),
        ));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::QueueRunNext { session_id },
                method: methods::QUEUE_RUN_NEXT,
                ..
            }] if session_id == "session-1"
        ));
        assert!(state.turn_starting);
        assert_eq!(state.usage_input, 3);
        assert_eq!(state.usage_output, 2);
    }

    #[test]
    fn initial_rpc_results_release_startup_after_both_complete() {
        let mut state = state();
        assert!(state.startup.is_loading(Duration::ZERO));
        state.handle(AppEvent::RpcResult {
            tag: RpcTag::Status,
            result: Err("offline".to_owned()),
        });
        assert!(state.startup.is_loading(Duration::from_secs(2)));
        state.handle(AppEvent::RpcResult {
            tag: RpcTag::History,
            result: Err("offline".to_owned()),
        });
        assert!(!state.startup.is_loading(Duration::from_secs(2)));
    }
    #[test]
    fn reducer_queues_structured_question_and_builds_answers() {
        let mut state = state();
        state.handle(event_notification(
            "user.input.requested",
            json!({
                "turn_id": "turn-1",
                "call_id": "call-1",
                "request_id": "req-1",
                "source": "ask_user",
                "title": "Choose",
                "questions": [
                    {"id": "q1", "question": "proceed?", "options": [{"label": "yes"}, {"label": "no"}], "allow_other": false},
                    {"id": "q2", "question": "details?", "allow_other": true}
                ]
            }),
        ));
        assert_eq!(state.modals.len(), 1);
        state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        ))));
        state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Char('o'),
            KeyModifiers::NONE,
        ))));
        state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Char('k'),
            KeyModifiers::NONE,
        ))));
        let actions = state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        ))));
        let [
            AppAction::RespondUserInput {
                action, answers, ..
            },
        ] = actions.as_slice()
        else {
            panic!("expected user input response");
        };
        assert_eq!(*action, UserInputAction::Submit);
        assert_eq!(
            answers["q1"],
            UserInputAnswer::Selected(vec!["yes".to_owned()])
        );
        assert_eq!(answers["q2"], UserInputAnswer::Text("ok".to_owned()));
    }

    #[test]
    fn vim_normal_mode_supports_delete_and_insert() {
        let mut state = state();
        state.vim_enabled = true;
        state.vim_mode = VimMode::Normal;
        state.composer.set_text("abc");
        state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Char('d'),
            KeyModifiers::NONE,
        ))));
        state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Char('d'),
            KeyModifiers::NONE,
        ))));
        assert_eq!(state.composer.text, "");
        state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Char('i'),
            KeyModifiers::NONE,
        ))));
        state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
        ))));
        assert_eq!(state.composer.text, "x");
    }

    #[test]
    fn auto_approve_answers_without_opening_a_modal() {
        let mut state = state();
        state.auto_approve = true;
        let actions = state.handle(event_notification(
            "tool.approval.requested",
            json!({"turn_id": "t", "call_id": "c", "approval_id": "a", "name": "shell", "action": "exec", "resource": "echo", "reason": "ask", "args": {}}),
        ));
        assert!(state.modals.is_empty());
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondApproval {
                decision: ApprovalDecision::Allow,
                ..
            }]
        ));
    }

    #[test]
    fn approval_event_preserves_all_resources_with_legacy_fallback() {
        let mut with_resources = state();
        with_resources.handle(event_notification(
            "tool.approval.requested",
            json!({
                "turn_id": "t",
                "call_id": "c",
                "approval_id": "a",
                "name": "apply_patch",
                "action": "edit",
                "resource": "src/lib.rs",
                "resources": ["src/lib.rs", "docs/plan.md"],
                "reason": "edits require approval",
                "args": {}
            }),
        ));
        let approval = match with_resources.modals.front() {
            Some(Modal::Approval(approval)) => approval,
            other => panic!("expected approval modal, got {other:?}"),
        };
        assert_eq!(
            approval.resources,
            vec!["src/lib.rs".to_owned(), "docs/plan.md".to_owned()]
        );

        let mut legacy = state();
        legacy.handle(event_notification(
            "tool.approval.requested",
            json!({
                "turn_id": "t",
                "call_id": "c",
                "approval_id": "a",
                "name": "shell",
                "action": "shell",
                "resource": "echo hi",
                "reason": "requires approval",
                "args": {}
            }),
        ));
        let approval = match legacy.modals.front() {
            Some(Modal::Approval(approval)) => approval,
            other => panic!("expected approval modal, got {other:?}"),
        };
        assert_eq!(approval.resources, vec!["echo hi".to_owned()]);
    }

    #[test]
    fn approval_modal_offers_prefix_approval_when_core_proposes_it() {
        let mut shortcut_state = state();
        let event = event_notification(
            "tool.approval.requested",
            json!({
                "turn_id": "t",
                "call_id": "c",
                "approval_id": "a",
                "name": "shell",
                "action": "shell",
                "resource": "cargo test --all",
                "reason": "shell commands require approval",
                "args": {"command": "cargo test --all"},
                "proposed_execpolicy_amendment": ["cargo", "test"]
            }),
        );
        assert!(shortcut_state.handle(event).is_empty());
        let approval = match shortcut_state.modals.front() {
            Some(Modal::Approval(approval)) => approval,
            other => panic!("expected approval modal, got {other:?}"),
        };
        assert_eq!(approval.option_count(), 5);
        let actions = shortcut_state.handle(key_event(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondApproval {
                decision: ApprovalDecision::AllowPrefix,
                ..
            }]
        ));

        let mut enter_state = state();
        enter_state.handle(event_notification(
            "tool.approval.requested",
            json!({
                "turn_id": "t",
                "call_id": "c",
                "approval_id": "a",
                "name": "shell",
                "action": "shell",
                "resource": "cargo test --all",
                "reason": "shell commands require approval",
                "args": {},
                "proposed_execpolicy_amendment": ["cargo", "test"]
            }),
        ));
        enter_state.handle(key_event(KeyCode::Right, KeyModifiers::NONE));
        let actions = enter_state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondApproval {
                decision: ApprovalDecision::AllowPrefix,
                ..
            }]
        ));
    }

    fn key_event(code: KeyCode, modifiers: KeyModifiers) -> AppEvent {
        AppEvent::Terminal(Event::Key(KeyEvent::new(code, modifiers)))
    }

    fn session_json(id: &str, name: &str, updated_at: &str) -> Value {
        json!({
            "session_id": id,
            "workspace": "D:\\project",
            "provider": "scripted",
            "model": "scripted",
            "name": name,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": updated_at,
            "message_count": 2,
            "turn_state": "idle",
            "reasoning_effort": "medium",
            "archived": false
        })
    }

    fn loaded_agent_center(app: &mut AppState, sessions: Vec<Value>) {
        app.composer.set_text("/agents");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        let request_id = match actions.as_slice() {
            [AppAction::LoadSessionList { request_id, .. }] => *request_id,
            other => panic!("expected agent center list request, got {other:?}"),
        };
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionList {
                request_id,
                append: false,
            },
            result: Ok(json!({"sessions": sessions})),
        });
    }

    #[test]
    fn backtrack_cancel_restores_full_composer_draft() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(2),
                text: "first".to_owned(),
                attachments: Vec::new(),
            },
        });
        state.composer.set_text("draft");
        state.composer.insert_str("!");
        state.composer.cursor = 2;
        state.history_recall_index = Some(0);
        state.history_recall_draft = "recalled".to_owned();

        state.begin_backtrack();
        assert!(state.backtrack.active);
        assert_eq!(state.history_recall_index, None);
        assert!(state.history_recall_draft.is_empty());

        state.cancel_backtrack();
        assert_eq!(state.composer.text, "draft!");
        assert_eq!(state.composer.cursor, 2);
        assert_eq!(state.history_recall_index, Some(0));
        assert_eq!(state.history_recall_draft, "recalled");
        state.composer.undo();
        assert_eq!(state.composer.text, "draft");
    }

    #[test]
    fn esc_enters_backtrack_and_enter_rewinds_selected_prompt() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(2),
                text: "first".to_owned(),
                attachments: Vec::new(),
            },
        });
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("one".to_owned()),
        });
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(4),
                text: "second".to_owned(),
                attachments: Vec::new(),
            },
        });
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("two".to_owned()),
        });

        state.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.backtrack.primed);
        assert!(!state.backtrack.active);
        assert!(state.overlay.is_none());

        state.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!state.backtrack.primed);
        assert!(state.backtrack.active);
        assert_eq!(state.backtrack.selected_seq, Some(4));
        let prompt_lines = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .expect("transcript overlay")
            .prompt_lines
            .clone();
        assert_eq!(prompt_lines.len(), 2);
        assert!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .transcript
                .as_ref()
                .unwrap()
                .allow_rewind
        );

        state.handle(key_event(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(state.backtrack.selected_seq, Some(2));
        assert_eq!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .transcript
                .as_ref()
                .unwrap()
                .cursor,
            prompt_lines[0].0
        );

        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { tag: RpcTag::Rewind, params, .. }] if params["from_seq"] == 2
        ));

        let actions = state.handle(AppEvent::RpcResult {
            tag: RpcTag::Rewind,
            result: Ok(json!({
                "session_id": "session-1",
                "from_seq": 2,
                "prompt": "first",
                "attachments": []
            })),
        });
        assert_eq!(state.composer.text, "first");
        assert!(state.overlay.is_none());
        assert!(!state.backtrack.active);
        assert!(state.items.is_empty());
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Status,
                ..
            }]
        ));
    }

    #[test]
    fn queue_edit_shortcuts_recall_and_return_messages() {
        let mut state = state();
        state.turn_starting = true;
        state.composer.set_text("queued prompt");
        state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(state.queue.len(), 1);

        state.composer.set_text("draft");
        let actions = state.handle(key_event(KeyCode::Left, KeyModifiers::SHIFT));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::QueueRemove { queue_id, .. },
                method: methods::QUEUE_REMOVE,
                ..
            }] if !queue_id.is_empty()
        ));
        assert!(state.queue.is_empty());
        assert!(state.queue_edit.in_edit);
        assert_eq!(state.composer.text, "queued prompt\ndraft");

        let actions = state.handle(key_event(KeyCode::Right, KeyModifiers::SHIFT));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::QueueEnqueue { .. },
                method: methods::QUEUE_ENQUEUE,
                ..
            }]
        ));
        assert!(!state.queue_edit.in_edit);
        assert_eq!(state.composer.text, "draft");
        assert_eq!(
            state.queue.back().map(|queued| queued.text.as_str()),
            Some("queued prompt\ndraft")
        );

        state.composer.clear();
        let actions = state.handle(key_event(KeyCode::Up, KeyModifiers::ALT));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                method: methods::QUEUE_REMOVE,
                ..
            }]
        ));
        assert!(state.queue.is_empty());
        assert!(state.queue_edit.in_edit);
        assert_eq!(state.composer.text, "queued prompt\ndraft");
        let actions = state.handle(key_event(KeyCode::Down, KeyModifiers::ALT));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                method: methods::QUEUE_ENQUEUE,
                ..
            }]
        ));
        assert_eq!(state.queue.len(), 1);
        assert_eq!(state.composer.text, "");
    }

    #[test]
    fn queue_list_restores_core_queue_and_starts_the_next_turn() {
        let mut state = state();
        let actions = state.handle(AppEvent::RpcResult {
            tag: RpcTag::QueueList {
                session_id: "session-1".to_owned(),
            },
            result: Ok(json!({
                "queue": [{
                    "id": "q-1",
                    "prompt": "persisted follow up",
                    "attachment_ids": []
                }]
            })),
        });
        assert_eq!(state.queue.len(), 1);
        assert_eq!(state.queue[0].text, "persisted follow up");
        assert!(state.turn_starting);
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                method: methods::QUEUE_RUN_NEXT,
                ..
            }]
        ));
    }

    #[test]
    fn enter_steers_active_turn_and_tab_queues_explicitly() {
        let mut state = state();
        state.active_turn = Some("turn-1".to_owned());
        state.composer.set_text("change direction");
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [
                AppAction::PersistHistory,
                AppAction::Rpc {
                    tag: RpcTag::TurnSteer { queued, .. },
                    method: methods::TURN_STEER,
                    params,
                }
            ] if queued.text == "change direction"
                && params["queue_id"] == queued.id
        ));
        assert!(state.queue.is_empty());
        assert!(state.composer.text.is_empty());

        state.composer.set_text("queue this one");
        let actions = state.handle(key_event(KeyCode::Tab, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [
                AppAction::PersistHistory,
                AppAction::Rpc {
                    method: methods::QUEUE_ENQUEUE,
                    ..
                }
            ]
        ));
        assert_eq!(state.queue.len(), 1);
        assert_eq!(state.queue[0].text, "queue this one");
        assert!(state.active_turn.is_some());
    }

    #[test]
    fn steer_falls_back_to_persisted_queue_when_turn_finishes_first() {
        let mut state = state();
        let actions = state.handle(AppEvent::RpcResult {
            tag: RpcTag::TurnSteer {
                session_id: "session-1".to_owned(),
                queued: QueuedPrompt {
                    id: "q-fallback".to_owned(),
                    text: "late steer".to_owned(),
                    attachment_ids: Vec::new(),
                    attachments: Vec::new(),
                },
            },
            result: Ok(json!({
                "turn_id": "turn-1",
                "steered": false,
                "queued": {
                    "id": "q-fallback",
                    "prompt": "late steer",
                    "attachment_ids": []
                },
                "queue": [{
                    "id": "q-fallback",
                    "prompt": "late steer",
                    "attachment_ids": []
                }]
            })),
        });
        assert_eq!(state.queue.len(), 1);
        assert!(state.turn_starting);
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                method: methods::QUEUE_RUN_NEXT,
                ..
            }]
        ));
    }

    #[test]
    fn session_picker_loads_searches_and_switches_sessions() {
        let mut state = state();
        state.composer.set_text("/sessions");
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        let request_id = match actions.as_slice() {
            [
                AppAction::LoadSessionList {
                    request_id,
                    append: false,
                    ..
                },
            ] => *request_id,
            other => panic!("expected session list request, got {other:?}"),
        };
        assert_eq!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .picker
                .as_ref()
                .unwrap()
                .mode,
            SessionPickerMode::Resume
        );

        state.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionList {
                request_id,
                append: false,
            },
            result: Ok(json!({
                "sessions": [
                    session_json("session-beta", "Beta task", "2026-01-01T00:00:00Z"),
                    session_json("session-alpha", "Alpha task", "2026-01-02T00:00:00Z")
                ],
                "next_cursor": 2
            })),
        });
        assert_eq!(state.overlay.as_ref().unwrap().items.len(), 2);
        assert_eq!(state.overlay.as_ref().unwrap().next_cursor, Some(2));

        state.handle(key_event(KeyCode::Char('/'), KeyModifiers::NONE));
        assert_eq!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .picker
                .as_ref()
                .unwrap()
                .focus,
            SessionPickerFocus::Search
        );
        assert!(state.overlay.as_ref().unwrap().filter.is_empty());
        state.handle(key_event(KeyCode::Char('b'), KeyModifiers::NONE));
        state.handle(key_event(KeyCode::Char('e'), KeyModifiers::NONE));
        assert_eq!(state.overlay.as_ref().unwrap().filter, "be");
        assert_eq!(state.overlay.as_ref().unwrap().items.len(), 1);

        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SwitchSession(session_id)] if session_id == "session-beta"
        ));
        assert!(state.overlay.is_none());
    }

    #[test]
    fn agents_resume_presets_and_pwd_commands_are_distinct() {
        let mut agents = state();
        agents.composer.set_text("/agents");
        let actions = agents.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::LoadSessionList { append: false, .. }]
        ));
        let overlay = agents.overlay.as_ref().expect("agent command center");
        assert_eq!(overlay.kind, OverlayKind::AgentCenter);
        assert_eq!(overlay.title, "Agent command center");
        assert_eq!(
            overlay.picker.as_ref().unwrap().mode,
            SessionPickerMode::AgentCenter
        );
        let params = match actions.as_slice() {
            [AppAction::LoadSessionList { params, .. }] => params,
            other => panic!("expected session list params, got {other:?}"),
        };
        assert_eq!(params.include_hidden, false);
        assert_eq!(params.limit, None);

        let mut resume = state();
        resume.composer.set_text("/resume");
        let actions = resume.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::LoadSessionList { append: false, .. }]
        ));
        assert_eq!(resume.overlay.as_ref().unwrap().kind, OverlayKind::Sessions);

        let mut presets = state();
        presets.composer.set_text("/presets");
        let actions = presets.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Agents),
                ..
            }]
        ));
        assert_eq!(presets.overlay.as_ref().unwrap().kind, OverlayKind::Agents);

        let mut pwd = state();
        pwd.composer.set_text("/pwd");
        let actions = pwd.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(matches!(
            pwd.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text == "workspace: ."
        ));
    }

    #[test]
    fn agent_center_groups_filters_children_and_skips_headers() {
        let mut app = state();
        let mut pinned = session_json("pinned-0001", "Pinned task", "2026-01-04T00:00:00Z");
        pinned["pinned"] = json!(true);
        let mut child = session_json("child-0001", "Child task", "2026-01-03T00:00:00Z");
        child["kind"] = json!("subagent");
        child["parent_session_id"] = json!("pinned-0001");
        child["status"] = json!("waiting_approval");
        child["turn_state"] = json!("waiting_approval");
        let mut working = session_json("working-01", "Working task", "2026-01-05T00:00:00Z");
        working["turn_state"] = json!("working");
        let mut archived = session_json("archived-1", "Archived task", "2026-01-01T00:00:00Z");
        archived["archived"] = json!(true);
        loaded_agent_center(&mut app, vec![pinned, child, working, archived]);

        let overlay = app.overlay.as_ref().unwrap();
        assert_eq!(overlay.kind, OverlayKind::AgentCenter);
        assert_eq!(overlay.items[0].label, "▾ Pinned  1");
        assert_eq!(overlay.selected, 1);
        assert!(overlay.items[1].label.starts_with("★ Pinned task"));
        assert!(
            overlay
                .items
                .iter()
                .any(|item| item.label.starts_with("↳ [subagent]"))
        );
        assert!(
            overlay
                .items
                .iter()
                .any(|item| item.label.starts_with("▾ Archived"))
        );

        app.handle(key_event(KeyCode::Down, KeyModifiers::NONE));
        let overlay = app.overlay.as_ref().unwrap();
        assert!(
            overlay.items[overlay.selected]
                .data
                .get("session_id")
                .is_some()
        );
        assert!(overlay.items[overlay.selected].data["session_id"] == "working-01");

        app.handle(key_event(KeyCode::Char('g'), KeyModifiers::CONTROL));
        let overlay = app.overlay.as_ref().unwrap();
        assert_eq!(
            overlay.picker.as_ref().unwrap().grouping,
            AgentCenterGrouping::Status
        );
        let labels = overlay
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>();
        assert!(labels.iter().any(|label| label.starts_with("▾ Needs you")));
        assert!(labels.iter().any(|label| label.starts_with("▾ Working")));
        let selected_before = overlay.items[overlay.selected].data["session_id"].clone();
        app.handle(key_event(KeyCode::Down, KeyModifiers::SHIFT));
        let overlay = app.overlay.as_ref().unwrap();
        assert_ne!(
            overlay.items[overlay.selected].data["session_id"],
            selected_before
        );
        assert_eq!(
            overlay.items[overlay.selected].data["session_id"],
            "archived-1"
        );

        app.handle(key_event(KeyCode::Tab, KeyModifiers::NONE));
        let overlay = app.overlay.as_ref().unwrap();
        assert_eq!(
            overlay.picker.as_ref().unwrap().status_filter,
            AgentCenterStatusFilter::NeedsYou
        );
        let sessions = overlay
            .items
            .iter()
            .filter(|item| item.data.get("session_id").is_some())
            .collect::<Vec<_>>();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].data["session_id"], "child-0001");
        assert!(
            overlay.items[overlay.selected]
                .data
                .get("session_id")
                .is_some()
        );
    }

    #[test]
    fn agent_center_lifecycle_actions_use_core_and_refresh() {
        let sessions = || {
            vec![session_json(
                "session-alpha",
                "Alpha task",
                "2026-01-01T00:00:00Z",
            )]
        };

        let mut pin = state();
        loaded_agent_center(&mut pin, sessions());
        let actions = pin.handle(key_event(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::AgentCenterAction { .. },
                method: methods::SESSION_PIN,
                params,
            }] if params["session_id"] == "session-alpha" && params["pinned"] == true
        ));
        let actions = pin.handle(AppEvent::RpcResult {
            tag: RpcTag::AgentCenterAction {
                label: "session pinned".to_owned(),
            },
            result: Ok(json!({"pinned": true})),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::LoadSessionList { append: false, .. }]
        ));
        assert_eq!(pin.overlay.as_ref().unwrap().kind, OverlayKind::AgentCenter);

        let mut stop = state();
        loaded_agent_center(&mut stop, sessions());
        let actions = stop.handle(key_event(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { method: methods::SESSION_STOP, params, .. }]
                if params["session_id"] == "session-alpha"
        ));

        let mut archive = state();
        loaded_agent_center(&mut archive, sessions());
        let actions = archive.handle(key_event(KeyCode::Char('a'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::ArchiveSession { session_id, archived: true }]
                if session_id == "session-alpha"
        ));

        let mut hide = state();
        loaded_agent_center(&mut hide, sessions());
        let actions = hide.handle(key_event(KeyCode::Char('h'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { method: methods::SESSION_HIDE, params, .. }]
                if params["session_id"] == "session-alpha" && params["hidden"] == true
        ));

        let mut delete = state();
        loaded_agent_center(&mut delete, sessions());
        delete.handle(key_event(KeyCode::Char('d'), KeyModifiers::NONE));
        assert_eq!(
            delete
                .overlay
                .as_ref()
                .unwrap()
                .picker
                .as_ref()
                .unwrap()
                .confirm_delete
                .as_deref(),
            Some("session-alpha")
        );
        let actions = delete.handle(key_event(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::DeleteSession { session_id }] if session_id == "session-alpha"
        ));
    }

    #[test]
    fn agent_center_rename_worktree_new_fork_and_hidden_flow() {
        let sessions = || {
            vec![session_json(
                "session-alpha",
                "Alpha task",
                "2026-01-01T00:00:00Z",
            )]
        };

        let mut rename = state();
        loaded_agent_center(&mut rename, sessions());
        rename.handle(key_event(KeyCode::Char('r'), KeyModifiers::NONE));
        let modal = match rename.modals.front() {
            Some(Modal::Prompt(modal)) => modal,
            other => panic!("expected rename prompt, got {other:?}"),
        };
        assert!(matches!(
            &modal.kind,
            PromptKind::AgentRename { session_id, current }
                if session_id == "session-alpha" && current == "Alpha task"
        ));
        assert_eq!(modal.input, "Alpha task");
        let actions = rename.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::AgentCenterAction { .. },
                method: methods::SESSION_RENAME,
                params,
            }] if params["session_id"] == "session-alpha" && params["name"] == "Alpha task"
        ));

        let mut worktree = state();
        loaded_agent_center(&mut worktree, sessions());
        worktree.handle(key_event(KeyCode::Char('w'), KeyModifiers::NONE));
        assert!(matches!(
            worktree.modals.front(),
            Some(Modal::Prompt(modal)) if modal.kind == PromptKind::AgentNewWorktree
        ));
        for ch in "feature".chars() {
            worktree.handle(key_event(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        let actions = worktree.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::CreateWorktreeSession { name }] if name == "feature"
        ));

        let mut new_task = state();
        loaded_agent_center(&mut new_task, sessions());
        let actions = new_task.handle(key_event(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(matches!(actions.as_slice(), [AppAction::CreateSession]));
        assert!(new_task.overlay.is_none());

        let mut fork = state();
        loaded_agent_center(&mut fork, sessions());
        let actions = fork.handle(key_event(KeyCode::Char('f'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::ForkSession(Some(session_id))] if session_id == "session-alpha"
        ));

        let mut resume = state();
        loaded_agent_center(&mut resume, sessions());
        let actions = resume.handle(key_event(KeyCode::Char('o'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SwitchSession(session_id)] if session_id == "session-alpha"
        ));

        let mut hidden = state();
        loaded_agent_center(&mut hidden, sessions());
        let actions = hidden.handle(key_event(KeyCode::Char('v'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::LoadSessionList { params, .. }] if params.include_hidden
        ));
        let request_id = match actions.as_slice() {
            [AppAction::LoadSessionList { request_id, .. }] => *request_id,
            _ => unreachable!(),
        };
        let mut row = session_json("session-hidden", "Hidden task", "2026-01-02T00:00:00Z");
        row["hidden"] = json!(true);
        hidden.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionList {
                request_id,
                append: false,
            },
            result: Ok(json!({"sessions": [row]})),
        });
        let overlay = hidden.overlay.as_ref().unwrap();
        assert!(
            overlay
                .items
                .iter()
                .any(|item| item.label.contains("[hidden]"))
        );
        let actions = hidden.handle(key_event(KeyCode::Char('h'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { method: methods::SESSION_HIDE, params, .. }]
                if params["hidden"] == false
        ));
    }

    #[test]
    fn context_command_loads_budget_sources_and_refreshes() {
        let mut app = state();
        app.composer.set_text("/context");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Context),
                method,
                params,
            }] if *method == methods::SESSION_CONTEXT
                && params["session_id"] == "session-1"
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Context);
        assert!(app.overlay.as_ref().unwrap().loading);

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Context),
            result: Ok(json!({
                "session_id": "session-1",
                "workspace": ".",
                "provider": "scripted",
                "model": "scripted",
                "context_window": 8192,
                "compact_threshold": 0.8,
                "max_output_tokens": 1024,
                "effective_context_budget_tokens": 6553,
                "context_used_tokens": 120,
                "context_remaining_tokens": 6433,
                "window_messages": 2,
                "history_messages": 6,
                "context_start": 4,
                "sources": [{
                    "kind": "memory",
                    "label": "notes.md",
                    "bytes": 42,
                    "truncated": true
                }]
            })),
        });
        let overlay = app.overlay.as_ref().unwrap();
        assert!(!overlay.loading);
        assert_eq!(overlay.items[0].label, "memory · notes.md");
        assert!(overlay.items[0].detail.contains("42 bytes · truncated"));
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap()
                .contains("120 used / 6553 tokens")
        );
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap()
                .contains("active window 2 message(s)")
        );
        assert_eq!(app.context_remaining_tokens, 6433);
        assert_eq!(app.effective_context_budget_tokens, 6553);

        let actions = app.handle(key_event(KeyCode::Char('r'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Context),
                method,
                ..
            }] if *method == methods::SESSION_CONTEXT
        ));
    }

    #[test]
    fn hooks_command_loads_config_and_refreshes() {
        let mut app = state();
        app.composer.set_text("/hooks");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Hooks),
                method,
                ..
            }] if *method == methods::HOOK_LIST
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Hooks);
        assert!(app.overlay.as_ref().unwrap().loading);

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Hooks),
            result: Ok(json!({
                "hooks": [{
                    "event": "pre_tool",
                    "index": 0,
                    "command": "echo check"
                }]
            })),
        });
        let overlay = app.overlay.as_ref().expect("hooks overlay");
        assert_eq!(overlay.kind, OverlayKind::Hooks);
        assert_eq!(overlay.items.len(), 1);
        assert!(overlay.items[0].label.contains("pre_tool"));
        assert_eq!(overlay.items[0].detail, "echo check");
        assert!(!overlay.loading);
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap()
                .contains("1 configured hook")
        );

        let actions = app.handle(key_event(KeyCode::Char('r'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Hooks),
                method,
                ..
            }] if *method == methods::HOOK_LIST
        ));
    }

    #[test]
    fn mcp_command_browses_inspect_sections_and_reloads() {
        let mut app = state();
        app.composer.set_text("/mcp");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Mcp),
                method,
                ..
            }] if *method == methods::MCP_INSPECT
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Mcp);
        assert!(app.overlay.as_ref().unwrap().loading);

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Mcp),
            result: Ok(json!({
                "servers": [{
                    "name": "alpha",
                    "enabled": true,
                    "connected": true,
                    "capabilities": ["prompts", "resources", "tools"],
                    "tool_count": 1,
                    "resource_count": 1,
                    "template_count": 1,
                    "prompt_count": 1
                }],
                "tools": [{
                    "name": "mcp__alpha__echo",
                    "description": "Echo text",
                    "source": "mcp"
                }],
                "resources": [{
                    "server": "alpha",
                    "uri": "kl://notes",
                    "name": "Notes",
                    "description": "Project notes",
                    "mime_type": "text/plain"
                }],
                "templates": [{
                    "server": "alpha",
                    "uri_template": "kl://notes/{id}",
                    "name": "Note",
                    "description": "Open a note",
                    "mime_type": "text/plain"
                }],
                "prompts": [{
                    "server": "alpha",
                    "name": "review",
                    "description": "Review a target",
                    "arguments": [{
                        "name": "target",
                        "description": "File to review",
                        "required": true
                    }]
                }]
            })),
        });
        let overlay = app.overlay.as_ref().expect("mcp overlay");
        assert_eq!(overlay.kind, OverlayKind::Mcp);
        assert!(!overlay.loading);
        assert_eq!(overlay.items.len(), 5);
        assert!(overlay.items[0].label.contains("server alpha · connected"));
        assert_eq!(overlay.items[1].label, "tool mcp__alpha__echo · mcp");
        assert!(
            overlay.items[2]
                .label
                .contains("resource alpha · kl://notes")
        );
        assert!(
            overlay.items[3]
                .label
                .contains("template alpha · kl://notes/{id}")
        );
        assert_eq!(overlay.items[4].label, "prompt alpha · review");
        assert!(overlay.items[4].detail.contains("arguments: target*"));
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap()
                .contains("1 server(s) · 1 tool(s) · 1 resource(s)")
        );

        let actions = app.handle(key_event(KeyCode::Char('r'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Mcp),
                method,
                ..
            }] if *method == methods::MCP_RELOAD
        ));
        assert!(app.overlay.as_ref().unwrap().loading);
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Mcp),
            result: Ok(json!({
                "servers": [],
                "tools": [],
                "resources": [],
                "templates": [],
                "prompts": []
            })),
        });
        let overlay = app.overlay.as_ref().unwrap();
        assert!(overlay.items.is_empty());
        assert!(overlay.detail.as_deref().unwrap().contains("0 server(s)"));
    }

    #[test]
    fn mcp_overlay_toggles_resource_subscription_and_handles_events() {
        let mut app = state();
        app.composer.set_text("/mcp");
        app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Mcp),
            result: Ok(json!({
                "servers": [],
                "tools": [],
                "resources": [{
                    "server": "alpha",
                    "uri": "kl://notes",
                    "name": "Notes",
                    "description": "Project notes"
                }],
                "templates": [],
                "prompts": []
            })),
        });
        app.overlay.as_mut().unwrap().selected = 0;
        let actions = app.handle(key_event(KeyCode::Char('s'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::McpSubscription {
                    server,
                    uri,
                    subscribe: true,
                },
                method,
                params,
            }] if server == "alpha"
                && uri == "kl://notes"
                && *method == methods::MCP_RESOURCE_SUBSCRIBE
                && params["uri"] == "kl://notes"
        ));
        let actions = app.handle(AppEvent::RpcResult {
            tag: RpcTag::McpSubscription {
                server: "alpha".to_owned(),
                uri: "kl://notes".to_owned(),
                subscribe: true,
            },
            result: Ok(json!({
                "server": "alpha",
                "uri": "kl://notes",
                "subscribed": true
            })),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Mcp),
                method,
                ..
            }] if *method == methods::MCP_INSPECT
        ));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Mcp),
            result: Ok(json!({
                "servers": [],
                "tools": [],
                "resources": [{
                    "server": "alpha",
                    "uri": "kl://notes",
                    "name": "Notes",
                    "description": "Project notes"
                }],
                "templates": [],
                "prompts": [],
                "subscriptions": [{"server": "alpha", "uri": "kl://notes"}]
            })),
        });
        let overlay = app.overlay.as_ref().unwrap();
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap()
                .contains("1 subscription(s)")
        );
        assert_eq!(overlay.items[0].data["subscribed"], true);
        assert_eq!(overlay.items[1].label, "subscription alpha · kl://notes");

        let actions = app.handle(AppEvent::Core(json!({
            "jsonrpc": "2.0",
            "kl_protocol": 1,
            "method": MCP_EVENT_METHOD,
            "params": {
                "server": "alpha",
                "kind": "resource_updated",
                "uri": "kl://notes"
            }
        })));
        assert!(actions.is_empty());
        assert!(
            app.overlay
                .as_ref()
                .unwrap()
                .detail
                .as_deref()
                .unwrap()
                .contains("MCP resource updated: alpha · kl://notes")
        );

        app.overlay.as_mut().unwrap().selected = 1;
        let actions = app.handle(key_event(KeyCode::Char('s'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::McpSubscription {
                    subscribe: false,
                    ..
                },
                method,
                ..
            }] if *method == methods::MCP_RESOURCE_UNSUBSCRIBE
        ));
    }

    #[test]
    fn new_context_confirms_and_preserves_history_without_clearing_transcript() {
        let mut app = state();
        app.items.push(ChatItem {
            kind: ChatItemKind::Assistant("old response".to_owned()),
        });
        app.effective_context_budget_tokens = 6553;
        app.composer.set_text("/new-context");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(matches!(
            app.modals.front(),
            Some(Modal::Confirm(confirm)) if confirm.action == ConfirmAction::NewContext
        ));
        assert!(app.items.iter().any(|item| matches!(
            &item.kind,
            ChatItemKind::Assistant(text) if text == "old response"
        )));

        app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.modals.is_empty());
        app.composer.set_text("/new-context");
        app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        let actions = app.handle(key_event(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::NewContext,
                method,
                params,
            }] if *method == methods::SESSION_NEW_CONTEXT
                && params["session_id"] == "session-1"
        ));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::NewContext,
            result: Ok(json!({
                "session_id": "session-1",
                "window_messages_before": 4,
                "window_messages_after": 0,
                "preserved_messages": 4,
                "context_start": 4
            })),
        });
        assert_eq!(app.context_used_tokens, 0);
        assert_eq!(app.context_remaining_tokens, 6553);
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::System(text))
                if text.contains("4 active message(s) cleared; 4 history message(s) preserved")
        ));
        assert!(app.items.iter().any(|item| matches!(
            &item.kind,
            ChatItemKind::Assistant(text) if text == "old response"
        )));
    }

    #[test]
    fn new_context_is_blocked_while_a_turn_is_active() {
        let mut app = state();
        app.active_turn = Some("turn-1".to_owned());
        app.composer.set_text("/new-context");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(app.modals.is_empty());
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text.contains("active turn")
        ));
    }

    #[test]
    fn session_search_command_queries_pages_and_switches_sessions() {
        let mut state = state();
        state.composer.set_text("/search Needle");
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        let request_id = match actions.as_slice() {
            [
                AppAction::Rpc {
                    tag:
                        RpcTag::SessionSearch {
                            request_id,
                            append: false,
                        },
                    method,
                    params,
                },
            ] => {
                assert_eq!(*method, methods::SESSION_SEARCH);
                assert_eq!(params["query"], "Needle");
                assert_eq!(params["archived"], false);
                assert_eq!(params["limit"], 20);
                assert!(params.get("session_id").is_none());
                assert!(params.get("workspace").is_none());
                assert!(params.get("cursor").is_none());
                *request_id
            }
            other => panic!("expected session search request, got {other:?}"),
        };
        let overlay = state.overlay.as_ref().expect("search overlay");
        assert_eq!(overlay.kind, OverlayKind::SessionSearch);
        assert_eq!(overlay.filter, "Needle");
        assert!(!overlay.search.as_ref().unwrap().editing);
        assert!(overlay.loading);

        state.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionSearch {
                request_id,
                append: false,
            },
            result: Ok(json!({
                "matches": [
                    {
                        "session_id": "session-2",
                        "title": "Fix parser",
                        "workspace": "D:\\project",
                        "role": "assistant",
                        "message_index": 3,
                        "snippet": "... fix needle ...",
                        "match_start": 8,
                        "match_end": 14
                    },
                    {
                        "session_id": "session-3",
                        "workspace": "D:\\other",
                        "role": "user",
                        "message_index": 1,
                        "snippet": "NEEDLE in request",
                        "match_start": 0,
                        "match_end": 6
                    }
                ],
                "next_cursor": 2
            })),
        });
        let overlay = state.overlay.as_ref().unwrap();
        assert_eq!(overlay.items.len(), 2);
        assert_eq!(overlay.next_cursor, Some(2));
        assert!(overlay.items[0].label.contains("[needle]"));
        assert!(overlay.items[0].detail.contains("Fix parser"));
        assert_eq!(overlay.items[0].data["session_id"], "session-2");
        assert!(!overlay.loading);

        state.overlay.as_mut().unwrap().selected = 1;
        let actions = state.handle(key_event(KeyCode::Down, KeyModifiers::NONE));
        let next_request_id = match actions.as_slice() {
            [
                AppAction::Rpc {
                    tag:
                        RpcTag::SessionSearch {
                            request_id,
                            append: true,
                        },
                    method,
                    params,
                },
            ] => {
                assert_eq!(*method, methods::SESSION_SEARCH);
                assert_eq!(params["cursor"], 2);
                assert_eq!(params["query"], "Needle");
                *request_id
            }
            other => panic!("expected append search request, got {other:?}"),
        };
        state.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionSearch {
                request_id: next_request_id,
                append: true,
            },
            result: Ok(json!({
                "matches": [{
                    "session_id": "session-4",
                    "workspace": "D:\\third",
                    "role": "user",
                    "message_index": 0,
                    "snippet": "needle third",
                    "match_start": 0,
                    "match_end": 6
                }]
            })),
        });
        assert_eq!(state.overlay.as_ref().unwrap().items.len(), 3);
        assert_eq!(state.overlay.as_ref().unwrap().next_cursor, None);
        assert!(!state.overlay.as_ref().unwrap().loading_more);

        state.overlay.as_mut().unwrap().selected = 0;
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SwitchSession(session_id)] if session_id == "session-2"
        ));
        assert!(state.overlay.is_none());
    }

    #[test]
    fn session_search_overlay_edits_query_and_toggles_scope() {
        let mut state = state();
        state.composer.set_text("/search");
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert_eq!(
            state.overlay.as_ref().unwrap().kind,
            OverlayKind::SessionSearch
        );
        assert!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .search
                .as_ref()
                .unwrap()
                .editing
        );

        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert_eq!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .search
                .as_ref()
                .unwrap()
                .status
                .as_deref(),
            Some("query must not be empty")
        );

        for character in "needle".chars() {
            state.handle(key_event(KeyCode::Char(character), KeyModifiers::NONE));
        }
        assert_eq!(state.overlay.as_ref().unwrap().filter, "needle");
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        let request_id = match actions.as_slice() {
            [
                AppAction::Rpc {
                    tag:
                        RpcTag::SessionSearch {
                            request_id,
                            append: false,
                        },
                    params,
                    ..
                },
            ] => {
                assert_eq!(params["query"], "needle");
                assert_eq!(params["archived"], false);
                *request_id
            }
            other => panic!("expected search request, got {other:?}"),
        };
        state.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionSearch {
                request_id,
                append: false,
            },
            result: Ok(json!({"matches": []})),
        });

        let actions = state.handle(key_event(KeyCode::Char('w'), KeyModifiers::NONE));
        let request_id = match actions.as_slice() {
            [
                AppAction::Rpc {
                    tag: RpcTag::SessionSearch { request_id, .. },
                    params,
                    ..
                },
            ] => {
                assert_eq!(params["workspace"], ".");
                *request_id
            }
            other => panic!("expected workspace-filtered search, got {other:?}"),
        };
        state.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionSearch {
                request_id,
                append: false,
            },
            result: Ok(json!({"matches": []})),
        });
        let actions = state.handle(key_event(KeyCode::Char('a'), KeyModifiers::NONE));
        match actions.as_slice() {
            [AppAction::Rpc { params, .. }] => assert_eq!(params["archived"], true),
            other => panic!("expected archived search, got {other:?}"),
        }

        state.handle(key_event(KeyCode::Char('/'), KeyModifiers::NONE));
        assert!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .search
                .as_ref()
                .unwrap()
                .editing
        );
        let actions = state.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(state.overlay.is_none());
    }

    #[test]
    fn plan_command_switches_preset_and_starts_or_queues_the_task() {
        let mut plan = state();
        plan.composer.set_text("/plan");
        let actions = plan.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SetAgent(Some(agent))] if agent == "plan"
        ));
        assert_eq!(plan.agent.as_deref(), Some("plan"));
        assert!(matches!(
            plan.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text.contains("plan mode")
        ));

        let mut task = state();
        task.composer.set_text("/plan fix the parser");
        let actions = task.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [
                AppAction::SetAgent(Some(agent)),
                AppAction::PersistHistory,
                AppAction::SendTurn { prompt, attachment_ids }
            ] if agent == "plan" && prompt == "fix the parser" && attachment_ids.is_empty()
        ));
        assert!(task.turn_starting);

        let mut active = state();
        active.active_turn = Some("turn-1".to_owned());
        active.composer.set_text("/plan next step");
        let actions = active.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [
                AppAction::SetAgent(Some(agent)),
                AppAction::PersistHistory,
                AppAction::Rpc { tag: RpcTag::QueueEnqueue { .. }, method, .. }
            ] if agent == "plan" && *method == methods::QUEUE_ENQUEUE
        ));
        assert_eq!(active.queue.len(), 1);
        assert_eq!(active.queue[0].text, "next step");
    }

    #[test]
    fn recap_command_requests_and_opens_a_scrollable_summary() {
        let mut recap = state();
        recap.composer.set_text("/recap");
        let actions = recap.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Recap),
                method,
                ..
            }] if *method == methods::SESSION_RECAP
        ));
        let overlay = recap.overlay.as_ref().expect("recap overlay");
        assert_eq!(overlay.kind, OverlayKind::Recap);
        assert!(overlay.loading);

        recap.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Recap),
            result: Ok(json!({
                "summary": "## Goal\nShip it\n\n## Next\nRun tests.",
                "messages": 6,
                "provider": "scripted",
                "model": "scripted"
            })),
        });
        let overlay = recap.overlay.as_ref().expect("recap overlay");
        assert!(!overlay.loading);
        assert!(overlay.title.contains("6 messages"));
        let transcript = overlay.transcript.as_ref().expect("recap pager");
        assert_eq!(transcript.lines[0], "## Goal");
        assert_eq!(transcript.lines[4], "Run tests.");
        assert!(overlay.footer.contains("scroll"));
    }

    #[test]
    fn skills_overlay_toggles_enabled_state_and_still_inspects_disabled_skills() {
        let mut skills = state();
        skills.composer.set_text("/skills");
        let actions = skills.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Skills),
                method,
                ..
            }] if *method == methods::SKILL_LIST
        ));
        skills.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Skills),
            result: Ok(json!({
                "skills": [
                    {"name": "alpha", "description": "Alpha", "enabled": true},
                    {"name": "beta", "description": "Beta", "enabled": false}
                ]
            })),
        });
        let overlay = skills.overlay.as_ref().expect("skills overlay");
        assert_eq!(overlay.items[0].data["enabled"], true);
        assert_eq!(overlay.items[1].data["enabled"], false);

        let actions = skills.handle(key_event(KeyCode::Char('t'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SkillToggle { name, enabled },
                method,
                params
            }] if name == "alpha"
                && !enabled
                && *method == methods::SKILL_SET_ENABLED
                && params["session_id"] == "session-1"
                && params["enabled"] == false
        ));
        skills.handle(AppEvent::RpcResult {
            tag: RpcTag::SkillToggle {
                name: "alpha".to_owned(),
                enabled: false,
            },
            result: Ok(json!({"name": "alpha", "enabled": false})),
        });
        assert_eq!(
            skills.overlay.as_ref().unwrap().items[0].data["enabled"],
            false
        );

        let actions = skills.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Detail(OverlayKind::Skills),
                method,
                ..
            }] if *method == methods::SKILL_GET
        ));
    }

    #[test]
    fn keymap_init_and_debug_config_commands() {
        let mut keymap = state();
        keymap.composer.set_text("/keymap");
        let actions = keymap.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        let overlay = keymap.overlay.as_ref().expect("keymap overlay");
        assert_eq!(overlay.kind, OverlayKind::Keymap);
        assert!(!overlay.loading);
        assert!(
            overlay
                .items
                .iter()
                .any(|item| item.label.contains("find_transcript") && item.detail == "f3")
        );
        assert!(
            overlay
                .items
                .iter()
                .any(|item| { item.label.contains("page_up") && item.detail.contains("ctrl+u") })
        );

        let mut init = state();
        init.composer.set_text("/init");
        let actions = init.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        let [
            AppAction::Rpc {
                tag: RpcTag::WorkspaceInit,
                method,
                params,
            },
        ] = actions.as_slice()
        else {
            panic!("expected workspace.init request, got {actions:?}");
        };
        assert_eq!(*method, methods::WORKSPACE_INIT);
        assert_eq!(params["force"], false);
        init.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceInit,
            result: Ok(json!({"path": "D:\\project\\AGENTS.md", "created": true})),
        });
        assert!(matches!(
            init.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text.contains("created AGENTS.md")
        ));

        let mut config = state();
        config.composer.set_text("/config");
        let actions = config.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Config),
                method: methods::AGENT_CONFIG_GET,
                ..
            }]
        ));
        config.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Config),
            result: Ok(json!({
                "output_verbosity": "default",
                "reasoning_summary": "auto"
            })),
        });
        let overlay = config.overlay.as_ref().unwrap();
        assert_eq!(overlay.items.len(), 2);
        assert!(overlay.items[0].label.contains("default"));
        let actions = config.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Config),
                method: methods::AGENT_CONFIG_SET,
                params,
            }] if params["output_verbosity"] == "concise"
        ));
        config.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Config),
            result: Ok(json!({
                "output_verbosity": "concise",
                "reasoning_summary": "auto"
            })),
        });
        let actions = config.handle(key_event(KeyCode::Down, KeyModifiers::NONE));
        assert!(actions.is_empty());
        let actions = config.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Config),
                method: methods::AGENT_CONFIG_SET,
                params,
            }] if params["reasoning_summary"] == "off"
        ));

        let mut debug = state();
        debug.composer.set_text("/debug-config");
        let actions = debug.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Config),
                ..
            }]
        ));
        assert_eq!(debug.overlay.as_ref().unwrap().kind, OverlayKind::Config);
    }

    #[test]
    fn raw_mention_features_daemon_warnings_and_rollout_commands() {
        let mut raw = state();
        raw.composer.set_text("/raw");
        raw.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(raw.raw_output);
        raw.composer.set_text("/raw off");
        raw.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(!raw.raw_output);

        let mut mention = state();
        mention.workspace_files = vec!["src/main.rs".to_owned()];
        mention.composer.set_text("/mention");
        mention.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(mention.composer.text, "@");
        assert_eq!(
            mention.popup.as_ref().map(|popup| popup.kind.clone()),
            Some(PopupKind::File)
        );
        mention.popup = None;
        mention.composer.set_text("/mention src/main.rs");
        mention.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(mention.composer.text, "@src/main.rs");

        let mut features = state();
        features.server_version = "0.1.0".to_owned();
        features.server_features = vec!["events".to_owned(), "attachments".to_owned()];
        features.composer.set_text("/features");
        let actions = features.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        let overlay = features.overlay.as_ref().expect("features overlay");
        assert_eq!(overlay.kind, OverlayKind::Features);
        assert_eq!(overlay.items.len(), 2);
        assert!(overlay.items.iter().any(|item| item.label == "events"));

        let mut daemon = state();
        daemon.composer.set_text("/daemon");
        let actions = daemon.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Daemon),
                method,
                ..
            }] if *method == methods::SERVER_INFO
        ));
        daemon.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Daemon),
            result: Ok(json!({
                "server_name": "kl-core",
                "server_version": "0.1.0",
                "protocol_version": 1,
                "transport": "stdio",
                "endpoint": "stdio://embedded",
                "pid": 42,
                "started_at_unix_ms": 1
            })),
        });
        let overlay = daemon.overlay.as_ref().expect("daemon overlay");
        assert_eq!(overlay.kind, OverlayKind::Daemon);
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap_or_default()
                .contains("stdio")
        );
        assert!(overlay.items.iter().any(|item| item.label == "endpoint"));

        let mut warnings = state();
        warnings.composer.set_text("/warnings");
        let actions = warnings.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Warnings),
                method,
                ..
            }] if *method == methods::DOCTOR
        ));
        warnings.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Warnings),
            result: Ok(json!({
                "ok": false,
                "core_version": "0.1.0",
                "protocol_version": 1,
                "checks": [
                    {"name": "sandbox", "ok": false, "detail": "backend unavailable"},
                    {"name": "home_writable", "ok": true, "detail": "ok"}
                ]
            })),
        });
        let overlay = warnings.overlay.as_ref().expect("warnings overlay");
        assert_eq!(overlay.kind, OverlayKind::Warnings);
        assert!(overlay.title.contains("(1)"));
        assert!(overlay.items[0].label.starts_with("warn"));
        assert_eq!(overlay.items[0].detail, "backend unavailable");

        let mut rollout = state();
        rollout.handle(AppEvent::RpcResult {
            tag: RpcTag::Status,
            result: Ok(json!({
                "workspace": ".",
                "provider": "scripted",
                "model": "scripted",
                "turn_state": "idle",
                "context_used_tokens": 0,
                "context_window": 8192,
                "compact_threshold": 0.8,
                "reasoning_effort": "medium",
                "approval_mode": "ask",
                "turn_active": false,
                "rollout_path": "D:\\kl\\home\\sessions\\rollout.jsonl"
            })),
        });
        rollout.composer.set_text("/rollout");
        rollout.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            rollout.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text.contains("rollout.jsonl")
        ));
    }

    #[test]
    fn daemon_overlay_controls_local_lifecycle_with_confirmation() {
        let mut daemon = state();
        daemon.server_mode = true;
        daemon.composer.set_text("/daemon");
        let actions = daemon.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Daemon),
                method,
                ..
            }] if *method == methods::SERVER_INFO
        ));
        daemon.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Daemon),
            result: Ok(json!({
                "server_name": "kl-core",
                "server_version": "0.1.0",
                "protocol_version": 1,
                "transport": "named-pipe",
                "endpoint": "kl-core-test",
                "pid": 42,
                "started_at_unix_ms": 1
            })),
        });
        let overlay = daemon.overlay.as_ref().expect("daemon overlay");
        assert!(
            overlay
                .items
                .iter()
                .any(|item| item.label == "restart daemon")
        );
        assert!(overlay.items.iter().any(|item| item.label == "stop daemon"));

        let restart = overlay
            .items
            .iter()
            .position(|item| item.data["daemon_action"] == "restart")
            .unwrap();
        daemon.overlay.as_mut().unwrap().selected = restart;
        let actions = daemon.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(matches!(
            daemon.modals.front(),
            Some(Modal::Confirm(confirm))
                if confirm.action == ConfirmAction::DaemonRestart && confirm.selected == 0
        ));
        let actions = daemon.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty(), "default confirm choice is cancel");
        assert!(daemon.modals.front().is_some());
        daemon.handle(key_event(KeyCode::Right, KeyModifiers::NONE));
        let actions = daemon.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::DaemonRestart { socket: Some(socket) }] if socket == "kl-core-test"
        ));
        assert!(daemon.daemon_lifecycle);

        let stop = daemon
            .overlay
            .as_ref()
            .unwrap()
            .items
            .iter()
            .position(|item| item.data["daemon_action"] == "stop")
            .unwrap();
        daemon.overlay.as_mut().unwrap().selected = stop;
        daemon.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        let actions = daemon.handle(key_event(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::DaemonStop { socket: Some(socket) }] if socket == "kl-core-test"
        ));
    }

    #[test]
    fn retained_warnings_deduplicate_cap_and_collect_core_failures() {
        let mut dedupe = state();
        dedupe.record_warning("turn", "provider down");
        dedupe.record_warning("turn", "provider down");
        assert_eq!(dedupe.retained_warnings.len(), 1);
        assert_eq!(dedupe.retained_warnings[0].count, 2);

        let mut capped = state();
        for index in 0..105 {
            capped.record_warning("cap", format!("warning-{index}"));
        }
        assert_eq!(capped.retained_warnings.len(), 100);
        assert!(
            !capped
                .retained_warnings
                .iter()
                .any(|warning| warning.message == "warning-0")
        );
        assert!(
            capped
                .retained_warnings
                .iter()
                .any(|warning| warning.message == "warning-104")
        );

        let mut core = state();
        core.handle(event_notification(
            "turn.failed",
            json!({"message": "provider down"}),
        ));
        core.handle(event_notification(
            "sandbox.violation",
            json!({"kind": "write", "message": "denied"}),
        ));
        assert!(
            core.retained_warnings
                .iter()
                .any(|warning| warning.source == "turn" && warning.message == "provider down")
        );
        assert!(
            core.retained_warnings
                .iter()
                .any(|warning| warning.source == "sandbox" && warning.message == "write: denied")
        );
    }

    #[test]
    fn warnings_overlay_merges_doctor_and_dismisses_retained_warnings() {
        let mut merged = state();
        merged.record_warning("doctor/sandbox", "backend unavailable");
        merged.record_warning("turn", "provider down");
        merged.composer.set_text("/warnings");
        merged.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        merged.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Warnings),
            result: Ok(json!({
                "ok": false,
                "core_version": "0.1.0",
                "protocol_version": 1,
                "checks": [
                    {"name": "sandbox", "ok": false, "detail": "backend unavailable"},
                    {"name": "home_writable", "ok": true, "detail": "ok"}
                ]
            })),
        });
        let overlay = merged.overlay.as_ref().expect("warnings overlay");
        assert_eq!(
            overlay
                .items
                .iter()
                .filter(|item| item.detail == "backend unavailable")
                .count(),
            1
        );
        assert!(overlay.title.contains("2 retained"));
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap()
                .contains("2 retained issue(s)")
        );
        assert!(overlay.footer.contains("d dismiss retained"));
        let retained = overlay
            .items
            .iter()
            .position(|item| item.data["source"] == "turn")
            .unwrap();
        merged.overlay.as_mut().unwrap().selected = retained;
        let actions = merged.handle(key_event(KeyCode::Char('d'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Warnings),
                method,
                ..
            }] if *method == methods::DOCTOR
        ));
        assert_eq!(merged.retained_warnings.len(), 1);
        assert!(
            merged
                .retained_warnings
                .iter()
                .all(|warning| warning.source != "turn")
        );

        let mut retained_only = state();
        retained_only.record_warning("turn", "provider down");
        retained_only.composer.set_text("/warnings");
        retained_only.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        retained_only.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Warnings),
            result: Ok(json!({
                "ok": true,
                "core_version": "0.1.0",
                "protocol_version": 1,
                "checks": [{"name": "home_writable", "ok": true, "detail": "ok"}]
            })),
        });
        let overlay = retained_only.overlay.as_ref().expect("warnings overlay");
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap()
                .contains("1 retained issue(s)")
        );
        assert!(!overlay.detail.as_deref().unwrap().contains("No active"));
        assert_eq!(overlay.items[0].data["retained"], true);
    }

    #[test]
    fn daemon_lifecycle_suppresses_reconnect_and_connection_noise() {
        let mut restarting = state();
        restarting.server_mode = true;
        restarting.daemon_lifecycle = true;
        let items_before = restarting.items.len();
        let actions = restarting.handle(AppEvent::Core(json!({
            "method": "connection.closed",
            "params": {"reason": "daemon restarting"}
        })));
        assert!(actions.is_empty());
        assert_eq!(restarting.items.len(), items_before);
        assert!(restarting.retained_warnings.is_empty());
        assert_eq!(restarting.connection, ConnectionState::Reconnecting);

        let mut normal = state();
        normal.server_mode = true;
        let actions = normal.handle(AppEvent::Core(json!({
            "method": "connection.closed",
            "params": {"reason": "core stopped"}
        })));
        assert!(matches!(actions.as_slice(), [AppAction::Reconnect]));
        assert_eq!(normal.retained_warnings.len(), 1);
        assert_eq!(normal.retained_warnings[0].source, "connection");
    }

    #[test]
    fn cd_and_diff_commands_use_core_and_update_workspace() {
        let mut cd = state();
        cd.composer.set_text("/cd");
        let actions = cd.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SessionCd { session_id },
                method,
                params,
            }] if *method == methods::SESSION_CD
                && session_id == "session-1"
                && params["path"] == "~"
        ));
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join("note.txt"), "hello").unwrap();
        let workspace_text = workspace.path().to_string_lossy().into_owned();
        cd.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionCd {
                session_id: "session-1".to_owned(),
            },
            result: Ok(json!({
                "session_id": "session-1",
                "workspace": workspace_text.clone()
            })),
        });
        assert_eq!(cd.snapshot.workspace, workspace_text);
        assert_eq!(cd.workspace_files, vec!["note.txt".to_owned()]);

        let mut diff = state();
        diff.composer.set_text("/diff");
        let actions = diff.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Diff),
                method,
                params,
            }] if *method == methods::WORKSPACE_DIFF
                && params["session_id"] == "session-1"
                && params.get("base").is_none()
        ));
        assert_eq!(diff.overlay.as_ref().unwrap().kind, OverlayKind::Diff);
        assert!(diff.overlay.as_ref().unwrap().loading);
        diff.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Diff),
            result: Ok(json!({
                "workspace": ".",
                "diff": "diff --git a/a.txt b/a.txt\n+new line"
            })),
        });
        let overlay = diff.overlay.as_ref().expect("diff pager");
        assert_eq!(overlay.kind, OverlayKind::Diff);
        assert!(overlay.transcript.is_some());
        assert!(
            overlay
                .transcript
                .as_ref()
                .unwrap()
                .lines
                .iter()
                .any(|line| line.contains("+new line"))
        );
    }

    #[test]
    fn archive_and_delete_require_confirmation_and_delete_switches_first() {
        let mut archive = state();
        archive.composer.set_text("/archive");
        archive.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(archive.modals.front(), Some(Modal::Confirm(_))));
        archive.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(archive.modals.front().is_some(), "default choice is cancel");
        archive.handle(key_event(KeyCode::Right, KeyModifiers::NONE));
        let actions = archive.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SessionArchive { archived: true, session_id },
                method,
                params,
            }] if *method == methods::SESSION_ARCHIVE
                && session_id == "session-1"
                && params["archived"] == true
        ));
        assert!(archive.modals.is_empty());
        archive.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionArchive {
                session_id: "session-1".to_owned(),
                archived: true,
            },
            result: Ok(json!({"archived": true})),
        });
        assert!(matches!(
            archive.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text.contains("archived")
        ));

        let mut delete = state();
        delete.composer.set_text("/delete");
        delete.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        let actions = delete.handle(key_event(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(actions.as_slice(), [AppAction::CreateSession]));
        assert_eq!(delete.pending_delete_session.as_deref(), Some("session-1"));
        let mut next = delete.snapshot.clone();
        next.session_id = "session-2".to_owned();
        let actions = delete.handle(AppEvent::SessionSwitched {
            result: Ok(next),
            writer: true,
        });
        assert!(actions.iter().any(|action| matches!(
            action,
            AppAction::DeleteSession { session_id } if session_id == "session-1"
        )));
        assert!(delete.pending_delete_session.is_none());
        delete.handle(AppEvent::RpcResult {
            tag: RpcTag::SessionDelete {
                session_id: "session-1".to_owned(),
            },
            result: Ok(json!({"deleted": true})),
        });
        assert!(matches!(
            delete.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text.contains("deleted session session-1")
        ));
    }

    #[test]
    fn prompt_history_searches_all_sessions_and_paginates() {
        let mut state = state();
        state.composer.set_text("/history");
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SearchPromptHistory { query, cursor: None, append: false, .. }]
                if query.is_empty()
        ));

        let actions = state.handle(key_event(KeyCode::Char('b'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SearchPromptHistory { query, append: false, .. }] if query == "b"
        ));

        state.handle(AppEvent::RpcResult {
            tag: RpcTag::PromptHistory {
                query: "b".to_owned(),
                append: false,
            },
            result: Ok(json!({
                "entries": [
                    {"session_id": "s1", "text": "build one"},
                    {"session_id": "s2", "text": "build two"}
                ],
                "next_cursor": 2
            })),
        });
        let overlay = state.overlay.as_ref().unwrap();
        assert_eq!(overlay.items.len(), 2);
        assert_eq!(overlay.next_cursor, Some(2));

        let actions = state.handle(key_event(KeyCode::Down, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SearchPromptHistory {
                query,
                cursor: Some(2),
                append: true,
                ..
            }] if query == "b"
        ));

        state.handle(AppEvent::RpcResult {
            tag: RpcTag::PromptHistory {
                query: "b".to_owned(),
                append: true,
            },
            result: Ok(json!({
                "entries": [{"session_id": "s3", "text": "build three"}],
                "next_cursor": null
            })),
        });
        assert_eq!(state.overlay.as_ref().unwrap().items.len(), 3);
        let selected = state.overlay.as_ref().unwrap().selected;
        let prompt = state.overlay.as_ref().unwrap().items[selected]
            .label
            .clone();
        state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(state.composer.text, prompt);
        assert!(state.overlay.is_none());
    }

    #[test]
    fn transcript_top_requests_older_history_and_preserves_view() {
        let mut state = state();
        state.items = vec![
            ChatItem {
                kind: ChatItemKind::User {
                    seq: Some(3),
                    text: "recent prompt".to_owned(),
                    attachments: Vec::new(),
                },
            },
            ChatItem {
                kind: ChatItemKind::Assistant("recent reply".to_owned()),
            },
        ];
        state.open_transcript();
        state.history_next_cursor = Some("item_recent".to_owned());
        {
            let transcript = state
                .overlay
                .as_mut()
                .and_then(|overlay| overlay.transcript.as_mut())
                .unwrap();
            transcript.cursor = transcript.lines.len().saturating_sub(1);
            transcript.scroll = transcript.cursor;
            transcript.anchor = Some(TranscriptPoint { line: 0, column: 2 });
        }
        let old_lines = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .map_or(0, |transcript| transcript.lines.len());

        assert!(
            state
                .handle(key_event(KeyCode::Char('g'), KeyModifiers::NONE))
                .is_empty()
        );
        let actions = state.handle(key_event(KeyCode::Char('g'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { tag: RpcTag::HistoryOlder, method, params }]
                if *method == methods::SESSION_ITEM_LIST
                    && params["session_id"] == "session-1"
                    && params["cursor"] == "item_recent"
        ));
        assert!(state.backtrack.loading_older);

        let duplicate = state.handle(key_event(KeyCode::PageUp, KeyModifiers::NONE));
        assert!(duplicate.is_empty());

        state.handle(AppEvent::RpcResult {
            tag: RpcTag::HistoryOlder,
            result: Ok(json!({
                "session_id": "session-1",
                "items": [
                    {
                        "item_id": "item_1_user_message",
                        "session_id": "session-1",
                        "seq": 1,
                        "status": "completed",
                        "revision": 1,
                        "payload": {"type": "user_message", "text": "older prompt"}
                    },
                    {
                        "item_id": "item_older_agent_message",
                        "session_id": "session-1",
                        "status": "completed",
                        "revision": 1,
                        "payload": {"type": "agent_message", "text": "older reply"}
                    }
                ],
                "next_cursor": null
            })),
        });
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.lines[transcript.cursor], "You: recent prompt");
        assert_eq!(transcript.scroll, 4);
        let delta = transcript.lines.len().saturating_sub(old_lines);
        assert_eq!(
            transcript.anchor,
            Some(TranscriptPoint {
                line: delta,
                column: 2
            })
        );
        assert!(state.history_next_cursor.is_none());
        assert!(!state.backtrack.loading_older);
        assert!(matches!(
            state.items.first().map(|item| &item.kind),
            Some(ChatItemKind::User { seq: Some(1), .. })
        ));
    }

    #[test]
    fn copy_command_opens_picker_for_whole_response_code_and_quotes() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("Summary\n\n```sh\necho hi\n```\n\n> quoted".to_owned()),
        });
        state.composer.set_text("/copy");
        assert!(
            state
                .handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );
        let overlay = state.overlay.as_ref().expect("copy picker");
        assert_eq!(overlay.kind, OverlayKind::Copy);
        assert_eq!(
            overlay
                .items
                .iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            vec!["Whole response", "sh code", "Blockquote"]
        );

        state.handle(key_event(KeyCode::Down, KeyModifiers::NONE));
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::CopyText(text)] if text == "echo hi"
        ));
        assert!(state.overlay.is_none());
    }

    #[test]
    fn transcript_markdown_mark_selects_exact_source_block() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "Intro\n\n```rust\nfn main() {}\n```\n\n> quoted".to_owned(),
            ),
        });
        state.open_transcript();
        let line = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap()
            .lines
            .iter()
            .position(|line| line.contains("fn main"))
            .unwrap();
        state
            .overlay
            .as_mut()
            .and_then(|overlay| overlay.transcript.as_mut())
            .unwrap()
            .cursor = line;

        state.handle(key_event(KeyCode::Char('m'), KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert!(transcript.marked_block.is_some());
        let (text, message) = transcript_copy_payload(transcript).expect("copy payload");
        assert_eq!(text, "fn main() {}");
        assert!(message.contains("rust code"), "{message}");
    }

    #[test]
    fn worktree_command_lists_creates_and_confirms_removal() {
        let mut state = state();
        state.composer.set_text("/worktree");
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Worktree),
                method,
                params,
            }] if *method == methods::WORKSPACE_WORKTREE
                && params["session_id"] == "session-1"
                && params["action"] == "list"
        ));
        assert_eq!(state.overlay.as_ref().unwrap().kind, OverlayKind::Worktree);

        state.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Worktree),
            result: Ok(json!({
                "workspace": r"D:\project",
                "action": "list",
                "summary": "1 worktree",
                "output": "worktree D:\\project\\.kl\\worktrees\\feature\nHEAD abc123\ndetached",
                "worktrees": [{
                    "name": "feature",
                    "path": r"D:\project\.kl\worktrees\feature",
                    "head": "abc123"
                }]
            })),
        });
        let overlay = state.overlay.as_ref().unwrap();
        assert_eq!(overlay.items.len(), 2);
        assert_eq!(overlay.items[0].data["worktree_action"], "create");
        assert_eq!(overlay.items[1].label, "feature");
        assert_eq!(overlay.items[1].data["name"], "feature");
        assert!(overlay.footer.contains("d remove"));

        state.overlay.as_mut().unwrap().selected = 1;
        assert!(
            state
                .handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );
        assert!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .detail
                .as_deref()
                .unwrap()
                .contains(r"D:\project\.kl\worktrees\feature")
        );

        assert!(
            state
                .handle(key_event(KeyCode::Char('d'), KeyModifiers::NONE))
                .is_empty()
        );
        assert!(matches!(
            state.modals.front(),
            Some(Modal::Confirm(confirm))
                if confirm.action == ConfirmAction::WorktreeRemove { name: "feature".to_owned() }
                    && confirm.selected == 0
        ));
        assert!(
            state
                .handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );
        assert!(state.modals.front().is_some(), "default choice is cancel");
        state.handle(key_event(KeyCode::Right, KeyModifiers::NONE));
        let actions = state.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Worktree {
                    action: WorkspaceWorktreeAction::Remove,
                    refresh_overlay: true,
                },
                method,
                params,
            }] if *method == methods::WORKSPACE_WORKTREE
                && params["session_id"] == "session-1"
                && params["name"] == "feature"
        ));
        let actions = state.handle(AppEvent::RpcResult {
            tag: RpcTag::Worktree {
                action: WorkspaceWorktreeAction::Remove,
                refresh_overlay: true,
            },
            result: Ok(json!({
                "workspace": r"D:\project",
                "action": "remove",
                "summary": "removed worktree feature",
                "output": ""
            })),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Worktree),
                method,
                params,
            }] if *method == methods::WORKSPACE_WORKTREE && params["action"] == "list"
        ));
        assert_eq!(state.overlay.as_ref().unwrap().kind, OverlayKind::Worktree);
        assert!(state.overlay.as_ref().unwrap().loading);

        let mut create = crate::app::tests::state();
        create.composer.set_text("/worktree create demo");
        let actions = create.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Worktree {
                    action: WorkspaceWorktreeAction::Create,
                    refresh_overlay: false,
                },
                params,
                ..
            }] if params["session_id"] == "session-1"
                && params["name"] == "demo"
        ));

        let mut prompt = crate::app::tests::state();
        prompt.composer.set_text("/worktree create");
        assert!(
            prompt
                .handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );
        assert!(matches!(
            prompt.modals.front(),
            Some(Modal::Prompt(modal)) if modal.kind == PromptKind::WorktreeCreate
        ));
        if let Some(Modal::Prompt(modal)) = prompt.modals.front_mut() {
            modal.input = "demo".to_owned();
            modal.cursor = 4;
        }
        let actions = prompt.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Worktree {
                    action: WorkspaceWorktreeAction::Create,
                    refresh_overlay: false,
                },
                params,
                ..
            }] if params["session_id"] == "session-1" && params["name"] == "demo"
        ));
    }

    fn goal_json(status: &str, objective: &str) -> Value {
        json!({
            "objective": objective,
            "status": status,
            "token_budget": 20_000,
            "tokens_used": 1_250,
            "time_used_seconds": 125,
            "created_at_unix_ms": 1_760_000_000_000_u64,
            "updated_at_unix_ms": 1_760_000_125_000_u64
        })
    }

    #[test]
    fn goal_commands_open_overlay_mutate_and_confirm_replacement() {
        let mut app = state();
        let goal = goal_json("active", "ship the migration");
        app.composer.set_text("/goal");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Goal),
                method,
                params,
            }] if *method == methods::SESSION_GOAL_GET && params["session_id"] == "session-1"
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Goal);
        assert!(app.overlay.as_ref().unwrap().loading);

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Goal),
            result: Ok(json!({"goal": goal})),
        });
        let overlay = app.overlay.as_ref().unwrap();
        assert!(!overlay.loading);
        assert!(
            overlay
                .detail
                .as_deref()
                .unwrap_or_default()
                .contains("Objective: ship the migration")
        );
        assert_eq!(
            overlay
                .items
                .iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            vec!["edit goal", "pause goal", "clear goal"]
        );
        assert!(app.status_summary().contains("goal active"));

        app.overlay.as_mut().unwrap().selected = 1;
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::GoalSet,
                method,
                params,
            }] if *method == methods::SESSION_GOAL_SET && params["status"] == "paused"
        ));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::GoalSet,
            result: Ok(json!({"goal": goal_json("paused", "ship the migration")})),
        });
        assert_eq!(app.goal.as_ref().unwrap().status, GoalStatus::Paused);
        assert_eq!(app.overlay.as_ref().unwrap().items[1].label, "resume goal");
        assert!(app.status_summary().contains("goal paused"));

        app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.overlay.is_none());
        app.composer.set_text("/goal clear");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::GoalClear,
                method,
                ..
            }] if *method == methods::SESSION_GOAL_CLEAR
        ));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::GoalClear,
            result: Ok(json!({"cleared": true})),
        });
        assert!(app.goal.is_none());
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text == "Goal cleared"
        ));

        app.goal = Some(serde_json::from_value(goal_json("active", "ship the migration")).unwrap());
        app.composer.set_text("/goal finish release");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(matches!(
            app.modals.front(),
            Some(Modal::Confirm(confirm))
                if confirm.action
                    == ConfirmAction::ReplaceGoal {
                        objective: "finish release".to_owned()
                    }
        ));
        app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.modals.is_empty());
        app.composer.set_text("/goal finish release");
        app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        if let Some(Modal::Confirm(confirm)) = app.modals.front_mut() {
            confirm.selected = 1;
        }
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::GoalSet,
                params,
                ..
            }] if params["objective"] == "finish release" && params["status"] == "active"
        ));
    }

    #[test]
    fn goal_editor_tracks_status_and_core_updates() {
        let mut app = state();
        app.goal = Some(serde_json::from_value(goal_json("complete", "finished work")).unwrap());
        app.composer.set_text("/goal edit");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(matches!(
            app.modals.front(),
            Some(Modal::Prompt(prompt))
                if prompt.kind == PromptKind::GoalEdit
                    && prompt.input == "finished work"
        ));
        app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.modals.is_empty());
        app.composer.set_text("/goal edit");
        app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        if let Some(Modal::Prompt(prompt)) = app.modals.front_mut() {
            prompt.input = "better objective".to_owned();
            prompt.cursor = prompt.input.len();
        }
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::GoalSet,
                params,
                ..
            }] if params["objective"] == "better objective" && params["status"] == "active"
        ));

        app.handle(event_notification(
            "goal.updated",
            json!({"goal": goal_json("budget_limited", "better objective")}),
        ));
        assert_eq!(app.goal.as_ref().unwrap().status, GoalStatus::BudgetLimited);
        assert!(app.status_summary().contains("goal budget limited"));
        app.handle(event_notification("goal.updated", json!({})));
        assert!(app.goal.is_none());
        assert!(!app.status_summary().contains("goal "));
    }

    #[test]
    fn persistent_command_uses_advertised_capability_and_restores_effort() {
        let mut app = state();
        app.reasoning_efforts = vec![
            ReasoningEffort::Medium,
            ReasoningEffort::High,
            ReasoningEffort::Persistent,
        ];
        app.reasoning_effort = "high".to_owned();
        app.composer.set_text("/persistent");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SetEffort(Some(effort))] if effort == "persistent"
        ));
        assert_eq!(app.reasoning_effort, "persistent");

        app.composer.set_text("/persistent");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SetEffort(Some(effort))] if effort == "high"
        ));
        assert_eq!(app.reasoning_effort, "high");

        app.composer.set_text("/goal");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SetEffort(Some(effort))] if effort == "persistent"
        ));
        assert_eq!(app.reasoning_effort, "persistent");
        app.composer.set_text("/goal");
        assert!(
            app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );

        let mut unsupported = state();
        unsupported.composer.set_text("/persistent");
        let actions = unsupported.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(matches!(
            unsupported.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Error(text)) if text.contains("persistent mode is unavailable")
        ));

        let mut status = state();
        status.handle(AppEvent::RpcResult {
            tag: RpcTag::Status,
            result: Ok(json!({
                "workspace": ".",
                "provider": "scripted",
                "model": "scripted",
                "turn_state": "idle",
                "context_used_tokens": 0,
                "context_window": 8192,
                "compact_threshold": 0.8,
                "reasoning_effort": "high",
                "reasoning_efforts": ["high", "persistent"],
                "approval_mode": "ask",
                "turn_active": false,
                "goal": goal_json("active", "ship the migration")
            })),
        });
        assert_eq!(
            status.reasoning_efforts,
            vec![ReasoningEffort::High, ReasoningEffort::Persistent]
        );
        assert_eq!(status.goal.as_ref().unwrap().status, GoalStatus::Active);
    }

    #[test]
    fn ps_overlay_lists_background_processes_and_refreshes() {
        let mut app = state();
        assert_eq!(slash_commands().len(), 66);
        assert!(
            slash_commands()
                .iter()
                .any(|(command, _)| *command == "/ps")
        );
        assert!(
            slash_commands()
                .iter()
                .any(|(command, _)| *command == "/stop")
        );
        assert!(
            slash_commands()
                .iter()
                .any(|(command, _)| *command == "/context")
        );
        assert!(
            slash_commands()
                .iter()
                .any(|(command, _)| *command == "/new-context")
        );
        assert!(
            slash_commands()
                .iter()
                .any(|(command, _)| *command == "/side")
        );
        assert!(
            slash_commands()
                .iter()
                .any(|(command, _)| *command == "/btw")
        );

        app.composer.set_text("/ps");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Ps),
                method,
                params,
            }] if *method == methods::PROCESS_LIST
                && params["session_id"] == "session-1"
                && params["include_finished"] == true
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Ps);
        assert!(app.overlay.as_ref().unwrap().loading);

        let processes = json!({
            "processes": [
                {
                    "id": "job-1",
                    "session_id": "session-1",
                    "command": "cargo test",
                    "workspace": "D:\\project",
                    "pid": 42,
                    "status": "running",
                    "pty": true,
                    "started_at_unix_ms": 100,
                    "output_truncated": false
                },
                {
                    "id": "job-2",
                    "session_id": "session-1",
                    "command": "echo done",
                    "workspace": "D:\\project",
                    "pid": 43,
                    "status": "exited",
                    "exit_code": 0,
                    "pty": true,
                    "started_at_unix_ms": 200,
                    "output_truncated": true
                }
            ]
        });
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Ps),
            result: Ok(processes.clone()),
        });
        let overlay = app.overlay.as_ref().unwrap();
        assert!(!overlay.loading);
        assert_eq!(overlay.items.len(), 2);
        assert!(overlay.items[0].label.contains("job-1"));
        assert!(overlay.items[0].label.contains("running"));
        assert!(overlay.items[0].label.contains("cargo test"));
        assert!(overlay.items[0].detail.contains("session: session-1"));
        assert_eq!(overlay.items[1].data["status"], "exited");

        app.overlay.as_mut().unwrap().selected = 1;
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::TerminalRead { process_id },
                method,
                params,
            }] if process_id == "job-2"
                && *method == methods::PROCESS_READ
                && params["tail"] == true
        ));
        let overlay = app.overlay.as_ref().unwrap();
        assert_eq!(overlay.kind, OverlayKind::Terminal);
        assert_eq!(overlay.terminal.as_ref().unwrap().info.exit_code, Some(0));

        let actions = app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Ps),
                method,
                ..
            }] if *method == methods::PROCESS_LIST
        ));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Ps),
            result: Ok(processes.clone()),
        });

        let actions = app.handle(key_event(KeyCode::Char('r'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Ps),
                method,
                ..
            }] if *method == methods::PROCESS_LIST
        ));
        assert!(app.overlay.as_ref().unwrap().loading);
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Ps),
            result: Ok(processes),
        });

        let actions = app.handle(AppEvent::RpcResult {
            tag: RpcTag::ProcessClean {
                session_id: "session-1".to_owned(),
            },
            result: Ok(json!({"stopped": 1, "removed": 2})),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Ps),
                method,
                ..
            }] if *method == methods::PROCESS_LIST
        ));
        assert!(app.overlay.as_ref().unwrap().loading);
    }

    #[test]
    fn stop_command_cleans_processes_and_reports_counts() {
        let mut app = state();
        app.composer.set_text("/stop");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::ProcessClean { session_id },
                method,
                params,
            }] if session_id == "session-1"
                && *method == methods::PROCESS_CLEAN
                && params["session_id"] == "session-1"
        ));

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::ProcessClean {
                session_id: "session-1".to_owned(),
            },
            result: Ok(json!({"stopped": 2, "removed": 3})),
        });
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text))
                if text == "stopped 2 background process(es); removed 3"
        ));

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::ProcessClean {
                session_id: "session-1".to_owned(),
            },
            result: Err("denied".to_owned()),
        });
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Error(text))
                if text.contains("stop background processes failed: denied")
        ));
    }

    fn terminal_process(id: &str, status: ProcessStatus, pty: bool) -> ProcessInfo {
        ProcessInfo {
            id: id.to_owned(),
            session_id: "session-1".to_owned(),
            command: "findstr .".to_owned(),
            workspace: ".".to_owned(),
            pid: Some(42),
            status,
            exit_code: (status == ProcessStatus::Exited).then_some(0),
            pty,
            started_at_unix_ms: 100,
            output_truncated: false,
        }
    }

    fn process_event(
        process: &ProcessInfo,
        start_cursor: u64,
        next_cursor: u64,
        output: &str,
        truncated: bool,
    ) -> AppEvent {
        AppEvent::Core(json!({
            "jsonrpc": "2.0",
            "kl_protocol": 1,
            "method": PROCESS_EVENT_METHOD,
            "params": {
                "session_id": process.session_id,
                "process": serde_json::to_value(process).unwrap(),
                "start_cursor": start_cursor,
                "next_cursor": next_cursor,
                "output": output,
                "truncated": truncated
            }
        }))
    }

    #[test]
    fn terminal_pane_streams_vt_output_and_forwards_keys_resize_and_stop() {
        let mut app = state();
        let info = terminal_process("job-1", ProcessStatus::Running, true);
        let actions = app.open_terminal_pane(info.clone());
        assert_eq!(actions.len(), 2);
        assert!(matches!(
            &actions[0],
            AppAction::Rpc {
                tag: RpcTag::TerminalRead { process_id },
                method,
                params,
            } if process_id == "job-1"
                && *method == methods::PROCESS_READ
                && params["tail"] == true
                && params["limit"] == 64 * 1024
        ));
        assert!(matches!(
            &actions[1],
            AppAction::Rpc {
                tag: RpcTag::TerminalResize { process_id },
                method,
                params,
            } if process_id == "job-1"
                && *method == methods::PROCESS_RESIZE
                && params["rows"] == 22
                && params["cols"] == 76
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Terminal);
        assert!(app.overlay.as_ref().unwrap().loading);

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::TerminalRead {
                process_id: "job-1".to_owned(),
            },
            result: Ok(json!({
                "process": info,
                "output": "\u{1b}[32mboot\u{1b}[0m\r\nready",
                "next_cursor": 20,
                "truncated": false
            })),
        });
        let overlay = app.overlay.as_ref().unwrap();
        assert!(!overlay.loading);
        let pane = overlay.terminal.as_ref().unwrap();
        assert!(pane.output.contains("\u{1b}[32m"));
        assert!(pane.screen().contents().contains("boot"));
        assert!(pane.screen().contents().contains("ready"));
        assert_eq!(pane.cursor, 20);

        let actions = app.handle(process_event(&info, 20, 24, "> hi", false));
        assert!(actions.is_empty());
        let pane = app.overlay.as_ref().unwrap().terminal.as_ref().unwrap();
        assert!(pane.screen().contents().contains("> hi"));
        assert_eq!(pane.cursor, 24);

        let many = (0..30)
            .map(|line| format!("row{line}\r\n"))
            .collect::<String>();
        let next_cursor = 24 + many.len() as u64;
        app.handle(process_event(&info, 24, next_cursor, &many, false));
        app.hit_map = crate::ui::HitMap::default();
        app.hit_map.add(
            ratatui::layout::Rect::new(0, 0, 20, 5),
            crate::ui::HitTarget::Pager,
        );
        app.handle(AppEvent::Terminal(crossterm::event::Event::Mouse(
            crossterm::event::MouseEvent {
                kind: crossterm::event::MouseEventKind::ScrollUp,
                column: 1,
                row: 1,
                modifiers: KeyModifiers::NONE,
            },
        )));
        assert_eq!(
            app.overlay
                .as_ref()
                .unwrap()
                .terminal
                .as_ref()
                .unwrap()
                .scroll,
            3
        );
        app.handle(AppEvent::Terminal(crossterm::event::Event::Mouse(
            crossterm::event::MouseEvent {
                kind: crossterm::event::MouseEventKind::ScrollDown,
                column: 1,
                row: 1,
                modifiers: KeyModifiers::NONE,
            },
        )));
        assert_eq!(
            app.overlay
                .as_ref()
                .unwrap()
                .terminal
                .as_ref()
                .unwrap()
                .scroll,
            0
        );

        for (key, expected) in [
            (key_event(KeyCode::Char('e'), KeyModifiers::NONE), "e"),
            (key_event(KeyCode::Up, KeyModifiers::NONE), "\u{1b}[A"),
            (
                key_event(KeyCode::Char('c'), KeyModifiers::CONTROL),
                "\u{3}",
            ),
            (
                key_event(KeyCode::Char('l'), KeyModifiers::CONTROL),
                "\u{c}",
            ),
            (
                key_event(KeyCode::Char('['), KeyModifiers::CONTROL),
                "\u{1b}",
            ),
        ] {
            let actions = app.handle(key);
            assert!(matches!(
                actions.as_slice(),
                [AppAction::Rpc {
                    tag: RpcTag::TerminalWrite { process_id },
                    method,
                    params,
                }] if process_id == "job-1"
                    && *method == methods::PROCESS_WRITE
                    && params["input"] == expected
            ));
        }

        let actions = app.handle(AppEvent::Terminal(crossterm::event::Event::Resize(100, 40)));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::TerminalResize { .. },
                method,
                params,
            }] if *method == methods::PROCESS_RESIZE
                && params["rows"] == 38
                && params["cols"] == 96
        ));
        assert_eq!(
            app.overlay
                .as_ref()
                .unwrap()
                .terminal
                .as_ref()
                .unwrap()
                .screen()
                .size(),
            (38, 96)
        );

        let actions = app.handle(key_event(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::TerminalResize { .. },
                method,
                params,
            }] if *method == methods::PROCESS_RESIZE
                && params["rows"] == 38
                && params["cols"] == 96
        ));

        let actions = app.handle(key_event(KeyCode::Char('t'), KeyModifiers::CONTROL));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::TerminalTerminate { process_id },
                method,
                ..
            }] if process_id == "job-1" && *method == methods::PROCESS_TERMINATE
        ));
        let stopped = terminal_process("job-1", ProcessStatus::Stopped, true);
        assert!(
            app.handle(process_event(&stopped, next_cursor, next_cursor, "", false))
                .is_empty()
        );
        let pane = app.overlay.as_ref().unwrap().terminal.as_ref().unwrap();
        assert!(!pane.running());
        assert_eq!(pane.footer(), "↑↓ scroll · Esc back to processes");

        let actions = app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Ps),
                method,
                ..
            }] if *method == methods::PROCESS_LIST
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Ps);
    }

    #[test]
    fn terminal_pane_escape_goes_to_pty_and_ctrl_right_bracket_returns_to_processes() {
        let mut app = state();
        let info = terminal_process("job-1", ProcessStatus::Running, true);
        app.open_terminal_pane(info);
        let actions = app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::TerminalWrite { process_id },
                method,
                params,
            }] if process_id == "job-1"
                && *method == methods::PROCESS_WRITE
                && params["input"] == "\u{1b}"
        ));
        let actions = app.handle(key_event(KeyCode::Char(']'), KeyModifiers::CONTROL));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Ps),
                method,
                ..
            }] if *method == methods::PROCESS_LIST
        ));
    }

    #[test]
    fn terminal_paste_honors_bracketed_paste_mode() {
        let mut app = state();
        let info = terminal_process("job-1", ProcessStatus::Running, true);
        app.open_terminal_pane(info);
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::TerminalRead {
                process_id: "job-1".to_owned(),
            },
            result: Ok(json!({
                "process": terminal_process("job-1", ProcessStatus::Running, true),
                "output": "\u{1b}[?2004h",
                "next_cursor": 8,
                "truncated": false
            })),
        });
        let actions = app.handle(AppEvent::Terminal(crossterm::event::Event::Paste(
            "one\r\ntwo".to_owned(),
        )));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::TerminalWrite { process_id },
                method,
                params,
            }] if process_id == "job-1"
                && *method == methods::PROCESS_WRITE
                && params["input"] == "\u{1b}[200~one\ntwo\u{1b}[201~"
        ));
    }

    #[test]
    fn terminal_pane_buffers_initial_events_and_catches_up_gaps() {
        let mut app = state();
        let info = terminal_process("job-1", ProcessStatus::Running, true);
        app.open_terminal_pane(info.clone());
        assert!(
            app.handle(process_event(&info, 0, 3, "abc", false))
                .is_empty()
        );
        assert_eq!(
            app.overlay
                .as_ref()
                .unwrap()
                .terminal
                .as_ref()
                .unwrap()
                .output,
            ""
        );

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::TerminalRead {
                process_id: "job-1".to_owned(),
            },
            result: Ok(json!({
                "process": info,
                "output": "",
                "next_cursor": 0,
                "truncated": false
            })),
        });
        let pane = app.overlay.as_ref().unwrap().terminal.as_ref().unwrap();
        assert_eq!(pane.output, "abc");
        assert_eq!(pane.cursor, 3);

        let actions = app.handle(process_event(&info, 8, 10, "xy", false));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::TerminalRead { process_id },
                method,
                params,
            }] if process_id == "job-1"
                && *method == methods::PROCESS_READ
                && params["tail"] == false
                && params["cursor"] == 3
        ));
        assert!(
            app.handle(process_event(&info, 10, 12, "zz", false))
                .is_empty()
        );
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::TerminalRead {
                process_id: "job-1".to_owned(),
            },
            result: Ok(json!({
                "process": info,
                "output": "defghxy",
                "next_cursor": 10,
                "truncated": false
            })),
        });
        let pane = app.overlay.as_ref().unwrap().terminal.as_ref().unwrap();
        assert_eq!(pane.output, "abcdefghxyzz");
        assert_eq!(pane.cursor, 12);
        assert!(!pane.resync_pending);

        let actions = app.handle(AppEvent::Reconnected(Ok(())));
        assert!(matches!(
            actions.last(),
            Some(AppAction::Rpc {
                tag: RpcTag::TerminalRead { process_id },
                method,
                params,
            }) if process_id == "job-1"
                && *method == methods::PROCESS_READ
                && params["tail"] == true
        ));
        assert!(app.overlay.as_ref().unwrap().loading);
    }

    #[test]
    fn live_core_and_reconnect_refresh_transcript_without_losing_interaction_state() {
        let mut app = state();
        app.items = vec![
            ChatItem {
                kind: ChatItemKind::User {
                    seq: Some(1),
                    text: "hello needle".to_owned(),
                    attachments: Vec::new(),
                },
            },
            ChatItem {
                kind: ChatItemKind::Assistant("answer one".to_owned()),
            },
        ];
        app.open_transcript();
        let (needle_line, user_block) = {
            let transcript = app
                .overlay
                .as_mut()
                .and_then(|overlay| overlay.transcript.as_mut())
                .unwrap();
            let needle_line = transcript
                .lines
                .iter()
                .position(|line| line.contains("needle"))
                .unwrap();
            let user_block = transcript
                .blocks
                .iter()
                .position(|block| block.label == "User message")
                .unwrap();
            transcript.cursor = needle_line;
            transcript.cursor_column = 4;
            transcript.preferred_column = Some(6);
            transcript.scroll = 0;
            transcript.anchor = Some(TranscriptPoint {
                line: needle_line,
                column: 1,
            });
            transcript.selection_unit = TranscriptSelectionUnit::Word;
            transcript.find_input = true;
            transcript.find_query = "needle".to_owned();
            transcript.matches = find_lines(&transcript.lines, "needle");
            transcript.match_index = 0;
            transcript.marked_block = Some(user_block);
            (needle_line, user_block)
        };

        app.handle(event_notification(
            "subagent.activity",
            json!({
                "event_id": "subagent-started-child-1",
                "agent_session_id": "child-1",
                "turn_id": "turn-1",
                "kind": "started",
                "model": "scripted",
                "occurred_at_ms": 1
            }),
        ));
        let transcript = app
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert!(
            transcript
                .lines
                .iter()
                .any(|line| line.contains("subagent started: child-1"))
        );
        assert_eq!(transcript.cursor, needle_line);
        assert_eq!(transcript.cursor_column, 4);
        assert_eq!(transcript.preferred_column, Some(6));
        assert_eq!(transcript.scroll, 0);
        assert_eq!(
            transcript.anchor,
            Some(TranscriptPoint {
                line: needle_line,
                column: 1
            })
        );
        assert_eq!(transcript.selection_unit, TranscriptSelectionUnit::Word);
        assert!(transcript.find_input);
        assert_eq!(transcript.find_query, "needle");
        assert_eq!(transcript.matches, vec![needle_line]);
        assert_eq!(transcript.marked_block, Some(user_block));

        app.handle(AppEvent::Reconnected(Ok(())));
        let transcript = app
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert!(
            transcript
                .lines
                .iter()
                .any(|line| line.contains("reconnected to core"))
        );
        assert_eq!(transcript.cursor, needle_line);
        assert_eq!(
            transcript.anchor,
            Some(TranscriptPoint {
                line: needle_line,
                column: 1
            })
        );
        assert_eq!(transcript.find_query, "needle");
        assert_eq!(
            transcript
                .marked_block
                .and_then(|index| transcript.blocks.get(index))
                .map(|block| block.label.as_str()),
            Some("User message")
        );
    }

    #[test]
    fn subagent_activity_streams_into_transcript_and_refreshes_overlay() {
        let mut app = state();
        let started = event_notification(
            "subagent.activity",
            json!({
                "event_id": "subagent-started-child-1",
                "agent_session_id": "child-1",
                "turn_id": "turn-1",
                "kind": "started",
                "model": "scripted",
                "occurred_at_ms": 1
            }),
        );
        assert!(app.handle(started).is_empty());
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text == "subagent started: child-1"
        ));

        app.composer.set_text("/subagents");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { method, .. }] if *method == methods::SUBAGENT_LIST
        ));
        let actions = app.handle(event_notification(
            "subagent.activity",
            json!({
                "event_id": "subagent-completed-child-1",
                "agent_session_id": "child-1",
                "turn_id": "turn-1",
                "kind": "completed",
                "occurred_at_ms": 2
            }),
        ));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { method, .. }] if *method == methods::SUBAGENT_LIST
        ));
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(text)) if text == "subagent completed: child-1"
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Subagents);
    }
    #[test]
    fn subagent_commands_spawn_browse_message_interrupt_and_close() {
        let mut app = state();
        app.composer.set_text("/subagent inspect src");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SubagentAction { open_overlay: true, .. },
                method,
                params,
            }] if *method == methods::SUBAGENT_SPAWN
                && params["parent_session_id"] == "session-1"
                && params["prompt"] == "inspect src"
        ));

        let actions = app.handle(AppEvent::RpcResult {
            tag: RpcTag::SubagentAction {
                label: "subagent spawned".to_owned(),
                open_overlay: true,
            },
            result: Ok(json!({
                "subagent": {
                    "session_id": "child-1",
                    "parent_session_id": "session-1",
                    "name": "scout",
                    "status": "working",
                    "message_count": 1,
                    "created_at": "2026-01-01T00:00:00Z",
                    "updated_at": "2026-01-01T00:00:01Z"
                },
                "turn_id": "turn-1"
            })),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Subagents),
                method,
                ..
            }] if *method == methods::SUBAGENT_LIST
        ));
        assert_eq!(app.overlay.as_ref().unwrap().kind, OverlayKind::Subagents);

        let list = json!({
            "subagents": [{
                "session_id": "child-1",
                "parent_session_id": "session-1",
                "name": "scout",
                "task": "inspect src",
                "last_message": "found it",
                "status": "completed",
                "message_count": 2,
                "created_at": "2026-01-01T00:00:00Z",
                "updated_at": "2026-01-01T00:00:01Z"
            }]
        });
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Subagents),
            result: Ok(list.clone()),
        });
        let overlay = app.overlay.as_ref().unwrap();
        assert_eq!(overlay.items.len(), 1);
        assert!(
            overlay.items[0]
                .label
                .contains("scout · completed · 2 msgs")
        );
        assert!(overlay.items[0].detail.contains("last message: found it"));
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SwitchSession(id)] if id == "child-1"
        ));

        app.composer.set_text("/subagents");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { method, .. }] if *method == methods::SUBAGENT_LIST
        ));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::Overlay(OverlayKind::Subagents),
            result: Ok(list),
        });

        app.handle(key_event(KeyCode::Char('m'), KeyModifiers::NONE));
        assert!(matches!(
            app.modals.front(),
            Some(Modal::Prompt(PromptModal {
                kind: PromptKind::SubagentMessage(id),
                ..
            })) if id == "child-1"
        ));
        let actions = app.submit_prompt(
            &PromptKind::SubagentMessage("child-1".to_owned()),
            "continue",
        );
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SubagentAction { open_overlay: false, .. },
                method,
                params,
            }] if *method == methods::SUBAGENT_MESSAGE
                && params["session_id"] == "child-1"
                && params["prompt"] == "continue"
        ));
        app.modals.clear();
        let actions = app.handle(key_event(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SubagentAction { open_overlay: false, .. },
                method,
                params,
            }] if *method == methods::SUBAGENT_INTERRUPT
                && params["session_id"] == "child-1"
        ));
        app.handle(key_event(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(matches!(
            app.modals.front(),
            Some(Modal::Confirm(ConfirmModal {
                action: ConfirmAction::CloseSubagent { session_id },
                selected: 0,
                dangerous: true,
                ..
            })) if session_id == "child-1"
        ));
        let actions = app.confirm_modal_action(&ConfirmAction::CloseSubagent {
            session_id: "child-1".to_owned(),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { method, params, .. }]
                if *method == methods::SUBAGENT_CLOSE
                    && params["session_id"] == "child-1"
        ));
    }

    #[test]
    fn side_commands_start_switch_block_and_close() {
        let mut app = state();
        let actions = app.handle(key_event(KeyCode::Char('/'), KeyModifiers::CONTROL));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::StartSide {
                parent_session_id,
                prompt: None,
            }] if parent_session_id == "session-1"
        ));
        app.composer.set_text("/side quick question");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::StartSide {
                parent_session_id,
                prompt: Some(prompt),
            }] if parent_session_id == "session-1" && prompt == "quick question"
        ));

        app.composer.set_text("/btw");
        assert!(
            app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Error(message)) if message == "usage: /btw <question>"
        ));

        let mut snapshot = side_state().snapshot;
        snapshot.parent_session_id = Some("session-1".to_owned());
        let actions = app.handle(AppEvent::SideSwitched {
            result: Ok(snapshot),
            writer: true,
            prompt: Some("quick question".to_owned()),
        });
        assert_eq!(app.snapshot.kind, SessionKind::Side);
        assert!(actions.iter().any(|action| matches!(
            action,
            AppAction::SendTurn { prompt, .. } if prompt == "quick question"
        )));
        assert!(app.status_summary().starts_with("side · "));

        app.composer.set_text("/rename renamed");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Error(message))
                if message == "Side conversations cannot be renamed."
        ));

        let mut app = side_state();
        app.composer.set_text("/side");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SwitchSession(parent)] if parent == "parent-1"
        ));

        app.composer.set_text("/side close");
        app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            app.modals.front(),
            Some(Modal::Confirm(ConfirmModal {
                action: ConfirmAction::CloseSide {
                    session_id,
                    parent_session_id,
                },
                selected: 0,
                dangerous: true,
                ..
            })) if session_id == "side-1" && parent_session_id == "parent-1"
        ));
        let actions = app.confirm_modal_action(&ConfirmAction::CloseSide {
            session_id: "side-1".to_owned(),
            parent_session_id: "parent-1".to_owned(),
        });
        assert!(matches!(
            actions.as_slice(),
            [AppAction::CloseSide {
                session_id,
                parent_session_id,
            }] if session_id == "side-1" && parent_session_id == "parent-1"
        ));

        let mut app = side_state();
        let actions = app.handle(key_event(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SwitchSession(parent)] if parent == "parent-1"
        ));
    }

    #[test]
    fn statusline_and_title_commands_validate_and_emit_preferences() {
        let mut app = state();
        app.snapshot.name = Some("Visible session".to_owned());
        app.context_window = 8192;
        app.context_used_tokens = 2048;

        app.composer.set_text("/statusline model,context");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SaveUiPreferences {
                status_line,
                terminal_title,
            }] if status_line == &vec![StatusLineItem::Model, StatusLineItem::Context]
                && terminal_title == &default_terminal_title()
        ));
        assert_eq!(app.status_summary(), "scripted/scripted · ctx 25%");

        app.composer.set_text("/title session");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SaveUiPreferences { terminal_title, .. }]
                if terminal_title == &vec![StatusLineItem::Session]
        ));
        assert_eq!(app.terminal_title_text(), "KL · Visible session");

        app.composer.set_text("/statusline off");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SaveUiPreferences { status_line, .. }] if status_line.is_empty()
        ));
        assert_eq!(app.status_summary(), "");

        app.composer.set_text("/title bogus");
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert!(matches!(
            app.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Error(message)) if message.contains("unknown status item")
        ));
    }

    #[test]
    fn statusline_picker_toggles_items_and_saves_on_enter() {
        let mut app = state();
        app.composer.set_text("/statusline");
        assert!(
            app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );
        let overlay = app.overlay.as_ref().expect("status line overlay");
        assert_eq!(overlay.kind, OverlayKind::StatusLine);
        assert_eq!(overlay.items.len(), StatusLineItem::ALL.len());
        let cost_index = overlay
            .items
            .iter()
            .position(|item| item.data["item"] == "cost")
            .expect("cost item");
        app.overlay.as_mut().unwrap().selected = cost_index;
        assert!(
            app.handle(key_event(KeyCode::Char(' '), KeyModifiers::NONE))
                .is_empty()
        );
        assert_eq!(
            app.overlay.as_ref().unwrap().items[cost_index].data["enabled"],
            json!(true)
        );
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.iter().any(|action| matches!(
            action,
            AppAction::SaveUiPreferences { status_line, .. }
                if status_line.contains(&StatusLineItem::Cost)
        )));
        assert!(app.overlay.is_none());
    }

    #[test]
    fn tui_mode_picker_saves_next_launch_without_changing_live_mode() {
        let mut app = state();
        app.fullscreen_transcript = true;
        app.composer.set_text("/tui");
        assert!(
            app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );
        let overlay = app.overlay.as_ref().expect("TUI mode overlay");
        assert_eq!(overlay.kind, OverlayKind::TuiMode);
        assert_eq!(overlay.selected, 1);
        assert_eq!(overlay.items.len(), 2);
        assert_eq!(overlay.items[0].label, "Scrollback");
        assert_eq!(overlay.items[1].label, "Fullscreen");
        assert_eq!(overlay.items[1].data["current"], json!(true));

        assert!(
            app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE))
                .is_empty()
        );
        assert!(app.overlay.is_none());
        assert!(app.fullscreen_transcript);

        app.hit_map = crate::ui::HitMap::default();
        app.hit_map.add(
            ratatui::layout::Rect::new(4, 4, 20, 2),
            crate::ui::HitTarget::OverlayItem(0),
        );
        app.composer.set_text("/tui");
        assert!(
            app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE))
                .is_empty()
        );
        app.handle(AppEvent::Terminal(Event::Mouse(
            crossterm::event::MouseEvent {
                kind: crossterm::event::MouseEventKind::Moved,
                column: 5,
                row: 4,
                modifiers: KeyModifiers::NONE,
            },
        )));
        assert_eq!(app.overlay.as_ref().unwrap().selected, 0);
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SaveFullscreenTranscript { enabled: false }]
        ));
        assert!(app.overlay.is_none());
        assert!(app.fullscreen_transcript);
    }

    #[test]
    fn terminal_title_strips_control_characters() {
        let mut app = state();
        app.snapshot.name = Some("bad\u{1b}]0;spoof\nname".to_owned());
        app.terminal_title = vec![StatusLineItem::Session];
        let title = app.terminal_title_text();
        assert!(!title.chars().any(char::is_control), "{title:?}");
        assert!(title.starts_with("KL · bad"));
    }

    #[test]
    fn initial_actions_query_project_trust() {
        let mut app = state();
        let actions = app.initial_actions();
        assert!(matches!(
            actions.first(),
            Some(AppAction::Rpc {
                tag: RpcTag::WorkspaceTrustStatus { workspace },
                method: methods::WORKSPACE_TRUST_GET,
                params,
            }) if workspace == "." && params["workspace"] == "."
        ));
        assert!(actions.iter().any(|action| matches!(
            action,
            AppAction::Rpc {
                tag: RpcTag::History,
                method: methods::SESSION_ITEM_LIST,
                params,
            } if params["session_id"] == "session-1" && params["limit"] == 200
        )));
    }

    #[test]
    fn unset_project_trust_prompts_once_and_enter_confirms() {
        let mut app = state();
        let status = json!({
            "workspace": ".",
            "project_root": "D:/project",
            "state": "unset"
        });
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceTrustStatus {
                workspace: ".".to_owned(),
            },
            result: Ok(status.clone()),
        });
        let Some(Modal::Confirm(confirm)) = app.modals.front() else {
            panic!("expected trust confirmation");
        };
        assert_eq!(confirm.selected, 1);
        assert_eq!(confirm.confirm_label, "Trust and continue");
        assert!(matches!(
            &confirm.action,
            ConfirmAction::TrustProject {
                workspace,
                project_root
            } if workspace == "." && project_root == "D:/project"
        ));

        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::WorkspaceTrust { workspace, project_root },
                method: methods::WORKSPACE_TRUST,
                params,
            }] if workspace == "." && project_root == "D:/project" && params["workspace"] == "."
        ));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceTrustStatus {
                workspace: ".".to_owned(),
            },
            result: Ok(status),
        });
        assert!(app.modals.is_empty(), "same project must not prompt twice");
    }

    #[test]
    fn project_trust_cancel_is_remembered_and_untrusted_stays_silent() {
        let mut app = state();
        let status = json!({
            "workspace": ".",
            "project_root": "D:/project",
            "state": "unset"
        });
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceTrustStatus {
                workspace: ".".to_owned(),
            },
            result: Ok(status.clone()),
        });
        app.handle(key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.modals.is_empty());
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceTrustStatus {
                workspace: ".".to_owned(),
            },
            result: Ok(status),
        });
        assert!(app.modals.is_empty());

        app.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceTrustStatus {
                workspace: ".".to_owned(),
            },
            result: Ok(json!({
                "workspace": ".",
                "project_root": "D:/other",
                "state": "untrusted"
            })),
        });
        assert!(app.modals.is_empty());
        assert!(app.items.iter().any(|item| matches!(
            &item.kind,
            ChatItemKind::Info(message) if message.contains("marked untrusted")
        )));
    }

    #[test]
    fn trust_failure_allows_a_later_prompt() {
        let mut app = state();
        let status = json!({
            "workspace": ".",
            "project_root": "D:/project",
            "state": "unset"
        });
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceTrustStatus {
                workspace: ".".to_owned(),
            },
            result: Ok(status.clone()),
        });
        app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceTrust {
                workspace: ".".to_owned(),
                project_root: "D:/project".to_owned(),
            },
            result: Err("disk full".to_owned()),
        });
        app.handle(AppEvent::RpcResult {
            tag: RpcTag::WorkspaceTrustStatus {
                workspace: ".".to_owned(),
            },
            result: Ok(status),
        });
        assert!(matches!(app.modals.front(), Some(Modal::Confirm(_))));
        assert!(app.items.iter().any(|item| matches!(
            &item.kind,
            ChatItemKind::Error(message) if message.contains("trust project failed")
        )));
    }

    #[test]
    fn terminal_notifications_respect_focus_filters_and_priority() {
        use crate::config::{NotificationCondition, NotificationMethod, Notifications};

        let mut app = state();
        app.handle(event_notification(
            "tool.approval.requested",
            json!({
                "approval_id": "approval-1",
                "turn_id": "turn-1",
                "call_id": "call-1",
                "name": "shell",
                "action": "execute",
                "resource": "rm -rf build",
                "reason": "cleanup",
                "args": {}
            }),
        ));
        assert!(app.pending_notification.is_none());

        app.focused = false;
        app.handle(event_notification(
            "turn.completed",
            json!({"turn_id": "turn-1", "text": "first   response"}),
        ));
        assert_eq!(
            app.pending_notification,
            Some(PendingNotification {
                priority: 0,
                message: "first response".to_owned(),
            })
        );
        app.handle(event_notification(
            "tool.approval.requested",
            json!({
                "approval_id": "approval-2",
                "turn_id": "turn-2",
                "call_id": "call-2",
                "name": "shell",
                "action": "execute",
                "resource": "rm -rf build",
                "reason": "cleanup",
                "args": {}
            }),
        ));
        assert_eq!(
            app.take_pending_notification().as_deref(),
            Some("Approval requested: rm -rf build")
        );

        app.notification_settings = NotificationSettings {
            notifications: Notifications::Custom(vec!["approval-requested".to_owned()]),
            method: NotificationMethod::Auto,
            condition: NotificationCondition::Always,
        };
        app.focused = true;
        app.handle(event_notification(
            "tool.approval.requested",
            json!({
                "approval_id": "approval-3",
                "turn_id": "turn-3",
                "call_id": "call-3",
                "name": "shell",
                "action": "execute",
                "resource": "cargo publish",
                "reason": "publish",
                "args": {}
            }),
        ));
        assert!(app.pending_notification.is_some());
        app.take_pending_notification();
        app.handle(event_notification(
            "turn.completed",
            json!({"turn_id": "turn-3", "text": "hidden by custom filter"}),
        ));
        assert!(app.pending_notification.is_none());
    }

    #[test]
    fn terminal_notifications_preview_questions_and_empty_turns() {
        let mut app = state();
        app.focused = false;
        app.handle(event_notification(
            "user.input.requested",
            json!({
                "request_id": "input-1",
                "turn_id": "turn-1",
                "call_id": "call-1",
                "source": "agent",
                "title": "Deployment",
                "questions": [{
                    "id": "q1",
                    "header": "Choose   deployment target",
                    "question": "Where should this run?",
                    "options": []
                }]
            }),
        ));
        assert_eq!(
            app.take_pending_notification().as_deref(),
            Some("Question: Choose deployment target")
        );

        app.handle(event_notification(
            "turn.completed",
            json!({"turn_id": "turn-1", "text": "   "}),
        ));
        assert_eq!(
            app.take_pending_notification().as_deref(),
            Some("Agent turn complete")
        );

        app.handle(event_notification(
            "turn.failed",
            json!({"turn_id": "turn-2", "message": "provider down"}),
        ));
        assert!(app.pending_notification.is_none());
    }

    #[test]
    fn permission_requests_open_modal_and_reply_with_scoped_grants() {
        let mut app = state();
        let event = || {
            event_notification(
                "permissions.requested",
                json!({
                    "request_id": "permission-1",
                    "turn_id": "turn-1",
                    "call_id": "call-1",
                    "reason": "write generated output",
                    "permissions": {
                        "network": {"enabled": true},
                        "file_system": {
                            "entries": [{
                                "path": {"type": "path", "path": "out"},
                                "access": "write"
                            }]
                        }
                    }
                }),
            )
        };
        assert!(app.handle(event()).is_empty());
        let Some(Modal::Permission(permission)) = app.modals.front() else {
            panic!("expected permission modal");
        };
        assert_eq!(permission.request_id, "permission-1");
        assert!(
            permission
                .summary_lines()
                .iter()
                .any(|line| line == "network: enabled")
        );
        assert!(
            permission
                .summary_lines()
                .iter()
                .any(|line| line == "write: out")
        );

        assert!(
            app.handle(key_event(KeyCode::Right, KeyModifiers::NONE))
                .is_empty()
        );
        assert!(matches!(
            app.modals.front(),
            Some(Modal::Permission(permission)) if permission.selected == 1
        ));
        let actions = app.handle(key_event(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondPermissions {
                request_id,
                permissions,
                scope: PermissionGrantScope::Session,
                ..
            }] if request_id == "permission-1" && !permissions.is_empty()
        ));
        assert!(app.modals.is_empty());

        assert!(app.handle(event()).is_empty());
        let actions = app.handle(key_event(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondPermissions {
                request_id,
                permissions,
                scope: PermissionGrantScope::Turn,
                ..
            }] if request_id == "permission-1" && permissions.is_empty()
        ));
    }

    #[test]
    fn auto_approve_permissions_and_resolved_events_clear_pending_requests() {
        let mut app = state();
        app.auto_approve = true;
        let actions = app.handle(event_notification(
            "permissions.requested",
            json!({
                "request_id": "permission-2",
                "permissions": {"file_system": {"write": ["out"]}}
            }),
        ));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondPermissions {
                request_id,
                permissions,
                scope: PermissionGrantScope::Turn,
                ..
            }] if request_id == "permission-2" && !permissions.is_empty()
        ));
        assert!(app.modals.is_empty());

        app.auto_approve = false;
        app.handle(event_notification(
            "permissions.requested",
            json!({
                "request_id": "permission-3",
                "permissions": {"network": {"enabled": true}}
            }),
        ));
        assert!(matches!(app.modals.front(), Some(Modal::Permission(_))));
        app.handle(event_notification(
            "permissions.resolved",
            json!({
                "request_id": "permission-3",
                "permissions": {}
            }),
        ));
        assert!(app.modals.is_empty());
    }
    fn transcript_selection(lines: &[&str]) -> TranscriptSelection {
        TranscriptSelection {
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            scroll: 0,
            cursor: 0,
            cursor_column: 0,
            preferred_column: None,
            anchor: None,
            selection_unit: TranscriptSelectionUnit::Character,
            last_click: None,
            find_input: false,
            find_query: String::new(),
            matches: Vec::new(),
            match_index: 0,
            prompt_lines: Vec::new(),
            blocks: Vec::new(),
            marked_block: None,
            session_id: String::new(),
            allow_rewind: false,
            detailed: false,
        }
    }

    #[test]
    fn transcript_selection_ranges_respect_units_and_unicode() {
        let mut transcript = transcript_selection(&["alpha beta", "gamma delta"]);
        transcript.anchor = Some(TranscriptPoint { line: 0, column: 2 });
        transcript.selection_unit = TranscriptSelectionUnit::Word;
        transcript.cursor = 0;
        transcript.cursor_column = 8;
        assert_eq!(
            transcript_selected_text(&transcript).as_deref(),
            Some("alpha beta")
        );
        transcript.cursor_column = 5;
        assert_eq!(
            transcript_selected_text(&transcript).as_deref(),
            Some("alpha")
        );

        transcript.selection_unit = TranscriptSelectionUnit::Character;
        transcript.anchor = Some(TranscriptPoint { line: 0, column: 1 });
        transcript.cursor = 1;
        transcript.cursor_column = 2;
        assert_eq!(
            transcript_selected_text(&transcript).as_deref(),
            Some("lpha beta\ngam")
        );
        transcript.selection_unit = TranscriptSelectionUnit::Line;
        assert_eq!(
            transcript_selected_text(&transcript).as_deref(),
            Some("alpha beta\ngamma delta")
        );
        transcript.selection_unit = TranscriptSelectionUnit::Character;
        transcript.anchor = Some(TranscriptPoint { line: 1, column: 2 });
        transcript.cursor = 0;
        transcript.cursor_column = 1;
        assert_eq!(
            transcript_selected_text(&transcript).as_deref(),
            Some("lpha beta\ngam")
        );

        let mut unicode = transcript_selection(&["e\u{301}中x"]);
        assert_eq!(transcript_grapheme_end(&unicode.lines[0], 0), 3);
        assert_eq!(transcript_next_grapheme_start(&unicode.lines[0], 0), 3);
        assert_eq!(transcript_previous_grapheme_start(&unicode.lines[0], 3), 0);
        assert_eq!(transcript_byte_at_display_column("中文x", 1), 0);
        assert_eq!(transcript_byte_at_display_column("中文x", 2), 3);
        unicode.anchor = Some(TranscriptPoint { line: 0, column: 0 });
        assert_eq!(
            transcript_selected_text(&unicode).as_deref(),
            Some("e\u{301}")
        );
    }

    #[test]
    fn transcript_navigation_helpers_keep_display_column_and_word_boundaries() {
        let mut transcript = transcript_selection(&["abcd", "x", "abcdef"]);
        transcript.cursor_column = 2;
        transcript_move_rows(&mut transcript, 1);
        assert_eq!((transcript.cursor, transcript.cursor_column), (1, 1));
        assert_eq!(transcript.preferred_column, Some(2));
        transcript_move_rows(&mut transcript, 1);
        assert_eq!((transcript.cursor, transcript.cursor_column), (2, 2));
        transcript_move_rows(&mut transcript, -2);
        assert_eq!((transcript.cursor, transcript.cursor_column), (0, 2));

        let mut words = transcript_selection(&["alpha beta"]);
        transcript_move_word(&mut words, false, true);
        assert_eq!(words.cursor_column, 5);
        assert_eq!(
            transcript_selected_text(&TranscriptSelection {
                anchor: Some(TranscriptPoint { line: 0, column: 0 }),
                selection_unit: TranscriptSelectionUnit::Word,
                ..words.clone()
            })
            .as_deref(),
            Some("alpha")
        );
        transcript_move_word(&mut words, false, false);
        assert_eq!(words.cursor_column, 6);
        transcript_move_word(&mut words, true, false);
        assert_eq!(words.cursor_column, 0);
    }
}
