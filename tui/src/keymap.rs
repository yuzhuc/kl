//! Context-aware key bindings modeled after the Codex TUI dispatcher.
//!
//! Terminal events are normalized into key chords before they reach UI state.
//! Contexts override parent contexts, multi-key sequences are supported, and
//! user overrides are validated before the terminal enters raw mode.

use crossterm::event::KeyCode;
use crossterm::event::KeyEvent;
use crossterm::event::KeyModifiers;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyContext {
    Global,
    Composer,
    Editor,
    Chat,
    Popup,
    VimNormal,
    VimOperator,
    VimSearch,
    VimTextObject,
    List,
    Agents,
    History,
    Pager,
    Approval,
    Prompt,
    UserInput,
}

impl KeyContext {
    pub fn config_name(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Composer => "composer",
            Self::Editor => "editor",
            Self::Chat => "chat",
            Self::Popup => "popup",
            Self::VimNormal => "vim_normal",
            Self::VimOperator => "vim_operator",
            Self::VimSearch => "vim_search",
            Self::VimTextObject => "vim_text_object",
            Self::List => "list",
            Self::Agents => "agents",
            Self::History => "history",
            Self::Pager => "pager",
            Self::Approval => "approval",
            Self::Prompt => "prompt",
            Self::UserInput => "user_input",
        }
    }

    fn from_config_name(name: &str) -> Option<Self> {
        let normalized = name.trim().replace('-', "_").to_ascii_lowercase();
        Some(match normalized.as_str() {
            "global" => Self::Global,
            "composer" => Self::Composer,
            "editor" => Self::Editor,
            "chat" => Self::Chat,
            "popup" | "completion" => Self::Popup,
            "vim_normal" | "vim" => Self::VimNormal,
            "vim_operator" | "operator" => Self::VimOperator,
            "vim_search" | "search" => Self::VimSearch,
            "vim_text_object" | "text_object" => Self::VimTextObject,
            "list" | "select" => Self::List,
            "agents" | "agent_center" => Self::Agents,
            "history" => Self::History,
            "pager" | "transcript" => Self::Pager,
            "approval" => Self::Approval,
            "prompt" => Self::Prompt,
            "user_input" | "question" => Self::UserInput,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Quit,
    Interrupt,
    OpenTranscript,
    FindTranscript,
    SelectTranscript,
    FocusActivity,
    FocusMainComposer,
    OpenHistory,
    HistorySearchPrevious,
    HistorySearchNext,
    CopyLastResponse,
    PasteClipboard,
    ExternalEditor,
    ClearTerminal,
    ToggleVimMode,
    ToggleRawOutput,
    IncreaseReasoningEffort,
    DecreaseReasoningEffort,
    CyclePermissions,
    PreviousPermissionMode,
    NextPermissionMode,
    ToggleSide,
    OpenAgents,
    OpenPresets,
    OpenWarnings,
    ToggleShortcuts,
    Submit,
    Newline,
    Complete,
    Queue,
    Backspace,
    DeleteWordBackward,
    DeleteWordForward,
    DeleteForward,
    DeleteToLineStart,
    DeleteToLineEnd,
    KillWholeLine,
    Yank,
    MoveLeft,
    MoveRight,
    MoveWordLeft,
    MoveWordRight,
    EditQueuedPrompt,
    ReturnQueuedPrompt,
    PromptStackBack,
    SkipQuestion,
    ScrollUp,
    ScrollDown,
    Up,
    Down,
    PageUp,
    PageDown,
    HalfPageUp,
    HalfPageDown,
    Home,
    End,
    DocumentStart,
    DocumentEnd,
    Close,
    Accept,
    Previous,
    Next,
    Top,
    Bottom,
    Search,
    NextMatch,
    PreviousMatch,
    Toggle,
    Copy,
    CopyMarkdown,
    OpenFullscreen,
    OpenThread,
    Approve,
    ApprovePrefix,
    ApproveSession,
    Deny,
    Decline,
    Cancel,
    VimInsert,
    VimAppend,
    VimAppendLine,
    VimInsertStart,
    VimOpenBelow,
    VimOpenAbove,
    VimStartDelete,
    VimStartChange,
    VimStartYank,
    VimFindForward,
    VimFindBackward,
    VimTillForward,
    VimTillBackward,
    VimRepeatLastChange,
    VimReplaceChar,
    VimEnterReplace,
    VimSubstituteChar,
    VimSearchForward,
    VimSearchBackward,
    VimSearchNext,
    VimSearchPrevious,
    VimCancel,
    VimSelectInner,
    VimSelectAround,
    VimTextObjectWord,
    VimTextObjectBigWord,
    VimTextObjectParentheses,
    VimTextObjectBrackets,
    VimTextObjectBraces,
    VimTextObjectDoubleQuote,
    VimTextObjectSingleQuote,
    VimTextObjectBacktick,
    VimWordEnd,
    VimFirstNonBlank,
    VimChangeToLineEnd,
    VimPasteAfter,
    VimPasteBefore,
    Undo,
    Redo,
    DeleteLine,
    ChangeLine,
    YankLine,
    NextGroup,
    PreviousGroup,
    Resume,
    NewTask,
    NewWorktree,
    Fork,
    Rename,
    Stop,
    Archive,
    Delete,
    Hide,
    TogglePin,
    ToggleGrouping,
}

impl Action {
    pub fn config_name(self) -> &'static str {
        match self {
            Self::Quit => "quit",
            Self::Interrupt => "interrupt",
            Self::OpenTranscript => "open_transcript",
            Self::FindTranscript => "find_transcript",
            Self::SelectTranscript => "select_transcript",
            Self::FocusActivity => "focus_activity",
            Self::FocusMainComposer => "focus_main_composer",
            Self::OpenHistory => "open_history",
            Self::HistorySearchPrevious => "history_search_previous",
            Self::HistorySearchNext => "history_search_next",
            Self::CopyLastResponse => "copy_last_response",
            Self::PasteClipboard => "paste",
            Self::ExternalEditor => "open_external_editor",
            Self::ClearTerminal => "clear_terminal",
            Self::ToggleVimMode => "toggle_vim_mode",
            Self::ToggleRawOutput => "toggle_raw_output",
            Self::IncreaseReasoningEffort => "increase_reasoning_effort",
            Self::DecreaseReasoningEffort => "decrease_reasoning_effort",
            Self::CyclePermissions => "cycle_permissions",
            Self::PreviousPermissionMode => "previous_permission_mode",
            Self::NextPermissionMode => "next_permission_mode",
            Self::ToggleSide => "toggle_side_conversation",
            Self::OpenAgents => "open_agents",
            Self::OpenPresets => "open_presets",
            Self::OpenWarnings => "open_warnings",
            Self::ToggleShortcuts => "toggle_shortcuts",
            Self::Submit => "submit",
            Self::Newline => "newline",
            Self::Complete => "complete",
            Self::Queue => "queue",
            Self::Backspace => "backspace",
            Self::DeleteWordBackward => "delete_word_backward",
            Self::DeleteWordForward => "delete_word_forward",
            Self::DeleteForward => "delete_forward",
            Self::DeleteToLineStart => "delete_to_line_start",
            Self::DeleteToLineEnd => "delete_to_line_end",
            Self::KillWholeLine => "kill_whole_line",
            Self::Yank => "yank",
            Self::MoveLeft => "move_left",
            Self::MoveRight => "move_right",
            Self::MoveWordLeft => "move_word_left",
            Self::MoveWordRight => "move_word_right",
            Self::EditQueuedPrompt => "edit_queued_prompt",
            Self::ReturnQueuedPrompt => "return_queued_prompt",
            Self::PromptStackBack => "prompt_stack_back",
            Self::SkipQuestion => "skip_question",
            Self::ScrollUp => "scroll_up",
            Self::ScrollDown => "scroll_down",
            Self::Up => "up",
            Self::Down => "down",
            Self::PageUp => "page_up",
            Self::PageDown => "page_down",
            Self::HalfPageUp => "half_page_up",
            Self::HalfPageDown => "half_page_down",
            Self::Home => "home",
            Self::End => "end",
            Self::DocumentStart => "document_start",
            Self::DocumentEnd => "document_end",
            Self::Close => "close",
            Self::Accept => "accept",
            Self::Previous => "previous",
            Self::Next => "next",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Search => "search",
            Self::NextMatch => "next_match",
            Self::PreviousMatch => "previous_match",
            Self::Toggle => "toggle",
            Self::Copy => "copy",
            Self::CopyMarkdown => "copy_markdown",
            Self::OpenFullscreen => "open_fullscreen",
            Self::OpenThread => "open_thread",
            Self::Approve => "approve",
            Self::ApprovePrefix => "approve_prefix",
            Self::ApproveSession => "approve_session",
            Self::Deny => "deny",
            Self::Decline => "decline",
            Self::Cancel => "cancel",
            Self::VimInsert => "vim_insert",
            Self::VimAppend => "vim_append",
            Self::VimAppendLine => "vim_append_line",
            Self::VimInsertStart => "vim_insert_start",
            Self::VimOpenBelow => "vim_open_below",
            Self::VimOpenAbove => "vim_open_above",
            Self::VimStartDelete => "start_delete_operator",
            Self::VimStartChange => "start_change_operator",
            Self::VimStartYank => "start_yank_operator",
            Self::VimFindForward => "find_forward",
            Self::VimFindBackward => "find_backward",
            Self::VimTillForward => "till_forward",
            Self::VimTillBackward => "till_backward",
            Self::VimRepeatLastChange => "repeat_last_change",
            Self::VimReplaceChar => "replace_char",
            Self::VimEnterReplace => "enter_replace_mode",
            Self::VimSubstituteChar => "substitute_char",
            Self::VimSearchForward => "forward",
            Self::VimSearchBackward => "backward",
            Self::VimSearchNext => "next",
            Self::VimSearchPrevious => "previous",
            Self::VimCancel => "cancel_operator",
            Self::VimSelectInner => "select_inner_text_object",
            Self::VimSelectAround => "select_around_text_object",
            Self::VimTextObjectWord => "word",
            Self::VimTextObjectBigWord => "big_word",
            Self::VimTextObjectParentheses => "parentheses",
            Self::VimTextObjectBrackets => "brackets",
            Self::VimTextObjectBraces => "braces",
            Self::VimTextObjectDoubleQuote => "double_quote",
            Self::VimTextObjectSingleQuote => "single_quote",
            Self::VimTextObjectBacktick => "backtick",
            Self::VimWordEnd => "move_word_end",
            Self::VimFirstNonBlank => "move_first_non_blank",
            Self::VimChangeToLineEnd => "change_to_line_end",
            Self::VimPasteAfter => "paste_after",
            Self::VimPasteBefore => "paste_before",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::DeleteLine => "delete_line",
            Self::ChangeLine => "change_line",
            Self::YankLine => "yank_line",
            Self::NextGroup => "next_group",
            Self::PreviousGroup => "previous_group",
            Self::Resume => "resume",
            Self::NewTask => "new_task",
            Self::NewWorktree => "new_worktree",
            Self::Fork => "fork",
            Self::Rename => "rename",
            Self::Stop => "stop",
            Self::Archive => "archive",
            Self::Delete => "delete",
            Self::Hide => "hide",
            Self::TogglePin => "toggle_pin",
            Self::ToggleGrouping => "toggle_grouping",
        }
    }

    fn from_config_name(name: &str) -> Option<Self> {
        let normalized = name.trim().replace('-', "_").to_ascii_lowercase();
        Some(match normalized.as_str() {
            "quit" => Self::Quit,
            "interrupt" => Self::Interrupt,
            "open_transcript" => Self::OpenTranscript,
            "find_transcript" => Self::FindTranscript,
            "select_transcript" => Self::SelectTranscript,
            "focus_activity" => Self::FocusActivity,
            "focus_main_composer" => Self::FocusMainComposer,
            "open_history" => Self::OpenHistory,
            "history_search_previous" => Self::HistorySearchPrevious,
            "history_search_next" => Self::HistorySearchNext,
            "copy_last_response" => Self::CopyLastResponse,
            "paste" | "paste_clipboard" => Self::PasteClipboard,
            "open_external_editor" | "external_editor" => Self::ExternalEditor,
            "clear_terminal" => Self::ClearTerminal,
            "toggle_vim_mode" => Self::ToggleVimMode,
            "toggle_raw_output" => Self::ToggleRawOutput,
            "increase_reasoning_effort" => Self::IncreaseReasoningEffort,
            "decrease_reasoning_effort" => Self::DecreaseReasoningEffort,
            "cycle_permissions" | "open_permissions" => Self::CyclePermissions,
            "previous_permission_mode" => Self::PreviousPermissionMode,
            "next_permission_mode" => Self::NextPermissionMode,
            "toggle_side" | "toggle_side_conversation" => Self::ToggleSide,
            "open_agents" | "open_agent_center" => Self::OpenAgents,
            "open_presets" | "presets" => Self::OpenPresets,
            "toggle_shortcuts" | "open_help" | "help" => Self::ToggleShortcuts,
            "submit" => Self::Submit,
            "newline" | "insert_newline" => Self::Newline,
            "complete" => Self::Complete,
            "queue" | "queue_prompt" => Self::Queue,
            "backspace" | "delete_backward" => Self::Backspace,
            "delete_word_backward" | "delete_backward_word" => Self::DeleteWordBackward,
            "delete_word_forward" | "delete_forward_word" | "delete_word_right" => {
                Self::DeleteWordForward
            }
            "delete_forward" => Self::DeleteForward,
            "delete_to_line_start" | "kill_line_start" => Self::DeleteToLineStart,
            "delete_to_line_end" | "kill_line_end" => Self::DeleteToLineEnd,
            "kill_whole_line" => Self::KillWholeLine,
            "yank" => Self::Yank,
            "move_left" | "left" | "motion_left" => Self::MoveLeft,
            "move_right" | "right" | "motion_right" => Self::MoveRight,
            "move_word_left" | "word_left" | "motion_word_backward" => Self::MoveWordLeft,
            "move_word_right" | "word_right" | "motion_word_forward" => Self::MoveWordRight,
            "edit_queued_prompt" | "edit_queued_message" => Self::EditQueuedPrompt,
            "return_queued_prompt" | "return_queued_message" => Self::ReturnQueuedPrompt,
            "prompt_stack_back" | "previous_question" => Self::PromptStackBack,
            "skip_question" => Self::SkipQuestion,
            "scroll_up" => Self::ScrollUp,
            "scroll_down" => Self::ScrollDown,
            "up" | "move_up" | "motion_up" => Self::Up,
            "down" | "move_down" | "motion_down" => Self::Down,
            "page_up" => Self::PageUp,
            "page_down" => Self::PageDown,
            "half_page_up" => Self::HalfPageUp,
            "half_page_down" => Self::HalfPageDown,
            "home" | "motion_line_start" | "move_line_start" => Self::Home,
            "end" | "motion_line_end" | "move_line_end" => Self::End,
            "document_start" | "file_start" | "motion_jump_top" => Self::DocumentStart,
            "document_end" | "file_end" | "motion_jump_bottom" => Self::DocumentEnd,
            "close" => Self::Close,
            "accept" | "confirm" => Self::Accept,
            "previous" => Self::Previous,
            "next" => Self::Next,
            "top" => Self::Top,
            "bottom" => Self::Bottom,
            "search" | "find" => Self::Search,
            "next_match" => Self::NextMatch,
            "previous_match" => Self::PreviousMatch,
            "toggle" => Self::Toggle,
            "copy" => Self::Copy,
            "copy_markdown" | "mark_markdown" => Self::CopyMarkdown,
            "open_fullscreen" | "fullscreen" => Self::OpenFullscreen,
            "open_thread" | "thread" => Self::OpenThread,
            "approve" | "allow" => Self::Approve,
            "approve_prefix" | "approve_for_prefix" | "allow_prefix" => Self::ApprovePrefix,
            "approve_session" | "allow_session" => Self::ApproveSession,
            "deny" => Self::Deny,
            "vim_insert" | "insert" => Self::VimInsert,
            "vim_append" | "append" => Self::VimAppend,
            "vim_append_line" | "append_line" => Self::VimAppendLine,
            "vim_insert_start" | "insert_start" => Self::VimInsertStart,
            "vim_open_below" | "open_below" => Self::VimOpenBelow,
            "vim_open_above" | "open_above" => Self::VimOpenAbove,
            "start_delete_operator" | "delete_operator" => Self::VimStartDelete,
            "start_change_operator" | "change_operator" => Self::VimStartChange,
            "start_yank_operator" | "yank_operator" => Self::VimStartYank,
            "find_forward" | "motion_find_forward" => Self::VimFindForward,
            "find_backward" | "motion_find_backward" => Self::VimFindBackward,
            "till_forward" | "motion_till_forward" => Self::VimTillForward,
            "till_backward" | "motion_till_backward" => Self::VimTillBackward,
            "repeat_last_change" | "repeat" => Self::VimRepeatLastChange,
            "replace_char" => Self::VimReplaceChar,
            "enter_replace_mode" => Self::VimEnterReplace,
            "substitute_char" | "substitute" => Self::VimSubstituteChar,
            "vim_search_forward" => Self::VimSearchForward,
            "vim_search_backward" => Self::VimSearchBackward,
            "vim_search_next" => Self::VimSearchNext,
            "vim_search_previous" => Self::VimSearchPrevious,
            "cancel_operator" | "vim_cancel" => Self::VimCancel,
            "select_inner_text_object" => Self::VimSelectInner,
            "select_around_text_object" => Self::VimSelectAround,
            "word" => Self::VimTextObjectWord,
            "big_word" => Self::VimTextObjectBigWord,
            "parentheses" => Self::VimTextObjectParentheses,
            "brackets" => Self::VimTextObjectBrackets,
            "braces" => Self::VimTextObjectBraces,
            "double_quote" => Self::VimTextObjectDoubleQuote,
            "single_quote" => Self::VimTextObjectSingleQuote,
            "backtick" => Self::VimTextObjectBacktick,
            "move_word_end" | "motion_word_end" => Self::VimWordEnd,
            "move_first_non_blank" => Self::VimFirstNonBlank,
            "change_to_line_end" => Self::VimChangeToLineEnd,
            "paste_after" => Self::VimPasteAfter,
            "paste_before" => Self::VimPasteBefore,
            "undo" => Self::Undo,
            "redo" => Self::Redo,
            "delete_line" => Self::DeleteLine,
            "change_line" | "substitute_line" => Self::ChangeLine,
            "yank_line" => Self::YankLine,
            "next_group" => Self::NextGroup,
            "previous_group" => Self::PreviousGroup,
            "resume" => Self::Resume,
            "new_task" => Self::NewTask,
            "new_worktree" => Self::NewWorktree,
            "fork" => Self::Fork,
            "rename" => Self::Rename,
            "stop" => Self::Stop,
            "archive" => Self::Archive,
            "delete" => Self::Delete,
            "hide" => Self::Hide,
            "toggle_pin" => Self::TogglePin,
            "toggle_grouping" => Self::ToggleGrouping,
            _ => return None,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChord {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl KeyChord {
    pub fn from_event(event: &KeyEvent) -> Self {
        let mut modifiers = event.modifiers
            & (KeyModifiers::CONTROL
                | KeyModifiers::ALT
                | KeyModifiers::SHIFT
                | KeyModifiers::SUPER);
        let code = match event.code {
            KeyCode::Char(ch) if ch.is_ascii_alphabetic() => {
                if ch.is_ascii_uppercase() {
                    modifiers.insert(KeyModifiers::SHIFT);
                }
                KeyCode::Char(ch.to_ascii_lowercase())
            }
            KeyCode::Char(ch) if !ch.is_ascii_alphanumeric() => {
                modifiers.remove(KeyModifiers::SHIFT);
                KeyCode::Char(ch)
            }
            KeyCode::BackTab => {
                modifiers.remove(KeyModifiers::SHIFT);
                KeyCode::BackTab
            }
            other => other,
        };
        Self { code, modifiers }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        let value = value.trim();
        if value.is_empty() {
            return Err("empty key binding".to_owned());
        }
        let mut modifiers = KeyModifiers::NONE;
        let parts = value.split('+').collect::<Vec<_>>();
        let key = *parts.last().unwrap_or(&"");
        for modifier in parts.iter().take(parts.len().saturating_sub(1)) {
            match modifier.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers.insert(KeyModifiers::CONTROL),
                "alt" | "option" => modifiers.insert(KeyModifiers::ALT),
                "shift" => modifiers.insert(KeyModifiers::SHIFT),
                "super" | "meta" => modifiers.insert(KeyModifiers::SUPER),
                other => return Err(format!("unknown key modifier `{other}`")),
            };
        }
        let key = key.trim();
        let code = match key.to_ascii_lowercase().as_str() {
            "enter" | "return" => KeyCode::Enter,
            "esc" | "escape" => KeyCode::Esc,
            "tab" => KeyCode::Tab,
            "backtab" => KeyCode::BackTab,
            "backspace" => KeyCode::Backspace,
            "delete" | "del" => KeyCode::Delete,
            "insert" => KeyCode::Insert,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "pageup" | "page_up" => KeyCode::PageUp,
            "pagedown" | "page_down" => KeyCode::PageDown,
            "space" => KeyCode::Char(' '),
            _ if key.len() == 1 => {
                let ch = key.chars().next().unwrap_or_default();
                if ch.is_ascii_alphabetic() {
                    if ch.is_ascii_uppercase() {
                        modifiers.insert(KeyModifiers::SHIFT);
                    }
                    KeyCode::Char(ch.to_ascii_lowercase())
                } else {
                    modifiers.remove(KeyModifiers::SHIFT);
                    KeyCode::Char(ch)
                }
            }
            _ if key.len() > 1 && key.starts_with('f') => {
                let number = key[1..]
                    .parse::<u8>()
                    .map_err(|_| format!("unknown key `{key}`"))?;
                if (1..=24).contains(&number) {
                    KeyCode::F(number)
                } else {
                    return Err(format!("unknown function key `{key}`"));
                }
            }
            _ => return Err(format!("unknown key `{key}`")),
        };
        Ok(Self { code, modifiers })
    }

    fn same_as(&self, other: &Self) -> bool {
        self.code == other.code && self.modifiers == other.modifiers
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub chords: Vec<KeyChord>,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindingSpec {
    Bindings(Vec<String>),
    Unbound,
}

impl BindingSpec {
    fn strings(&self) -> &[String] {
        match self {
            Self::Bindings(values) => values,
            Self::Unbound => &[],
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawBindingSpec {
    One(String),
    Many(Vec<String>),
}

impl<'de> Deserialize<'de> for BindingSpec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawBindingSpec::deserialize(deserializer)?;
        let values = match raw {
            RawBindingSpec::One(value) => vec![value],
            RawBindingSpec::Many(values) => values,
        };
        let normalized = values
            .iter()
            .map(|value| value.trim().to_ascii_lowercase())
            .collect::<Vec<_>>();
        if normalized.is_empty()
            || normalized
                .iter()
                .all(|value| value == "none" || value == "unbound")
        {
            return Ok(Self::Unbound);
        }
        if normalized
            .iter()
            .any(|value| value == "none" || value == "unbound")
        {
            return Err(serde::de::Error::custom(
                "`none`/`unbound` must be the only value in a binding list",
            ));
        }
        Ok(Self::Bindings(values))
    }
}

#[derive(Clone, Debug)]
pub struct RuntimeKeymap {
    contexts: BTreeMap<KeyContext, Vec<Binding>>,
    overrides: BTreeMap<String, BTreeMap<String, BindingSpec>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    NoMatch,
    Prefix,
    Matched(Action),
}

impl Default for RuntimeKeymap {
    fn default() -> Self {
        Self::defaults()
    }
}

impl RuntimeKeymap {
    pub fn defaults() -> Self {
        Self::from_overrides(&BTreeMap::new()).expect("built-in keymap must be valid")
    }

    fn from_overrides(
        overrides: &BTreeMap<String, BTreeMap<String, BindingSpec>>,
    ) -> Result<Self, String> {
        let leader = match overrides
            .get("global")
            .and_then(|actions| actions.get("leader"))
        {
            Some(spec) => parse_leaders(spec)?,
            None => vec![KeyChord::parse("ctrl+x").expect("default leader must parse")],
        };
        let mut map = Self {
            contexts: BTreeMap::new(),
            overrides: overrides.clone(),
        };
        for context in [
            KeyContext::Global,
            KeyContext::Composer,
            KeyContext::Editor,
            KeyContext::Chat,
            KeyContext::Popup,
            KeyContext::VimNormal,
            KeyContext::VimOperator,
            KeyContext::VimSearch,
            KeyContext::VimTextObject,
            KeyContext::List,
            KeyContext::Agents,
            KeyContext::History,
            KeyContext::Pager,
            KeyContext::Approval,
            KeyContext::Prompt,
            KeyContext::UserInput,
        ] {
            for (action, patterns) in default_bindings(context) {
                if action_is_overridden(overrides, context, action) {
                    continue;
                }
                for pattern in patterns {
                    map.add_pattern(context, action, pattern, &leader)?;
                }
            }
        }
        for (context_name, actions) in overrides {
            let context = KeyContext::from_config_name(context_name)
                .ok_or_else(|| format!("unknown keymap context `tui.keymap.{context_name}`"))?;
            for (action_name, spec) in actions {
                let normalized = action_name.trim().replace('-', "_").to_ascii_lowercase();
                if context == KeyContext::Global && normalized == "leader" {
                    continue;
                }
                let (target_context, action) =
                    configured_target(context, &normalized).ok_or_else(|| {
                        format!("unknown keymap action `tui.keymap.{context_name}.{action_name}`")
                    })?;
                map.contexts
                    .entry(target_context)
                    .or_default()
                    .retain(|binding| binding.action != action);
                for pattern in spec.strings() {
                    map.add_pattern(target_context, action, pattern, &leader)?;
                }
            }
        }
        for (context, action, pattern) in [
            (KeyContext::Global, Action::OpenAgents, "leader a"),
            (KeyContext::Global, Action::FocusMainComposer, "leader c"),
            (KeyContext::Global, Action::SelectTranscript, "leader ["),
            (KeyContext::Chat, Action::OpenPresets, "leader p"),
        ] {
            if action_is_overridden(overrides, context, action) {
                continue;
            }
            for chords in expand_pattern(pattern, &leader).map_err(|error| {
                format!(
                    "Invalid `tui.keymap.{}.{}` = `{pattern}`: {error}",
                    context.config_name(),
                    action.config_name()
                )
            })? {
                if !map.shadows_implicit(context, &chords) {
                    map.contexts
                        .entry(context)
                        .or_default()
                        .push(Binding { chords, action });
                }
            }
        }
        map.validate()?;
        Ok(map)
    }

    pub fn with_overrides(
        &self,
        overrides: &BTreeMap<String, BTreeMap<String, BindingSpec>>,
    ) -> Result<Self, String> {
        let mut merged = self.overrides.clone();
        for (context_name, actions) in overrides {
            let target = merged.entry(context_name.clone()).or_default();
            for (action_name, spec) in actions {
                target.insert(action_name.clone(), spec.clone());
            }
        }
        Self::from_overrides(&merged)
    }

    fn add_pattern(
        &mut self,
        context: KeyContext,
        action: Action,
        pattern: &str,
        leader: &[KeyChord],
    ) -> Result<(), String> {
        for chords in expand_pattern(pattern, leader).map_err(|error| {
            format!(
                "Invalid `tui.keymap.{}.{}` = `{pattern}`: {error}",
                context.config_name(),
                action.config_name()
            )
        })? {
            self.contexts
                .entry(context)
                .or_default()
                .push(Binding { chords, action });
        }
        Ok(())
    }

    fn shadows_implicit(&self, context: KeyContext, chords: &[KeyChord]) -> bool {
        self.contexts.get(&context).is_some_and(|bindings| {
            bindings.iter().any(|binding| {
                binding.chords == chords
                    || binding.chords.starts_with(chords)
                    || chords.starts_with(&binding.chords)
            })
        })
    }
    pub fn resolve(
        &self,
        scopes: &[KeyContext],
        pending: &[KeyChord],
        key: &KeyChord,
    ) -> Resolution {
        for context in scopes {
            let Some(bindings) = self.contexts.get(context) else {
                continue;
            };
            let mut prefix = false;
            for binding in bindings {
                if binding.chords.len() <= pending.len() {
                    continue;
                }
                let prefix_matches = pending
                    .iter()
                    .zip(&binding.chords)
                    .all(|(left, right)| left.same_as(right));
                if !prefix_matches || !binding.chords[pending.len()].same_as(key) {
                    continue;
                }
                if binding.chords.len() == pending.len() + 1 {
                    return Resolution::Matched(binding.action);
                }
                prefix = true;
            }
            if prefix {
                return Resolution::Prefix;
            }
        }
        Resolution::NoMatch
    }

    pub fn hint(&self, context: KeyContext, action: Action) -> Option<String> {
        self.contexts.get(&context)?.iter().find_map(|binding| {
            (binding.action == action).then(|| {
                binding
                    .chords
                    .iter()
                    .map(chord_label)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
        })
    }

    pub fn summary(&self) -> Vec<(String, String, String)> {
        let mut rows: Vec<(KeyContext, Action, Vec<String>)> = Vec::new();
        for (context, bindings) in &self.contexts {
            for binding in bindings {
                let label = binding
                    .chords
                    .iter()
                    .map(chord_label)
                    .collect::<Vec<_>>()
                    .join(" ");
                if let Some((_, _, labels)) =
                    rows.iter_mut()
                        .find(|(candidate_context, candidate_action, _)| {
                            candidate_context == context && *candidate_action == binding.action
                        })
                {
                    labels.push(label);
                } else {
                    rows.push((*context, binding.action, vec![label]));
                }
            }
        }
        rows.into_iter()
            .map(|(context, action, labels)| {
                (
                    context.config_name().to_owned(),
                    action.config_name().to_owned(),
                    labels.join(", "),
                )
            })
            .collect()
    }

    fn validate(&self) -> Result<(), String> {
        for (context, bindings) in &self.contexts {
            for (index, left) in bindings.iter().enumerate() {
                for right in bindings.iter().take(index) {
                    if left.chords == right.chords && left.action != right.action {
                        let sequence = left
                            .chords
                            .iter()
                            .map(chord_label)
                            .collect::<Vec<_>>()
                            .join(" ");
                        return Err(format!(
                            "ambiguous `tui.keymap.{}` binding `{sequence}`: `{}` and `{}`",
                            context.config_name(),
                            left.action.config_name(),
                            right.action.config_name()
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}
fn chord_label(chord: &KeyChord) -> String {
    let mut parts = Vec::new();
    if chord.modifiers.contains(KeyModifiers::CONTROL) {
        parts.push("ctrl".to_owned());
    }
    if chord.modifiers.contains(KeyModifiers::ALT) {
        parts.push("alt".to_owned());
    }
    if chord.modifiers.contains(KeyModifiers::SHIFT) {
        parts.push("shift".to_owned());
    }
    if chord.modifiers.contains(KeyModifiers::SUPER) {
        parts.push("super".to_owned());
    }
    parts.push(match chord.code {
        KeyCode::Char(' ') => "space".to_owned(),
        KeyCode::Char(ch) => ch.to_string(),
        KeyCode::Enter => "enter".to_owned(),
        KeyCode::Esc => "esc".to_owned(),
        KeyCode::Tab => "tab".to_owned(),
        KeyCode::BackTab => "backtab".to_owned(),
        KeyCode::Backspace => "backspace".to_owned(),
        KeyCode::Delete => "delete".to_owned(),
        KeyCode::Up => "up".to_owned(),
        KeyCode::Down => "down".to_owned(),
        KeyCode::Left => "left".to_owned(),
        KeyCode::Right => "right".to_owned(),
        KeyCode::Home => "home".to_owned(),
        KeyCode::End => "end".to_owned(),
        KeyCode::PageUp => "pageup".to_owned(),
        KeyCode::PageDown => "pagedown".to_owned(),
        KeyCode::F(number) => format!("f{number}"),
        other => format!("{other:?}").to_ascii_lowercase(),
    });
    parts.join("+")
}

fn configured_action(context: KeyContext, normalized: &str) -> Option<Action> {
    if matches!(context, KeyContext::VimOperator | KeyContext::VimTextObject)
        && normalized == "cancel"
    {
        return Some(Action::VimCancel);
    }
    if normalized == "decline" {
        return (context == KeyContext::Approval).then_some(Action::Decline);
    }
    if normalized == "cancel" {
        return Some(if context == KeyContext::Approval {
            Action::Cancel
        } else {
            Action::Close
        });
    }
    if context == KeyContext::VimSearch
        && matches!(normalized, "forward" | "backward" | "next" | "previous")
    {
        return Some(match normalized {
            "forward" => Action::VimSearchForward,
            "backward" => Action::VimSearchBackward,
            "next" => Action::VimSearchNext,
            _ => Action::VimSearchPrevious,
        });
    }
    Action::from_config_name(normalized)
}

fn configured_target(context: KeyContext, normalized: &str) -> Option<(KeyContext, Action)> {
    if context == KeyContext::Chat && normalized == "interrupt_turn" {
        return Some((KeyContext::Chat, Action::Close));
    }
    if matches!(normalized, "scroll_up" | "scroll_down") {
        return match context {
            KeyContext::Chat => {
                Action::from_config_name(normalized).map(|action| (KeyContext::Chat, action))
            }
            KeyContext::Pager => Some((
                KeyContext::Pager,
                if normalized == "scroll_up" {
                    Action::Up
                } else {
                    Action::Down
                },
            )),
            _ => None,
        };
    }
    if matches!(normalized, "half_page_up" | "half_page_down") {
        return (context == KeyContext::Pager)
            .then(|| Action::from_config_name(normalized))
            .flatten()
            .map(|action| (KeyContext::Pager, action));
    }
    if matches!(normalized, "jump_top" | "jump_bottom") {
        return (context == KeyContext::Pager).then_some((
            KeyContext::Pager,
            if normalized == "jump_top" {
                Action::Top
            } else {
                Action::Bottom
            },
        ));
    }
    if normalized == "close_transcript" {
        return (context == KeyContext::Pager).then_some((KeyContext::Pager, Action::Close));
    }
    if normalized == "focus_main_composer" {
        return (context == KeyContext::Global)
            .then_some((KeyContext::Global, Action::FocusMainComposer));
    }
    if context == KeyContext::Chat
        && matches!(
            normalized,
            "submit"
                | "queue"
                | "queue_prompt"
                | "toggle_shortcuts"
                | "open_help"
                | "help"
                | "history_search_previous"
                | "history_search_next"
                | "undo"
                | "redo"
        )
    {
        return configured_action(KeyContext::Composer, normalized)
            .map(|action| (KeyContext::Composer, action));
    }
    if context == KeyContext::Composer
        && matches!(
            normalized,
            "insert_newline"
                | "newline"
                | "delete_backward"
                | "backspace"
                | "delete_backward_word"
                | "delete_word_backward"
                | "delete_forward_word"
                | "delete_word_forward"
                | "delete_word_right"
                | "delete_forward"
                | "kill_line_start"
                | "delete_to_line_start"
                | "kill_line_end"
                | "delete_to_line_end"
                | "kill_whole_line"
                | "yank"
                | "move_left"
                | "move_right"
                | "move_up"
                | "move_down"
                | "move_word_left"
                | "move_word_right"
                | "move_line_start"
                | "move_line_end"
                | "home"
                | "end"
                | "up"
                | "down"
        )
    {
        return configured_action(KeyContext::Editor, normalized)
            .map(|action| (KeyContext::Editor, action));
    }
    configured_action(context, normalized).map(|action| (context, action))
}

fn action_is_overridden(
    overrides: &BTreeMap<String, BTreeMap<String, BindingSpec>>,
    context: KeyContext,
    action: Action,
) -> bool {
    overrides.iter().any(|(context_name, actions)| {
        let Some(config_context) = KeyContext::from_config_name(context_name) else {
            return false;
        };
        actions.keys().any(|name| {
            let normalized = name.trim().replace('-', "_").to_ascii_lowercase();
            configured_target(config_context, &normalized) == Some((context, action))
        })
    })
}

fn expand_pattern(pattern: &str, leaders: &[KeyChord]) -> Result<Vec<Vec<KeyChord>>, String> {
    let tokens = pattern.split_whitespace().collect::<Vec<_>>();
    if tokens.is_empty() {
        return Err("empty key binding".to_owned());
    }
    if tokens[0] != "leader" {
        if tokens.iter().any(|token| *token == "leader") {
            return Err("`leader` must be the first key of a chord".to_owned());
        }
        return tokens
            .into_iter()
            .map(KeyChord::parse)
            .collect::<Result<Vec<_>, _>>()
            .map(|chords| vec![chords]);
    }
    if tokens.len() == 1 {
        return Err("`leader` must be followed by a key".to_owned());
    }
    let suffix = tokens[1..]
        .iter()
        .map(|token| KeyChord::parse(token))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(leaders
        .iter()
        .map(|leader| {
            let mut chords = Vec::with_capacity(suffix.len() + 1);
            chords.push(leader.clone());
            chords.extend(suffix.iter().cloned());
            chords
        })
        .collect())
}

fn parse_leaders(spec: &BindingSpec) -> Result<Vec<KeyChord>, String> {
    let mut leaders = Vec::new();
    for value in spec.strings() {
        let tokens = value.split_whitespace().collect::<Vec<_>>();
        if tokens.len() != 1 {
            return Err(format!(
                "Invalid `tui.keymap.global.leader` = `{value}`: use a single prefix key."
            ));
        }
        let chord = KeyChord::parse(tokens[0])
            .map_err(|error| format!("Invalid `tui.keymap.global.leader` = `{value}`: {error}"))?;
        let has_shortcut_modifier = chord.modifiers.contains(KeyModifiers::CONTROL)
            || chord.modifiers.contains(KeyModifiers::ALT)
            || chord.modifiers.contains(KeyModifiers::SUPER);
        let altgr = chord.modifiers.contains(KeyModifiers::CONTROL)
            && chord.modifiers.contains(KeyModifiers::ALT);
        if matches!(chord.code, KeyCode::Char(_)) && (!has_shortcut_modifier || altgr) {
            return Err(format!(
                "Invalid `tui.keymap.global.leader` = `{}`: use ctrl, alt, super, or a non-character key so ordinary text input is not intercepted.",
                chord_label(&chord)
            ));
        }
        #[cfg(unix)]
        if chord.code == KeyCode::Char('z') && chord.modifiers == KeyModifiers::CONTROL {
            return Err(
                "Invalid `tui.keymap.global.leader` = `ctrl+z`: ctrl-z is reserved for suspending the terminal on Unix."
                    .to_owned(),
            );
        }
        if !leaders
            .iter()
            .any(|existing: &KeyChord| existing.same_as(&chord))
        {
            leaders.push(chord);
        }
    }
    Ok(leaders)
}

type DefaultBindings = Vec<(Action, &'static [&'static str])>;

fn default_bindings(context: KeyContext) -> DefaultBindings {
    match context {
        KeyContext::Global => global_bindings(),
        KeyContext::Composer => composer_bindings(),
        KeyContext::Editor => editor_bindings(),
        KeyContext::Chat => chat_bindings(),
        KeyContext::Popup => popup_bindings(),
        KeyContext::VimNormal => vim_bindings(),
        KeyContext::VimOperator => vim_operator_bindings(),
        KeyContext::VimSearch => vim_search_bindings(),
        KeyContext::VimTextObject => vim_text_object_bindings(),
        KeyContext::List => list_bindings(),
        KeyContext::Agents => agents_bindings(),
        KeyContext::History => history_bindings(),
        KeyContext::Pager => pager_bindings(),
        KeyContext::Approval => approval_bindings(),
        KeyContext::Prompt => prompt_bindings(),
        KeyContext::UserInput => user_input_bindings(),
    }
}

fn global_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (Interrupt, &["ctrl+c"]),
        (Quit, &["ctrl+d"]),
        (ToggleSide, &["ctrl+/", "ctrl+7"]),
        (OpenTranscript, &["ctrl+t"]),
        (FindTranscript, &["f3"]),
        (SelectTranscript, &["ctrl+space"]),
        (FocusActivity, &["f4"]),
        (OpenWarnings, &["f2"]),
        (CopyLastResponse, &["ctrl+o"]),
        (PasteClipboard, &["ctrl+v"]),
        (ExternalEditor, &["ctrl+g"]),
        (ClearTerminal, &["ctrl+l"]),
        (ToggleRawOutput, &["alt+r"]),
    ]
}

fn composer_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (Submit, &["enter"]),
        (HistorySearchPrevious, &["ctrl+r"]),
        (HistorySearchNext, &["ctrl+s"]),
        (Queue, &["tab"]),
        (CyclePermissions, &["backtab", "shift+tab"]),
        (Close, &["esc"]),
        (EditQueuedPrompt, &["shift+left", "alt+up"]),
        (ReturnQueuedPrompt, &["shift+right", "alt+down"]),
        (PageUp, &["pageup"]),
        (PageDown, &["pagedown"]),
        (Undo, &["ctrl+z", "alt+z", "f7"]),
        (Redo, &["ctrl+shift+z", "shift+f7"]),
        (ToggleShortcuts, &["?"]),
    ]
}

fn editor_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (
            Newline,
            &["ctrl+j", "ctrl+m", "enter", "shift+enter", "alt+enter"],
        ),
        (MoveLeft, &["left", "ctrl+b"]),
        (MoveRight, &["right", "ctrl+f"]),
        (Up, &["up", "ctrl+p"]),
        (Down, &["down", "ctrl+n"]),
        (MoveWordLeft, &["alt+b", "alt+left", "ctrl+left"]),
        (MoveWordRight, &["alt+f", "alt+right", "ctrl+right"]),
        (Home, &["home", "ctrl+a", "super+left"]),
        (End, &["end", "ctrl+e", "super+right"]),
        (Backspace, &["backspace", "shift+backspace", "ctrl+h"]),
        (DeleteForward, &["delete", "shift+delete", "ctrl+d"]),
        (
            DeleteWordBackward,
            &[
                "alt+backspace",
                "ctrl+backspace",
                "ctrl+shift+backspace",
                "ctrl+w",
                "ctrl+alt+h",
            ],
        ),
        (
            DeleteWordForward,
            &["alt+delete", "ctrl+delete", "ctrl+shift+delete", "alt+d"],
        ),
        (DeleteToLineStart, &["ctrl+u", "super+backspace"]),
        (KillWholeLine, &[]),
        (DeleteToLineEnd, &["ctrl+k"]),
        (Yank, &["ctrl+y"]),
    ]
}

fn chat_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (DecreaseReasoningEffort, &["alt+,", "shift+down"]),
        (IncreaseReasoningEffort, &["alt+.", "shift+up"]),
        (SkipQuestion, &["ctrl+]"]),
        (EditQueuedPrompt, &["shift+left", "alt+up"]),
        (PromptStackBack, &["shift+right", "alt+down"]),
    ]
}

fn popup_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (Up, &["up"]),
        (Down, &["down"]),
        (Accept, &["enter", "tab"]),
        (Close, &["esc"]),
    ]
}

fn vim_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (VimInsert, &["i"]),
        (VimAppend, &["a"]),
        (VimAppendLine, &["A"]),
        (VimInsertStart, &["I"]),
        (VimOpenBelow, &["o"]),
        (VimOpenAbove, &["O"]),
        (MoveLeft, &["h", "left"]),
        (MoveRight, &["l", "right"]),
        (Up, &["k", "up"]),
        (Down, &["j", "down"]),
        (MoveWordRight, &["w"]),
        (MoveWordLeft, &["b"]),
        (VimWordEnd, &["e"]),
        (Home, &["0"]),
        (VimFirstNonBlank, &["^"]),
        (End, &["$"]),
        (DocumentStart, &["g g"]),
        (DocumentEnd, &["G"]),
        (DeleteForward, &["x"]),
        (Backspace, &["X"]),
        (VimRepeatLastChange, &["."]),
        (VimReplaceChar, &["r"]),
        (VimEnterReplace, &["R"]),
        (VimSubstituteChar, &["s"]),
        (ChangeLine, &["S"]),
        (DeleteToLineEnd, &["D"]),
        (VimChangeToLineEnd, &["C"]),
        (YankLine, &["Y"]),
        (VimPasteAfter, &["p"]),
        (VimPasteBefore, &["P"]),
        (Undo, &["u"]),
        (Redo, &["ctrl+r"]),
        (VimStartDelete, &["d"]),
        (VimStartChange, &["c"]),
        (VimStartYank, &["y"]),
        (VimFindForward, &["f"]),
        (VimFindBackward, &["F"]),
        (VimTillForward, &["t"]),
        (VimTillBackward, &["T"]),
        (VimCancel, &["esc"]),
    ]
}

fn vim_operator_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (DeleteLine, &["d"]),
        (ChangeLine, &["c"]),
        (YankLine, &["y"]),
        (MoveLeft, &["h", "left"]),
        (MoveRight, &["l", "right"]),
        (Up, &["k", "up"]),
        (Down, &["j", "down"]),
        (MoveWordRight, &["w"]),
        (MoveWordLeft, &["b"]),
        (VimWordEnd, &["e"]),
        (Home, &["0"]),
        (VimFirstNonBlank, &["^"]),
        (End, &["$"]),
        (DocumentStart, &["g g"]),
        (DocumentEnd, &["G"]),
        (VimSelectInner, &["i"]),
        (VimSelectAround, &["a"]),
        (VimFindForward, &["f"]),
        (VimFindBackward, &["F"]),
        (VimTillForward, &["t"]),
        (VimTillBackward, &["T"]),
        (VimCancel, &["esc"]),
    ]
}

fn vim_search_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (VimSearchForward, &["/"]),
        (VimSearchBackward, &["?"]),
        (VimSearchNext, &["n"]),
        (VimSearchPrevious, &["N"]),
        (VimCancel, &["esc"]),
    ]
}

fn vim_text_object_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (VimTextObjectWord, &["w"]),
        (VimTextObjectBigWord, &["W"]),
        (VimTextObjectParentheses, &["(", ")"]),
        (VimTextObjectBrackets, &["[", "]"]),
        (VimTextObjectBraces, &["{", "}"]),
        (VimTextObjectDoubleQuote, &["\""]),
        (VimTextObjectSingleQuote, &["'"]),
        (VimTextObjectBacktick, &["`"]),
        (VimCancel, &["esc"]),
    ]
}
fn list_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (Up, &["up", "k"]),
        (Down, &["down", "j", "ctrl+n"]),
        (MoveLeft, &["left"]),
        (MoveRight, &["right"]),
        (PageUp, &["pageup", "ctrl+b", "ctrl+u"]),
        (PageDown, &["pagedown", "ctrl+f", "ctrl+d"]),
        (Top, &["g g"]),
        (Bottom, &["G"]),
        (Accept, &["enter"]),
        (Close, &["esc", "q"]),
        (Search, &["/"]),
        (Toggle, &["space"]),
    ]
}

fn agents_bindings() -> DefaultBindings {
    use Action::*;
    let mut bindings = list_bindings();
    bindings.extend([
        (NextGroup, &["shift+down", "shift+j"][..]),
        (PreviousGroup, &["shift+up", "shift+k"][..]),
        (Resume, &["o"][..]),
        (Search, &["f3"][..]),
        (NewTask, &["n"][..]),
        (NewWorktree, &["w"][..]),
        (Fork, &["f"][..]),
        (Rename, &["r"][..]),
        (Stop, &["x"][..]),
        (Archive, &["a"][..]),
        (Delete, &["backspace", "delete"][..]),
        (Hide, &["h"][..]),
        (TogglePin, &["p"][..]),
        (ToggleGrouping, &["ctrl+g"][..]),
    ]);
    bindings
}

fn history_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (Up, &["up", "ctrl+r"]),
        (Down, &["down", "ctrl+s"]),
        (Accept, &["enter"]),
        (Close, &["esc"]),
        (Backspace, &["backspace"]),
    ]
}

fn pager_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (Up, &["up", "k"]),
        (Down, &["down", "j"]),
        (PageUp, &["pageup", "ctrl+b"]),
        (PageDown, &["pagedown", "ctrl+f"]),
        (HalfPageUp, &["ctrl+u"]),
        (HalfPageDown, &["ctrl+d"]),
        (Top, &["g g", "home"]),
        (Bottom, &["G", "end"]),
        (Toggle, &["v"]),
        (Copy, &["y"]),
        (CopyMarkdown, &["m"]),
        (Search, &["/"]),
        (NextMatch, &["n"]),
        (PreviousMatch, &["N"]),
        (Accept, &["enter"]),
        (Close, &["esc", "q"]),
    ]
}

fn approval_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (OpenFullscreen, &["ctrl+a", "ctrl+shift+a"]),
        (OpenThread, &["o"]),
        (Previous, &["left", "up", "backtab"]),
        (Next, &["right", "down", "tab"]),
        (PageUp, &["pageup"]),
        (PageDown, &["pagedown"]),
        (Accept, &["enter"]),
        (Close, &["esc"]),
        (Approve, &["y"]),
        (ApprovePrefix, &["p"]),
        (ApproveSession, &["a", "s"]),
        (Deny, &["d"]),
        (Decline, &["n"]),
        (Cancel, &["c"]),
    ]
}

fn prompt_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (Accept, &["enter"]),
        (Close, &["esc"]),
        (Backspace, &["backspace"]),
        (Up, &["up"]),
        (Down, &["down"]),
        (Next, &["tab"]),
        (Previous, &["backtab"]),
    ]
}

fn user_input_bindings() -> DefaultBindings {
    use Action::*;
    vec![
        (Accept, &["enter"]),
        (Close, &["esc"]),
        (Backspace, &["backspace"]),
        (Up, &["up"]),
        (Down, &["down"]),
        (Next, &["tab"]),
        (Toggle, &["space"]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;

    fn chord(value: &str) -> KeyChord {
        KeyChord::parse(value).unwrap()
    }

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyChord {
        KeyChord::from_event(&KeyEvent::new_with_kind(
            code,
            modifiers,
            KeyEventKind::Press,
        ))
    }

    #[test]
    fn context_scopes_override_parent_bindings() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Popup, KeyContext::Composer, KeyContext::Global];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("tab")),
            Resolution::Matched(Action::Accept)
        );
        let scopes = [KeyContext::Composer, KeyContext::Global];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("tab")),
            Resolution::Matched(Action::Queue)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+t")),
            Resolution::Matched(Action::OpenTranscript)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("f3")),
            Resolution::Matched(Action::FindTranscript)
        );
    }

    #[test]
    fn history_supports_incremental_search_navigation() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::History, KeyContext::Global];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+r")),
            Resolution::Matched(Action::Up)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+s")),
            Resolution::Matched(Action::Down)
        );
    }

    #[test]
    fn summary_lists_resolved_bindings() {
        let rows = RuntimeKeymap::defaults().summary();
        assert!(rows.iter().any(|(context, action, bindings)| {
            context == "global" && action == "find_transcript" && bindings == "f3"
        }));
        assert!(rows.iter().any(|(context, action, bindings)| {
            context == "pager" && action == "half_page_up" && bindings.contains("ctrl+u")
        }));
    }

    #[test]
    fn global_clear_terminal_and_toggle_vim_mode_are_configurable() {
        let map = RuntimeKeymap::defaults();
        let composer = [KeyContext::Composer, KeyContext::Chat, KeyContext::Global];
        assert_eq!(
            map.resolve(&composer, &[], &chord("ctrl+l")),
            Resolution::Matched(Action::ClearTerminal)
        );

        let mut overrides = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "toggle_vim_mode".to_owned(),
            BindingSpec::Bindings(vec!["f6".to_owned()]),
        );
        overrides.insert("global".to_owned(), global);
        let map = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        assert_eq!(
            map.resolve(&composer, &[], &chord("f6")),
            Resolution::Matched(Action::ToggleVimMode)
        );

        assert_eq!(
            map.resolve(&composer, &[], &chord("alt+r")),
            Resolution::Matched(Action::ToggleRawOutput)
        );
        for (binding, action) in [
            ("alt+,", Action::DecreaseReasoningEffort),
            ("shift+down", Action::DecreaseReasoningEffort),
            ("alt+.", Action::IncreaseReasoningEffort),
            ("shift+up", Action::IncreaseReasoningEffort),
        ] {
            assert_eq!(
                map.resolve(&composer, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }
    }

    #[test]
    fn transcript_selection_and_shortcut_toggle_are_configurable() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Composer, KeyContext::Global];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+space")),
            Resolution::Matched(Action::SelectTranscript)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("f4")),
            Resolution::Matched(Action::FocusActivity)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("?")),
            Resolution::Matched(Action::ToggleShortcuts)
        );

        let mut overrides = BTreeMap::new();
        let mut composer = BTreeMap::new();
        composer.insert(
            "toggle_shortcuts".to_owned(),
            BindingSpec::Bindings(vec!["f6".to_owned()]),
        );
        overrides.insert("composer".to_owned(), composer);
        let mut global = BTreeMap::new();
        global.insert(
            "select_transcript".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        overrides.insert("global".to_owned(), global);
        let map = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        assert_eq!(
            map.resolve(&scopes, &[], &chord("f6")),
            Resolution::Matched(Action::ToggleShortcuts)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("f12")),
            Resolution::Matched(Action::SelectTranscript)
        );
    }

    #[test]
    fn shared_leader_defaults_remap_and_yield_like_codex() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Composer, KeyContext::Global];
        let leader = chord("ctrl+x");
        assert_eq!(map.resolve(&scopes, &[], &leader), Resolution::Prefix);
        assert_eq!(
            map.resolve(&scopes, std::slice::from_ref(&leader), &chord("a")),
            Resolution::Matched(Action::OpenAgents)
        );
        assert_eq!(
            map.resolve(&scopes, std::slice::from_ref(&leader), &chord("c")),
            Resolution::Matched(Action::FocusMainComposer)
        );
        assert_eq!(
            map.resolve(&scopes, std::slice::from_ref(&leader), &chord("[")),
            Resolution::Matched(Action::SelectTranscript)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("f2")),
            Resolution::Matched(Action::OpenWarnings)
        );

        let mut overrides = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "leader".to_owned(),
            BindingSpec::Bindings(vec!["f6".to_owned()]),
        );
        overrides.insert("global".to_owned(), global);
        let custom = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        assert_eq!(custom.resolve(&scopes, &[], &leader), Resolution::NoMatch);
        let custom_leader = chord("f6");
        assert_eq!(
            custom.resolve(&scopes, &[], &custom_leader),
            Resolution::Prefix
        );
        assert_eq!(
            custom.resolve(&scopes, std::slice::from_ref(&custom_leader), &chord("a")),
            Resolution::Matched(Action::OpenAgents)
        );
        assert_eq!(
            custom.resolve(&scopes, std::slice::from_ref(&custom_leader), &chord("c")),
            Resolution::Matched(Action::FocusMainComposer)
        );
        assert_eq!(
            custom.resolve(&scopes, std::slice::from_ref(&custom_leader), &chord("[")),
            Resolution::Matched(Action::SelectTranscript)
        );
    }

    #[test]
    fn explicit_leader_bindings_replace_implicit_defaults_and_validate_conflicts() {
        let mut overrides = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "open_agents".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        overrides.insert("global".to_owned(), global);
        let remapped = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        let scopes = [KeyContext::Global];
        assert_eq!(
            remapped.resolve(&scopes, &[chord("ctrl+x")], &chord("a")),
            Resolution::NoMatch
        );
        assert_eq!(
            remapped.resolve(&scopes, &[], &chord("f12")),
            Resolution::Matched(Action::OpenAgents)
        );

        let mut alias = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "open_agent_center".to_owned(),
            BindingSpec::Bindings(vec!["f11".to_owned()]),
        );
        alias.insert("global".to_owned(), global);
        let remapped = RuntimeKeymap::defaults().with_overrides(&alias).unwrap();
        assert_eq!(
            remapped.resolve(&scopes, &[chord("ctrl+x")], &chord("a")),
            Resolution::NoMatch
        );
        assert_eq!(
            remapped.resolve(&scopes, &[], &chord("f11")),
            Resolution::Matched(Action::OpenAgents)
        );

        let mut claim = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "open_transcript".to_owned(),
            BindingSpec::Bindings(vec!["leader [".to_owned()]),
        );
        claim.insert("global".to_owned(), global);
        let claimed = RuntimeKeymap::defaults().with_overrides(&claim).unwrap();
        assert_eq!(
            claimed.resolve(&scopes, &[chord("ctrl+x")], &chord("[")),
            Resolution::Matched(Action::OpenTranscript)
        );

        let mut conflict = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "open_transcript".to_owned(),
            BindingSpec::Bindings(vec!["leader [".to_owned()]),
        );
        global.insert(
            "select_transcript".to_owned(),
            BindingSpec::Bindings(vec!["leader [".to_owned()]),
        );
        conflict.insert("global".to_owned(), global);
        let error = RuntimeKeymap::defaults()
            .with_overrides(&conflict)
            .unwrap_err();
        assert!(error.contains("open_transcript") && error.contains("select_transcript"));

        let mut warnings = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "open_warnings".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        warnings.insert("global".to_owned(), global);
        let error = RuntimeKeymap::defaults()
            .with_overrides(&warnings)
            .unwrap_err();
        assert!(error.contains("unknown keymap action") && error.contains("open_warnings"));
    }

    #[test]
    fn leader_validation_rejects_unsafe_and_chord_prefixes() {
        for (value, expected) in [
            ("x", "ordinary text input"),
            ("ctrl+alt+x", "ordinary text input"),
            ("ctrl+x a", "single prefix key"),
        ] {
            let mut overrides = BTreeMap::new();
            let mut global = BTreeMap::new();
            global.insert(
                "leader".to_owned(),
                BindingSpec::Bindings(vec![value.to_owned()]),
            );
            overrides.insert("global".to_owned(), global);
            let error = RuntimeKeymap::defaults()
                .with_overrides(&overrides)
                .unwrap_err();
            assert!(error.contains(expected), "{value}: {error}");
        }
    }

    #[test]
    fn list_horizontal_moves_are_configurable() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::List, KeyContext::Global];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("left")),
            Resolution::Matched(Action::MoveLeft)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("right")),
            Resolution::Matched(Action::MoveRight)
        );

        let mut overrides = BTreeMap::new();
        let mut list = BTreeMap::new();
        list.insert(
            "move_left".to_owned(),
            BindingSpec::Bindings(vec!["h".to_owned()]),
        );
        overrides.insert("list".to_owned(), list);
        let map = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        assert_eq!(
            map.resolve(&scopes, &[], &chord("h")),
            Resolution::Matched(Action::MoveLeft)
        );
    }

    #[test]
    fn user_input_question_stack_navigation_matches_codex() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::UserInput, KeyContext::Chat, KeyContext::Global];
        for binding in ["shift+right", "alt+down"] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(Action::PromptStackBack),
                "{binding}"
            );
        }
        for binding in ["shift+left", "alt+up"] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(Action::EditQueuedPrompt),
                "{binding}"
            );
        }
    }

    #[test]
    fn composer_and_pager_expose_inline_history_and_markdown_copy_bindings() {
        let map = RuntimeKeymap::defaults();
        let composer = [KeyContext::Composer, KeyContext::Global];
        assert_eq!(
            map.resolve(&composer, &[], &chord("ctrl+r")),
            Resolution::Matched(Action::HistorySearchPrevious)
        );
        assert_eq!(
            map.resolve(&composer, &[], &chord("ctrl+s")),
            Resolution::Matched(Action::HistorySearchNext)
        );
        let pager = [KeyContext::Pager, KeyContext::Global];
        assert_eq!(
            map.resolve(&pager, &[], &chord("m")),
            Resolution::Matched(Action::CopyMarkdown)
        );
    }

    #[test]
    fn agent_center_context_exposes_codex_actions_and_remaps_them() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Agents, KeyContext::Global];
        for (binding, action) in [
            ("shift+down", Action::NextGroup),
            ("shift+up", Action::PreviousGroup),
            ("o", Action::Resume),
            ("f3", Action::Search),
            ("n", Action::NewTask),
            ("w", Action::NewWorktree),
            ("f", Action::Fork),
            ("r", Action::Rename),
            ("x", Action::Stop),
            ("a", Action::Archive),
            ("backspace", Action::Delete),
            ("h", Action::Hide),
            ("p", Action::TogglePin),
            ("ctrl+g", Action::ToggleGrouping),
        ] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }

        let mut overrides = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "open_agents".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        overrides.insert("global".to_owned(), global);
        let mut agents = BTreeMap::new();
        agents.insert(
            "new_task".to_owned(),
            BindingSpec::Bindings(vec!["f7".to_owned()]),
        );
        overrides.insert("agents".to_owned(), agents);
        let remapped = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        assert_eq!(
            remapped.resolve(
                &[KeyContext::Composer, KeyContext::Global],
                &[],
                &chord("f12")
            ),
            Resolution::Matched(Action::OpenAgents)
        );
        assert_eq!(
            remapped.resolve(&scopes, &[], &chord("f7")),
            Resolution::Matched(Action::NewTask)
        );
    }

    #[test]
    fn pager_supports_codex_half_page_aliases() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Pager, KeyContext::Global];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+u")),
            Resolution::Matched(Action::HalfPageUp)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+d")),
            Resolution::Matched(Action::HalfPageDown)
        );
    }

    #[test]
    fn multi_key_bindings_resolve_as_chords() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::VimNormal, KeyContext::Global];
        assert_eq!(map.resolve(&scopes, &[], &chord("g")), Resolution::Prefix);
        assert_eq!(
            map.resolve(&scopes, &[chord("g")], &chord("g")),
            Resolution::Matched(Action::DocumentStart)
        );
    }

    #[test]
    fn vim_operator_and_text_object_contexts_accept_codex_names() {
        let map = RuntimeKeymap::defaults();
        let normal = [KeyContext::VimNormal, KeyContext::Global];
        assert_eq!(
            map.resolve(&normal, &[], &chord("d")),
            Resolution::Matched(Action::VimStartDelete)
        );
        assert_eq!(
            map.resolve(&normal, &[], &chord("f")),
            Resolution::Matched(Action::VimFindForward)
        );
        assert_eq!(
            map.resolve(&normal, &[], &chord("F")),
            Resolution::Matched(Action::VimFindBackward)
        );
        assert_eq!(
            map.resolve(&normal, &[], &chord("t")),
            Resolution::Matched(Action::VimTillForward)
        );
        assert_eq!(
            map.resolve(&normal, &[], &chord("T")),
            Resolution::Matched(Action::VimTillBackward)
        );
        assert_eq!(
            map.resolve(&normal, &[], &chord("r")),
            Resolution::Matched(Action::VimReplaceChar)
        );
        assert_eq!(
            map.resolve(&normal, &[], &chord("R")),
            Resolution::Matched(Action::VimEnterReplace)
        );
        assert_eq!(
            map.resolve(&normal, &[], &chord("s")),
            Resolution::Matched(Action::VimSubstituteChar)
        );
        assert_eq!(
            map.resolve(&normal, &[], &chord("S")),
            Resolution::Matched(Action::ChangeLine)
        );
        let operator = [KeyContext::VimOperator, KeyContext::Global];
        assert_eq!(
            map.resolve(&operator, &[], &chord("w")),
            Resolution::Matched(Action::MoveWordRight)
        );
        assert_eq!(
            map.resolve(&operator, &[], &chord("i")),
            Resolution::Matched(Action::VimSelectInner)
        );
        let object = [KeyContext::VimTextObject, KeyContext::Global];
        assert_eq!(
            map.resolve(&object, &[], &chord("w")),
            Resolution::Matched(Action::VimTextObjectWord)
        );
        assert_eq!(
            map.resolve(&operator, &[], &chord("f")),
            Resolution::Matched(Action::VimFindForward)
        );

        let mut overrides = BTreeMap::new();
        let mut vim_operator = BTreeMap::new();
        vim_operator.insert(
            "cancel".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        vim_operator.insert(
            "motion_left".to_owned(),
            BindingSpec::Bindings(vec!["f11".to_owned()]),
        );
        overrides.insert("vim_operator".to_owned(), vim_operator);
        let remapped = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        assert_eq!(
            remapped.resolve(&operator, &[], &chord("f12")),
            Resolution::Matched(Action::VimCancel)
        );
        assert_eq!(
            remapped.resolve(&operator, &[], &chord("f11")),
            Resolution::Matched(Action::MoveLeft)
        );
    }

    #[test]
    fn vim_replace_commands_accept_codex_binding_names() {
        let mut vim_normal = BTreeMap::new();
        vim_normal.insert(
            "repeat_last_change".to_owned(),
            BindingSpec::Bindings(vec!["f8".to_owned()]),
        );
        vim_normal.insert(
            "replace_char".to_owned(),
            BindingSpec::Bindings(vec!["f9".to_owned()]),
        );
        vim_normal.insert(
            "enter_replace_mode".to_owned(),
            BindingSpec::Bindings(vec!["f10".to_owned()]),
        );
        vim_normal.insert(
            "substitute_char".to_owned(),
            BindingSpec::Bindings(vec!["f11".to_owned()]),
        );
        vim_normal.insert(
            "substitute_line".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        let mut overrides = BTreeMap::new();
        overrides.insert("vim_normal".to_owned(), vim_normal);
        let map = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        let scopes = [KeyContext::VimNormal, KeyContext::Global];
        for (key, expected) in [
            ("f8", Action::VimRepeatLastChange),
            ("f9", Action::VimReplaceChar),
            ("f10", Action::VimEnterReplace),
            ("f11", Action::VimSubstituteChar),
            ("f12", Action::ChangeLine),
        ] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(key)),
                Resolution::Matched(expected),
                "{key}"
            );
        }
        assert_eq!(
            RuntimeKeymap::defaults().resolve(&scopes, &[], &chord(".")),
            Resolution::Matched(Action::VimRepeatLastChange)
        );
    }

    #[test]
    fn vim_search_context_uses_codex_action_names() {
        let mut vim_search = BTreeMap::new();
        vim_search.insert(
            "forward".to_owned(),
            BindingSpec::Bindings(vec!["f9".to_owned()]),
        );
        vim_search.insert(
            "backward".to_owned(),
            BindingSpec::Bindings(vec!["f10".to_owned()]),
        );
        vim_search.insert(
            "next".to_owned(),
            BindingSpec::Bindings(vec!["f11".to_owned()]),
        );
        vim_search.insert(
            "previous".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        let mut overrides = BTreeMap::new();
        overrides.insert("vim_search".to_owned(), vim_search);
        let map = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        let scopes = [
            KeyContext::VimNormal,
            KeyContext::VimSearch,
            KeyContext::Global,
        ];
        for (key, expected) in [
            ("f9", Action::VimSearchForward),
            ("f10", Action::VimSearchBackward),
            ("f11", Action::VimSearchNext),
            ("f12", Action::VimSearchPrevious),
        ] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(key)),
                Resolution::Matched(expected),
                "{key}"
            );
        }
    }

    #[test]
    fn overrides_replace_and_unbind_actions_and_reject_conflicts() {
        let mut overrides = BTreeMap::new();
        let mut composer = BTreeMap::new();
        composer.insert(
            "submit".to_owned(),
            BindingSpec::Bindings(vec!["ctrl+o".to_owned()]),
        );
        composer.insert("newline".to_owned(), BindingSpec::Unbound);
        overrides.insert("composer".to_owned(), composer);
        let map = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        let scopes = [KeyContext::Composer];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+o")),
            Resolution::Matched(Action::Submit)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("enter")),
            Resolution::NoMatch
        );

        let mut bad = BTreeMap::new();
        let mut composer = BTreeMap::new();
        composer.insert(
            "submit".to_owned(),
            BindingSpec::Bindings(vec!["tab".to_owned()]),
        );
        bad.insert("composer".to_owned(), composer);
        let error = RuntimeKeymap::defaults().with_overrides(&bad).unwrap_err();
        assert!(error.contains("ambiguous"));
    }

    #[test]
    fn composer_arrow_and_edit_aliases_match_codex() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Composer, KeyContext::Editor, KeyContext::Global];
        for (binding, action) in [
            ("left", Action::MoveLeft),
            ("ctrl+b", Action::MoveLeft),
            ("right", Action::MoveRight),
            ("ctrl+f", Action::MoveRight),
            ("ctrl+left", Action::MoveWordLeft),
            ("alt+left", Action::MoveWordLeft),
            ("alt+b", Action::MoveWordLeft),
            ("ctrl+right", Action::MoveWordRight),
            ("alt+right", Action::MoveWordRight),
            ("alt+f", Action::MoveWordRight),
            ("ctrl+u", Action::DeleteToLineStart),
            ("ctrl+k", Action::DeleteToLineEnd),
            ("alt+d", Action::DeleteWordForward),
            ("ctrl+z", Action::Undo),
            ("ctrl+shift+z", Action::Redo),
        ] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }
    }

    #[test]
    fn editor_context_matches_codex_and_accepts_legacy_composer_overrides() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Composer, KeyContext::Editor, KeyContext::Global];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("enter")),
            Resolution::Matched(Action::Submit)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+o")),
            Resolution::Matched(Action::CopyLastResponse)
        );
        for (binding, action) in [
            ("shift+enter", Action::Newline),
            ("alt+enter", Action::Newline),
            ("ctrl+j", Action::Newline),
            ("left", Action::MoveLeft),
            ("ctrl+b", Action::MoveLeft),
            ("right", Action::MoveRight),
            ("ctrl+f", Action::MoveRight),
            ("up", Action::Up),
            ("ctrl+p", Action::Up),
            ("down", Action::Down),
            ("ctrl+n", Action::Down),
            ("alt+b", Action::MoveWordLeft),
            ("ctrl+left", Action::MoveWordLeft),
            ("alt+f", Action::MoveWordRight),
            ("ctrl+right", Action::MoveWordRight),
            ("home", Action::Home),
            ("ctrl+a", Action::Home),
            ("super+left", Action::Home),
            ("end", Action::End),
            ("ctrl+e", Action::End),
            ("super+right", Action::End),
            ("backspace", Action::Backspace),
            ("ctrl+h", Action::Backspace),
            ("delete", Action::DeleteForward),
            ("ctrl+d", Action::DeleteForward),
            ("ctrl+w", Action::DeleteWordBackward),
            ("alt+backspace", Action::DeleteWordBackward),
            ("alt+d", Action::DeleteWordForward),
            ("ctrl+delete", Action::DeleteWordForward),
            ("ctrl+u", Action::DeleteToLineStart),
            ("super+backspace", Action::DeleteToLineStart),
            ("ctrl+k", Action::DeleteToLineEnd),
            ("ctrl+y", Action::Yank),
        ] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+shift+u")),
            Resolution::NoMatch
        );

        let mut overrides = BTreeMap::new();
        let mut editor = BTreeMap::new();
        editor.insert(
            "kill_whole_line".to_owned(),
            BindingSpec::Bindings(vec!["ctrl+shift+u".to_owned()]),
        );
        editor.insert(
            "yank".to_owned(),
            BindingSpec::Bindings(vec!["f10".to_owned()]),
        );
        for (name, binding) in [
            ("insert_newline", "f1"),
            ("delete_backward_word", "f5"),
            ("delete_forward_word", "f6"),
            ("move_line_start", "f8"),
            ("move_line_end", "f9"),
            ("move_up", "ctrl+shift+f2"),
            ("move_down", "ctrl+shift+f3"),
            ("delete_backward", "f11"),
            ("kill_line_start", "f12"),
            ("kill_line_end", "ctrl+shift+f1"),
        ] {
            editor.insert(
                name.to_owned(),
                BindingSpec::Bindings(vec![binding.to_owned()]),
            );
        }
        overrides.insert("editor".to_owned(), editor);
        let remapped = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        for (binding, action) in [
            ("ctrl+shift+u", Action::KillWholeLine),
            ("f10", Action::Yank),
            ("f1", Action::Newline),
            ("f5", Action::DeleteWordBackward),
            ("f6", Action::DeleteWordForward),
            ("f8", Action::Home),
            ("f9", Action::End),
            ("ctrl+shift+f2", Action::Up),
            ("ctrl+shift+f3", Action::Down),
            ("f11", Action::Backspace),
            ("f12", Action::DeleteToLineStart),
            ("ctrl+shift+f1", Action::DeleteToLineEnd),
        ] {
            assert_eq!(
                remapped.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }
        assert_eq!(
            remapped.resolve(&scopes, &[], &chord("ctrl+k")),
            Resolution::NoMatch
        );

        let mut overrides = BTreeMap::new();
        let mut composer = BTreeMap::new();
        composer.insert(
            "delete_to_line_start".to_owned(),
            BindingSpec::Bindings(vec!["f8".to_owned()]),
        );
        composer.insert(
            "move_line_end".to_owned(),
            BindingSpec::Bindings(vec!["f9".to_owned()]),
        );
        composer.insert(
            "kill_whole_line".to_owned(),
            BindingSpec::Bindings(vec!["f10".to_owned()]),
        );
        overrides.insert("composer".to_owned(), composer);
        let legacy = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        for (binding, action) in [
            ("f8", Action::DeleteToLineStart),
            ("f9", Action::End),
            ("f10", Action::KillWholeLine),
        ] {
            assert_eq!(
                legacy.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }
        assert_eq!(
            legacy.resolve(&scopes, &[], &chord("ctrl+u")),
            Resolution::NoMatch
        );
    }

    #[test]
    fn popup_scopes_keep_popup_before_editor_fallback() {
        let map = RuntimeKeymap::defaults();
        let scopes = [
            KeyContext::Popup,
            KeyContext::Chat,
            KeyContext::Composer,
            KeyContext::Editor,
            KeyContext::Global,
        ];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("tab")),
            Resolution::Matched(Action::Accept)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("enter")),
            Resolution::Matched(Action::Accept)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("shift+enter")),
            Resolution::Matched(Action::Newline)
        );
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+k")),
            Resolution::Matched(Action::DeleteToLineEnd)
        );
    }

    #[test]
    fn punctuation_and_uppercase_keep_terminal_shift_semantics() {
        let plain = key(KeyCode::Char('?'), KeyModifiers::SHIFT);
        assert_eq!(plain, chord("?"));
        let upper = key(KeyCode::Char('G'), KeyModifiers::SHIFT);
        assert_eq!(upper, chord("G"));
        assert_ne!(upper, chord("g"));
    }

    #[test]
    fn chat_context_matches_codex_and_preserves_legacy_composer_aliases() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Chat, KeyContext::Composer, KeyContext::Global];
        assert_eq!(
            map.resolve(&scopes, &[], &chord("ctrl+]")),
            Resolution::Matched(Action::SkipQuestion)
        );
        let leader = chord("ctrl+x");
        assert_eq!(map.resolve(&scopes, &[], &leader), Resolution::Prefix);
        assert_eq!(
            map.resolve(&scopes, std::slice::from_ref(&leader), &chord("p")),
            Resolution::Matched(Action::OpenPresets)
        );

        let mut overrides = BTreeMap::new();
        let mut chat = BTreeMap::new();
        for (name, binding) in [
            ("next_permission_mode", "f8"),
            ("previous_permission_mode", "f7"),
            ("skip_question", "f9"),
            ("open_presets", "f10"),
            ("decrease_reasoning_effort", "f6"),
            ("scroll_up", "f5"),
            ("scroll_down", "f4"),
            ("interrupt_turn", "f3"),
            ("submit", "ctrl+o"),
        ] {
            chat.insert(
                name.to_owned(),
                BindingSpec::Bindings(vec![binding.to_owned()]),
            );
        }
        overrides.insert("chat".to_owned(), chat);
        let remapped = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        for (binding, action) in [
            ("f8", Action::NextPermissionMode),
            ("f7", Action::PreviousPermissionMode),
            ("f9", Action::SkipQuestion),
            ("f10", Action::OpenPresets),
            ("f6", Action::DecreaseReasoningEffort),
            ("f5", Action::ScrollUp),
            ("f4", Action::ScrollDown),
            ("f3", Action::Close),
            ("ctrl+o", Action::Submit),
        ] {
            assert_eq!(
                remapped.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }
        assert_eq!(
            remapped.resolve(&scopes, &[], &chord("enter")),
            Resolution::NoMatch
        );
        assert_eq!(
            remapped.resolve(&scopes, &[], &chord("alt+,")),
            Resolution::NoMatch
        );
    }

    #[test]
    fn pager_half_page_defaults_and_codex_aliases_are_configurable() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Pager, KeyContext::Global];
        for (binding, action) in [
            ("ctrl+u", Action::HalfPageUp),
            ("ctrl+d", Action::HalfPageDown),
            ("home", Action::Top),
            ("end", Action::Bottom),
        ] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }

        let mut overrides = BTreeMap::new();
        let mut pager = BTreeMap::new();
        for (name, binding) in [
            ("scroll_up", "f1"),
            ("scroll_down", "f2"),
            ("half_page_up", "f3"),
            ("half_page_down", "f4"),
            ("jump_top", "f5"),
            ("jump_bottom", "f6"),
            ("close_transcript", "f7"),
            ("find", "f8"),
            ("mark_markdown", "f9"),
        ] {
            pager.insert(
                name.to_owned(),
                BindingSpec::Bindings(vec![binding.to_owned()]),
            );
        }
        overrides.insert("pager".to_owned(), pager);
        let remapped = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        for (binding, action) in [
            ("f1", Action::Up),
            ("f2", Action::Down),
            ("f3", Action::HalfPageUp),
            ("f4", Action::HalfPageDown),
            ("f5", Action::Top),
            ("f6", Action::Bottom),
            ("f7", Action::Close),
            ("f8", Action::Search),
            ("f9", Action::CopyMarkdown),
        ] {
            assert_eq!(
                remapped.resolve(&scopes, &[], &chord(binding)),
                Resolution::Matched(action),
                "{binding}"
            );
        }
    }

    #[test]
    fn approval_prefix_binding_uses_codex_alias_and_is_configurable() {
        let map = RuntimeKeymap::defaults();
        assert_eq!(
            map.resolve(&[KeyContext::Approval], &[], &chord("p")),
            Resolution::Matched(Action::ApprovePrefix)
        );
        let mut overrides = BTreeMap::new();
        let mut approval = BTreeMap::new();
        approval.insert(
            "approve_for_prefix".to_owned(),
            BindingSpec::Bindings(vec!["x".to_owned()]),
        );
        overrides.insert("approval".to_owned(), approval);
        let map = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        assert_eq!(
            map.resolve(&[KeyContext::Approval], &[], &chord("x")),
            Resolution::Matched(Action::ApprovePrefix)
        );
    }

    #[test]
    fn approval_decision_bindings_match_codex_and_are_configurable() {
        let map = RuntimeKeymap::defaults();
        let scopes = [KeyContext::Approval];
        for (key, action) in [
            ("y", Action::Approve),
            ("p", Action::ApprovePrefix),
            ("s", Action::ApproveSession),
            ("a", Action::ApproveSession),
            ("d", Action::Deny),
            ("n", Action::Decline),
            ("c", Action::Cancel),
            ("esc", Action::Close),
        ] {
            assert_eq!(
                map.resolve(&scopes, &[], &chord(key)),
                Resolution::Matched(action),
                "{key}"
            );
        }

        let mut overrides = BTreeMap::new();
        let mut approval = BTreeMap::new();
        approval.insert(
            "deny".to_owned(),
            BindingSpec::Bindings(vec!["f8".to_owned()]),
        );
        approval.insert(
            "decline".to_owned(),
            BindingSpec::Bindings(vec!["f9".to_owned()]),
        );
        approval.insert(
            "cancel".to_owned(),
            BindingSpec::Bindings(vec!["f10".to_owned()]),
        );
        overrides.insert("approval".to_owned(), approval);
        let remapped = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        for (key, action) in [
            ("f8", Action::Deny),
            ("f9", Action::Decline),
            ("f10", Action::Cancel),
        ] {
            assert_eq!(
                remapped.resolve(&scopes, &[], &chord(key)),
                Resolution::Matched(action),
                "{key}"
            );
        }
    }

    #[test]
    fn approval_fullscreen_binding_is_configurable() {
        let map = RuntimeKeymap::defaults();
        assert_eq!(
            map.resolve(&[KeyContext::Approval], &[], &chord("ctrl+a")),
            Resolution::Matched(Action::OpenFullscreen)
        );
        assert_eq!(
            map.resolve(&[KeyContext::Approval], &[], &chord("o")),
            Resolution::Matched(Action::OpenThread)
        );

        let mut overrides = BTreeMap::new();
        let mut approval = BTreeMap::new();
        approval.insert(
            "open_fullscreen".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        overrides.insert("approval".to_owned(), approval);
        let map = RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        assert_eq!(
            map.resolve(&[KeyContext::Approval], &[], &chord("f12")),
            Resolution::Matched(Action::OpenFullscreen)
        );
    }
}
