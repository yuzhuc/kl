//! Semantic input routing: terminal events -> keymap actions -> state mutation.

use super::{
    AppAction, AppState, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, Modal, OverlayKind,
    SessionPickerFocus, TranscriptPoint, TranscriptSelectionUnit, VimChangeRecord, VimChangeStep,
    VimFindMotion, VimInsertTarget, VimMode, VimMotion, VimOperator, VimRepeatBase,
    VimRepeatTarget, VimReplaceEdit, VimSearchQuery, VimSearchState, VimTextObject,
    VimTextObjectScope,
};
use crate::keymap::{Action, KeyChord, KeyContext, Resolution};
use crate::ui::HitTarget;
use crossterm::event::{Event, MouseButton, MouseEvent, MouseEventKind};
use std::time::{Duration, Instant};

pub(super) fn handle_terminal(state: &mut AppState, event: Event) -> Vec<AppAction> {
    match event {
        Event::Key(key) if key.kind != KeyEventKind::Release => handle_key(state, key),
        Event::Paste(text) => {
            state.backtrack.primed = false;
            if state.vim_search.is_some() {
                append_vim_search(state, &text);
                return Vec::new();
            }
            if state.vim_enabled && state.vim_mode == VimMode::Normal {
                clear_vim_pending(state);
            }
            if state.history_search.is_some() {
                state.append_inline_history_search(&text);
                Vec::new()
            } else if state.has_terminal_pane() {
                state.terminal_paste(&text)
            } else if state.vim_enabled && state.vim_mode == VimMode::Replace {
                vim_replace_text(state, &text);
                Vec::new()
            } else {
                state.handle_paste(&text)
            }
        }
        Event::Resize(cols, rows) => state.terminal_resize(cols, rows),
        Event::Mouse(mouse) => {
            state.backtrack.primed = false;
            if state.vim_enabled && state.vim_mode == VimMode::Normal {
                clear_vim_pending(state);
            }
            handle_mouse(state, mouse)
        }
        Event::FocusGained => {
            state.focused = true;
            Vec::new()
        }
        Event::FocusLost => {
            state.focused = false;
            Vec::new()
        }
        _ => Vec::new(),
    }
}

fn handle_key(state: &mut AppState, key: KeyEvent) -> Vec<AppAction> {
    if state.overlay.as_ref().is_some_and(|overlay| {
        overlay.picker.as_ref().is_some_and(|picker| {
            picker.focus == SessionPickerFocus::Search || picker.confirm_delete.is_some()
        }) || overlay.search.as_ref().is_some_and(|search| search.editing)
    }) {
        return state.handle_overlay_key(key);
    }
    if state.modals.is_empty() && state.has_terminal_pane() {
        return state.terminal_key(key);
    }
    if state.modals.is_empty() && state.overlay.is_none() && state.focused_activity.is_some() {
        if let Some(actions) = state.handle_inline_activity_key(key) {
            return actions;
        }
        let chord = KeyChord::from_event(&key);
        let keeps_focus = state.key_pending.is_empty()
            && matches!(
                state.keymap.resolve(&key_scopes(state), &[], &chord),
                Resolution::Matched(Action::FocusActivity)
            );
        if !keeps_focus {
            state.clear_activity_focus();
        }
    }
    if state.vim_search.is_some() {
        return handle_vim_search_key(state, key);
    }
    let scopes = key_scopes(state);
    if state.vim_enabled
        && state.vim_mode == VimMode::Replace
        && let Some(ch) = vim_text_char(key)
    {
        vim_replace_character(state, ch);
        return Vec::new();
    }
    if state.vim_enabled
        && state.vim_mode == VimMode::Normal
        && scopes.first().is_some_and(|context| {
            matches!(context, KeyContext::VimNormal | KeyContext::VimOperator)
        })
    {
        if state.vim_replace_pending {
            apply_vim_replace_target(state, key);
            return Vec::new();
        }
        if state.vim_find.is_some() {
            apply_vim_find_target(state, key);
            return Vec::new();
        }
        if state.key_pending.is_empty() && consume_vim_count(state, key) {
            return Vec::new();
        }
    }
    let chord = KeyChord::from_event(&key);
    if state.history_search.is_some() {
        if let Resolution::Matched(action) = state.keymap.resolve(&scopes, &[], &chord) {
            match action {
                Action::HistorySearchPrevious => {
                    state.move_inline_history_search(-1);
                    return Vec::new();
                }
                Action::HistorySearchNext => {
                    state.move_inline_history_search(1);
                    return Vec::new();
                }
                _ => {}
            }
        }
        return state.handle_history_search_key(key);
    }
    if chord.code != KeyCode::Esc || chord.modifiers != KeyModifiers::NONE {
        state.backtrack.primed = false;
    }
    if !state.key_pending.is_empty() {
        return match state.keymap.resolve(&scopes, &state.key_pending, &chord) {
            Resolution::Matched(action) => {
                state.key_pending.clear();
                execute_action(state, &scopes, action, key)
            }
            Resolution::Prefix => {
                state.key_pending.push(chord);
                Vec::new()
            }
            Resolution::NoMatch => {
                state.key_pending.clear();
                if matches!(
                    scopes.first(),
                    Some(
                        KeyContext::VimNormal | KeyContext::VimOperator | KeyContext::VimTextObject
                    )
                ) {
                    clear_vim_pending(state);
                }
                Vec::new()
            }
        };
    }
    match state.keymap.resolve(&scopes, &[], &chord) {
        Resolution::Matched(action) => execute_action(state, &scopes, action, key),
        Resolution::Prefix => {
            state.key_pending.push(chord);
            Vec::new()
        }
        Resolution::NoMatch => {
            if matches!(
                scopes.first(),
                Some(KeyContext::VimNormal | KeyContext::VimOperator | KeyContext::VimTextObject)
            ) {
                clear_vim_pending(state);
                Vec::new()
            } else {
                fallback_key(state, scopes[0], key)
            }
        }
    }
}

fn key_scopes(state: &AppState) -> Vec<KeyContext> {
    if let Some(modal) = state.modals.front() {
        let context = match modal {
            Modal::Approval(_) | Modal::Permission(_) | Modal::Confirm(_) => KeyContext::Approval,
            Modal::Prompt(_) => KeyContext::Prompt,
            Modal::UserInput(_) => KeyContext::UserInput,
        };
        if context == KeyContext::UserInput {
            return vec![context, KeyContext::Chat, KeyContext::Global];
        }
        return vec![context, KeyContext::Global];
    }
    if let Some(overlay) = &state.overlay {
        let context = if matches!(overlay.kind, OverlayKind::Transcript | OverlayKind::Diff) {
            KeyContext::Pager
        } else if overlay.kind == OverlayKind::AgentCenter {
            KeyContext::Agents
        } else if overlay.kind == OverlayKind::History {
            KeyContext::History
        } else {
            KeyContext::List
        };
        return vec![context, KeyContext::Global];
    }
    if state.popup.is_some() {
        return vec![
            KeyContext::Popup,
            KeyContext::Chat,
            KeyContext::Composer,
            KeyContext::Editor,
            KeyContext::Global,
        ];
    }
    if state.vim_enabled && state.vim_mode == VimMode::Normal {
        if state.vim_operator.is_some() {
            if state.vim_text_scope.is_some() {
                return vec![
                    KeyContext::VimTextObject,
                    KeyContext::Chat,
                    KeyContext::Global,
                ];
            }
            return vec![
                KeyContext::VimOperator,
                KeyContext::VimSearch,
                KeyContext::Chat,
                KeyContext::Global,
            ];
        }
        return vec![
            KeyContext::VimNormal,
            KeyContext::VimSearch,
            KeyContext::Chat,
            KeyContext::Global,
        ];
    }
    vec![
        KeyContext::Chat,
        KeyContext::Composer,
        KeyContext::Editor,
        KeyContext::Global,
    ]
}

fn execute_action(
    state: &mut AppState,
    scopes: &[KeyContext],
    action: Action,
    original: KeyEvent,
) -> Vec<AppAction> {
    let decision_modal = matches!(
        state.modals.front(),
        Some(Modal::Approval(_) | Modal::Permission(_))
    );
    if decision_modal
        && matches!(
            action,
            Action::Approve
                | Action::ApprovePrefix
                | Action::ApproveSession
                | Action::Deny
                | Action::Decline
                | Action::Cancel
        )
    {
        return state.handle_modal_action(action);
    }
    if decision_modal
        && action == Action::Close
        && !matches!(
            state.modals.front(),
            Some(Modal::Approval(approval)) if approval.fullscreen
        )
        && !matches!(
            state.modals.front(),
            Some(Modal::Permission(permission)) if permission.fullscreen
        )
    {
        return state.handle_modal_action(action);
    }
    let primary = scopes.first().copied().unwrap_or(KeyContext::Composer);
    match action {
        Action::OpenFullscreen => {
            match state.modals.front_mut() {
                Some(Modal::Approval(approval)) => {
                    approval.fullscreen = !approval.fullscreen;
                    if !approval.fullscreen {
                        approval.detail_scroll = 0;
                    }
                }
                Some(Modal::Permission(permission)) => {
                    permission.fullscreen = !permission.fullscreen;
                    if !permission.fullscreen {
                        permission.detail_scroll = 0;
                    }
                }
                _ => {}
            }
            return Vec::new();
        }
        Action::OpenThread => return state.open_approval_thread(),
        Action::PromptStackBack => {
            if matches!(state.modals.front(), Some(Modal::UserInput(_))) {
                state.move_user_input_question(-1);
                return Vec::new();
            }
            return state.return_queued_edit();
        }
        Action::EditQueuedPrompt if matches!(state.modals.front(), Some(Modal::UserInput(_))) => {
            state.move_user_input_question(1);
            return Vec::new();
        }
        Action::Interrupt => return state.handle_ctrl_c(),
        Action::Quit => {
            if state.modals.is_empty() && state.overlay.is_none() && state.composer.text.is_empty()
            {
                return vec![AppAction::Quit];
            }
            return Vec::new();
        }
        Action::OpenTranscript if state.modals.is_empty() && state.overlay.is_none() => {
            return state.open_transcript();
        }
        Action::FindTranscript if state.modals.is_empty() && state.popup.is_none() => {
            return state.open_transcript_search();
        }
        Action::SelectTranscript if state.modals.is_empty() && state.popup.is_none() => {
            return state.start_transcript_selection();
        }
        Action::FocusActivity if state.modals.is_empty() && state.popup.is_none() => {
            return state.focus_activity();
        }
        Action::OpenHistory if state.modals.is_empty() && state.overlay.is_none() => {
            return state.open_history_search();
        }
        Action::HistorySearchPrevious if state.modals.is_empty() && state.overlay.is_none() => {
            return state.open_inline_history_search();
        }
        Action::HistorySearchNext => return Vec::new(),
        Action::CopyLastResponse if state.modals.is_empty() && state.overlay.is_none() => {
            return state.copy_last_response();
        }
        Action::PasteClipboard if state.modals.is_empty() && state.overlay.is_none() => {
            return vec![AppAction::PasteClipboard];
        }
        Action::ExternalEditor
            if state.modals.is_empty()
                && state.overlay.is_none()
                && !state.composer.text.trim().is_empty() =>
        {
            return vec![AppAction::OpenExternalEditor(state.composer.text.clone())];
        }
        Action::ClearTerminal => return vec![AppAction::ClearTerminal],
        Action::ToggleVimMode if state.modals.is_empty() && state.overlay.is_none() => {
            state.toggle_vim_mode();
            return Vec::new();
        }
        Action::ToggleRawOutput => return state.command_raw(""),
        Action::IncreaseReasoningEffort
            if state.modals.is_empty() && state.overlay.is_none() && state.popup.is_none() =>
        {
            return state.step_effort(true);
        }
        Action::DecreaseReasoningEffort
            if state.modals.is_empty() && state.overlay.is_none() && state.popup.is_none() =>
        {
            return state.step_effort(false);
        }
        Action::CyclePermissions if state.modals.is_empty() && state.overlay.is_none() => {
            return state.cycle_permissions();
        }
        Action::ToggleSide if state.modals.is_empty() && state.overlay.is_none() => {
            return state.toggle_side_conversation();
        }
        Action::OpenAgents if state.modals.is_empty() && state.overlay.is_none() => {
            return state.open_agent_center();
        }
        Action::OpenWarnings
            if state.modals.is_empty() && state.overlay.is_none() && state.popup.is_none() =>
        {
            return state.open_overlay(OverlayKind::Warnings);
        }
        Action::ToggleShortcuts if state.modals.is_empty() && state.overlay.is_none() => {
            return state.open_overlay(OverlayKind::Help);
        }
        Action::OpenPresets if state.modals.is_empty() && state.overlay.is_none() => {
            return state.open_overlay(OverlayKind::Agents);
        }
        Action::FocusMainComposer if state.modals.is_empty() => {
            return state.focus_main_composer();
        }
        Action::ScrollUp
            if state.modals.is_empty() && state.overlay.is_none() && state.popup.is_none() =>
        {
            state.scroll_up(1);
            return Vec::new();
        }
        Action::ScrollDown
            if state.modals.is_empty() && state.overlay.is_none() && state.popup.is_none() =>
        {
            state.scroll_down(1);
            return Vec::new();
        }
        Action::HalfPageUp if primary == KeyContext::Pager => {
            move_pager_half_page(state, false);
            let load_older = state.overlay.as_ref().is_some_and(|overlay| {
                overlay.kind == OverlayKind::Transcript
                    && overlay
                        .transcript
                        .as_ref()
                        .is_some_and(|transcript| transcript.scroll == 0)
            });
            return if load_older {
                state.load_older_transcript_history()
            } else {
                Vec::new()
            };
        }
        Action::HalfPageDown if primary == KeyContext::Pager => {
            move_pager_half_page(state, true);
            return Vec::new();
        }
        Action::PreviousPermissionMode
            if state.modals.is_empty() && state.overlay.is_none() && state.popup.is_none() =>
        {
            return state.step_permissions(false);
        }
        Action::NextPermissionMode
            if state.modals.is_empty() && state.overlay.is_none() && state.popup.is_none() =>
        {
            return state.step_permissions(true);
        }
        Action::SkipQuestion if matches!(state.modals.front(), Some(Modal::UserInput(_))) => {
            return state.skip_user_input_question();
        }
        _ => {}
    }
    match primary {
        KeyContext::Composer | KeyContext::Editor => {
            composer_action(state, action, original).unwrap_or_default()
        }
        KeyContext::Chat => composer_action(state, action, original).unwrap_or_default(),
        KeyContext::Popup => {
            match action {
                Action::Submit | Action::Accept => return state.submit_composer(),
                Action::Up => {
                    state.move_popup(-1);
                    return Vec::new();
                }
                Action::Down => {
                    state.move_popup(1);
                    return Vec::new();
                }
                Action::Close => {
                    state.popup = None;
                    return Vec::new();
                }
                _ => {}
            }
            composer_action(state, action, original).unwrap_or_default()
        }
        KeyContext::VimNormal
        | KeyContext::VimOperator
        | KeyContext::VimSearch
        | KeyContext::VimTextObject => vim_action(state, primary, action),
        KeyContext::Approval
        | KeyContext::Prompt
        | KeyContext::UserInput
        | KeyContext::List
        | KeyContext::Agents
        | KeyContext::History
        | KeyContext::Pager => {
            if primary == KeyContext::Pager {
                let key = canonical_pager_key(action).unwrap_or(original);
                return dispatch_legacy(state, primary, key);
            }
            if matches!(primary, KeyContext::List | KeyContext::Agents)
                && matches!(action, Action::Top | Action::Bottom)
            {
                if let Some(overlay) = state.overlay.as_mut() {
                    if overlay.kind == OverlayKind::AgentCenter {
                        crate::app::agent_center::agent_center_top_bottom(
                            overlay,
                            action == Action::Bottom,
                        );
                    } else {
                        overlay.selected = if action == Action::Top {
                            0
                        } else {
                            overlay.items.len().saturating_sub(1)
                        };
                        if overlay.picker.is_some() {
                            overlay.detail = overlay
                                .items
                                .get(overlay.selected)
                                .map(|item| item.detail.clone());
                        }
                    }
                }
                return Vec::new();
            }
            if primary == KeyContext::Agents
                && let Some(key) = agent_action_key(action)
            {
                return dispatch_legacy(state, primary, key);
            }
            canonical_legacy_key(action)
                .map(|key| dispatch_legacy(state, primary, key))
                .unwrap_or_default()
        }
        KeyContext::Global => Vec::new(),
    }
}

fn record_editor_kill(state: &mut AppState, killed: Option<String>, linewise: bool) {
    let Some(killed) = killed else {
        return;
    };
    state.vim_register = killed;
    state.vim_register_linewise = linewise;
}

fn kill_editor_word_left(state: &mut AppState) {
    let killed = state.composer.delete_word_left();
    record_editor_kill(state, killed, false);
}

fn kill_editor_word_right(state: &mut AppState) {
    let killed = state.composer.delete_word_right();
    record_editor_kill(state, killed, false);
}

fn kill_editor_to_line_start(state: &mut AppState) {
    let killed = state.composer.delete_to_line_start();
    record_editor_kill(state, killed, false);
}

fn kill_editor_to_line_end(state: &mut AppState) {
    let killed = state.composer.delete_to_line_end();
    record_editor_kill(state, killed, false);
}

fn kill_editor_whole_line(state: &mut AppState) {
    let killed = state.composer.delete_line();
    record_editor_kill(state, killed, true);
}

fn yank_editor_kill_buffer(state: &mut AppState) {
    if state.vim_register.is_empty() {
        return;
    }
    let text = state.vim_register.clone();
    state.composer.insert_str(&text);
}

fn composer_action(
    state: &mut AppState,
    action: Action,
    original: KeyEvent,
) -> Option<Vec<AppAction>> {
    let mut handled = true;
    match action {
        Action::Submit | Action::Accept => return Some(state.submit_composer()),
        Action::Newline => {
            if state.vim_enabled && state.vim_mode == VimMode::Replace {
                vim_replace_character(state, '\n');
            } else {
                state.composer.insert_newline();
                append_vim_change_text(state, "\n");
            }
            state.refresh_popup();
        }
        Action::HistorySearchPrevious | Action::HistorySearchNext => {}
        Action::Queue => {
            if state.active_turn.is_some() || state.turn_starting {
                return Some(state.queue_composer());
            }
            if state.popup.is_some() {
                state.complete_popup();
            } else {
                state.composer.insert_str("  ");
                append_vim_change_text(state, "  ");
                state.refresh_popup();
            }
        }
        Action::Complete => {
            if state.popup.is_some() {
                state.complete_popup();
            } else {
                state.composer.insert_str("  ");
                append_vim_change_text(state, "  ");
                state.refresh_popup();
            }
        }
        Action::Close => {
            if state.vim_enabled {
                finish_vim_change(state);
                state.vim_mode = VimMode::Normal;
                state.composer.end_undo_group();
                state.composer.vim_normalize_cursor();
                clear_vim_pending(state);
            } else if state.active_turn.is_some() || state.turn_starting {
                return Some(state.cancel_active_turn());
            } else if state.composer.text.is_empty() && state.pending_attachments.is_empty() {
                if state.backtrack.primed {
                    return Some(state.open_backtrack_preview());
                }
                state.backtrack.primed = true;
                return Some(Vec::new());
            } else {
                state.composer.clear();
                state.popup = None;
            }
        }
        Action::Backspace => {
            if state.vim_enabled && state.vim_mode == VimMode::Replace {
                vim_replace_backspace(state);
            } else {
                let before = state.composer.text.len();
                state.composer.backspace();
                if state.composer.text.len() != before {
                    append_vim_change_editor(state, Action::Backspace, true);
                }
            }
            state.refresh_popup();
        }
        Action::DeleteWordBackward => {
            let before = state.composer.text.len();
            kill_editor_word_left(state);
            if state.composer.text.len() != before {
                append_vim_change_editor(state, Action::DeleteWordBackward, true);
            }
            state.refresh_popup();
        }
        Action::DeleteForward => {
            let before = state.composer.text.len();
            state.composer.delete();
            if state.composer.text.len() != before {
                append_vim_change_editor(state, Action::DeleteForward, true);
            }
            state.refresh_popup();
        }
        Action::DeleteWordForward => {
            let before = state.composer.text.len();
            kill_editor_word_right(state);
            if state.composer.text.len() != before {
                append_vim_change_editor(state, Action::DeleteWordForward, true);
            }
            state.refresh_popup();
        }
        Action::DeleteToLineStart => {
            let before = state.composer.text.len();
            kill_editor_to_line_start(state);
            if state.composer.text.len() != before {
                append_vim_change_editor(state, Action::DeleteToLineStart, true);
            }
            state.refresh_popup();
        }
        Action::DeleteToLineEnd => {
            let before = state.composer.text.len();
            kill_editor_to_line_end(state);
            if state.composer.text.len() != before {
                append_vim_change_editor(state, Action::DeleteToLineEnd, true);
            }
            state.refresh_popup();
        }
        Action::KillWholeLine => {
            let before = state.composer.text.len();
            kill_editor_whole_line(state);
            if state.composer.text.len() != before {
                append_vim_change_editor(state, Action::KillWholeLine, true);
            }
            state.refresh_popup();
        }
        Action::Yank => {
            let before = state.composer.text.len();
            yank_editor_kill_buffer(state);
            if state.composer.text.len() != before {
                append_vim_change_editor(state, Action::Yank, true);
            }
            state.refresh_popup();
        }
        Action::Undo => {
            state.composer.undo();
            state.refresh_popup();
        }
        Action::Redo => {
            state.composer.redo();
            state.refresh_popup();
        }
        Action::MoveLeft => {
            if original.code == KeyCode::Left
                && original.modifiers == KeyModifiers::NONE
                && state.composer.text.is_empty()
                && state.pending_attachments.is_empty()
                && state.popup.is_none()
            {
                return Some(state.open_agent_center());
            }
            state.composer.move_left();
            append_vim_change_editor(state, Action::MoveLeft, false);
            state.popup = None;
        }
        Action::MoveRight => {
            state.composer.move_right();
            append_vim_change_editor(state, Action::MoveRight, false);
            state.popup = None;
        }
        Action::MoveWordLeft => {
            state.composer.move_word_left();
            append_vim_change_editor(state, Action::MoveWordLeft, false);
            state.popup = None;
        }
        Action::MoveWordRight => {
            state.composer.move_word_right();
            append_vim_change_editor(state, Action::MoveWordRight, false);
            state.popup = None;
        }
        Action::EditQueuedPrompt => return Some(state.edit_latest_queued_prompt()),
        Action::ReturnQueuedPrompt => return Some(state.return_queued_edit()),
        Action::Up => {
            if state.popup.is_some() {
                state.move_popup(-1);
            } else if !state.composer.text.contains('\n') && !state.history.is_empty() {
                let next = match state.history_recall_index {
                    Some(index) => index.saturating_sub(1),
                    None => {
                        state.history_recall_draft = state.composer.text.clone();
                        state.history.len() - 1
                    }
                };
                state.history_recall_index = Some(next);
                state.composer.set_text(state.history[next].clone());
                state.popup = None;
            } else {
                state.composer.move_up();
                append_vim_change_editor(state, Action::Up, false);
            }
        }
        Action::Down => {
            if state.popup.is_some() {
                state.move_popup(1);
            } else if let Some(index) = state.history_recall_index {
                if index + 1 < state.history.len() {
                    state.history_recall_index = Some(index + 1);
                    state.composer.set_text(state.history[index + 1].clone());
                } else {
                    state.history_recall_index = None;
                    state.composer.set_text(state.history_recall_draft.clone());
                }
                state.popup = None;
            } else {
                state.composer.move_down();
                append_vim_change_editor(state, Action::Down, false);
            }
        }
        Action::Home => {
            if original.code == KeyCode::Char('a') && original.modifiers == KeyModifiers::CONTROL {
                state.composer.move_home_up();
            } else {
                state.composer.move_home();
            }
            append_vim_change_editor(state, Action::Home, false);
        }
        Action::End => {
            if original.code == KeyCode::Char('e') && original.modifiers == KeyModifiers::CONTROL {
                state.composer.move_end_down();
            } else {
                state.composer.move_end();
            }
            append_vim_change_editor(state, Action::End, false);
        }
        Action::DocumentStart => {
            state.composer.cursor = 0;
            append_vim_change_editor(state, Action::DocumentStart, false);
        }
        Action::DocumentEnd => {
            state.composer.cursor = state.composer.text.len();
            append_vim_change_editor(state, Action::DocumentEnd, false);
        }
        Action::PageUp => state.scroll_up(10),
        Action::PageDown => state.scroll_down(10),
        Action::Search => return Some(state.open_overlay(OverlayKind::Help)),
        _ => handled = false,
    }
    handled.then(Vec::new)
}

fn vim_action(state: &mut AppState, primary: KeyContext, action: Action) -> Vec<AppAction> {
    match primary {
        KeyContext::VimOperator => vim_operator_action(state, action),
        KeyContext::VimTextObject => vim_text_object_action(state, action),
        _ => vim_normal_action(state, action),
    }
    Vec::new()
}

fn vim_normal_action(state: &mut AppState, action: Action) {
    if action == Action::VimRepeatLastChange {
        repeat_last_vim_change(state);
        return;
    }
    if matches!(
        action,
        Action::VimSearchForward
            | Action::VimSearchBackward
            | Action::VimSearchNext
            | Action::VimSearchPrevious
    ) {
        handle_vim_search_command(state, action);
        return;
    }
    if action == Action::VimReplaceChar {
        state.vim_replace_pending = true;
        state.vim_find = None;
        state.vim_text_scope = None;
        return;
    }
    if let Some(motion) = vim_find_motion(action) {
        state.vim_find = Some(motion);
        state.vim_text_scope = None;
        return;
    }
    if let Some(motion) = vim_motion(action) {
        let count = take_vim_count(state);
        state.composer.vim_move_counted(motion, count);
        clear_vim_pending(state);
        return;
    }
    match action {
        Action::VimInsert => {
            clear_vim_pending(state);
            state.composer.begin_undo_group();
            state.vim_mode = VimMode::Insert;
            begin_vim_change(
                state,
                VimRepeatBase::Insert(VimInsertTarget::Cursor),
                1,
                false,
            );
        }
        Action::VimAppend => {
            clear_vim_pending(state);
            state.composer.begin_undo_group();
            state.composer.move_right();
            state.vim_mode = VimMode::Insert;
            begin_vim_change(
                state,
                VimRepeatBase::Insert(VimInsertTarget::AfterCursor),
                1,
                false,
            );
        }
        Action::VimAppendLine => {
            clear_vim_pending(state);
            state.composer.begin_undo_group();
            state.composer.move_end();
            state.vim_mode = VimMode::Insert;
            begin_vim_change(
                state,
                VimRepeatBase::Insert(VimInsertTarget::LineEnd),
                1,
                false,
            );
        }
        Action::VimInsertStart => {
            clear_vim_pending(state);
            state.composer.begin_undo_group();
            state.composer.vim_move(VimMotion::FirstNonBlank);
            state.vim_mode = VimMode::Insert;
            begin_vim_change(
                state,
                VimRepeatBase::Insert(VimInsertTarget::LineStart),
                1,
                false,
            );
        }
        Action::VimOpenBelow => {
            clear_vim_pending(state);
            state.composer.begin_undo_group();
            state.composer.move_end();
            state.composer.insert_newline();
            state.vim_mode = VimMode::Insert;
            begin_vim_change(
                state,
                VimRepeatBase::Insert(VimInsertTarget::OpenBelow),
                1,
                true,
            );
        }
        Action::VimOpenAbove => {
            clear_vim_pending(state);
            state.composer.begin_undo_group();
            state.composer.move_home();
            state.composer.insert_newline();
            state.composer.move_up();
            state.vim_mode = VimMode::Insert;
            begin_vim_change(
                state,
                VimRepeatBase::Insert(VimInsertTarget::OpenAbove),
                1,
                true,
            );
        }
        Action::VimEnterReplace => {
            clear_vim_pending(state);
            state.composer.begin_undo_group();
            state.vim_mode = VimMode::Replace;
            begin_vim_change(state, VimRepeatBase::EnterReplaceMode, 1, false);
        }
        Action::VimSubstituteChar => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            clear_vim_pending(state);
            state.composer.begin_undo_group();
            state.composer.vim_delete_forward(count);
            state.vim_mode = VimMode::Insert;
            begin_vim_change(
                state,
                VimRepeatBase::Change(VimRepeatTarget::CharacterForward),
                count,
                state.composer.text.len() != before,
            );
        }
        Action::DeleteForward => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            state.composer.vim_delete_forward(count);
            if state.composer.text.len() != before {
                record_vim_change(
                    state,
                    VimRepeatBase::Delete(VimRepeatTarget::CharacterForward),
                    count,
                );
            }
        }
        Action::Backspace => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            state.composer.vim_delete_backward(count);
            if state.composer.text.len() != before {
                record_vim_change(
                    state,
                    VimRepeatBase::Delete(VimRepeatTarget::CharacterBackward),
                    count,
                );
            }
        }
        Action::DeleteToLineEnd => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            state.composer.vim_delete_to_line_end(count);
            state.composer.vim_clamp_cursor();
            if state.composer.text.len() != before {
                record_vim_change(
                    state,
                    VimRepeatBase::Delete(VimRepeatTarget::LineEnd),
                    count,
                );
            }
        }
        Action::VimChangeToLineEnd => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            state.composer.vim_change_to_line_end(count);
            clear_vim_pending(state);
            state.vim_mode = VimMode::Insert;
            begin_vim_change(
                state,
                VimRepeatBase::Change(VimRepeatTarget::LineEnd),
                count,
                state.composer.text.len() != before,
            );
        }
        Action::YankLine => {
            let count = take_vim_count(state);
            vim_yank_current_line(state, count);
        }
        Action::VimPasteAfter => {
            let before = state.composer.text.len();
            vim_paste(state, false);
            clear_vim_pending(state);
            if state.composer.text.len() != before {
                record_vim_change(state, VimRepeatBase::PasteAfter, 1);
            }
        }
        Action::VimPasteBefore => {
            let before = state.composer.text.len();
            vim_paste(state, true);
            clear_vim_pending(state);
            if state.composer.text.len() != before {
                record_vim_change(state, VimRepeatBase::PasteBefore, 1);
            }
        }
        Action::Undo => {
            state.composer.undo();
            clear_vim_pending(state);
        }
        Action::Redo => {
            state.composer.redo();
            clear_vim_pending(state);
        }
        Action::DeleteLine => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            vim_delete_current_line(state, count);
            if state.composer.text.len() != before {
                record_vim_change(state, VimRepeatBase::Delete(VimRepeatTarget::Line), count);
            }
        }
        Action::ChangeLine => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            vim_change_current_line(state, count);
            begin_vim_change(
                state,
                VimRepeatBase::Change(VimRepeatTarget::Line),
                count,
                state.composer.text.len() != before,
            );
        }
        Action::VimStartDelete => {
            start_vim_operator(state, VimOperator::Delete);
        }
        Action::VimStartChange => {
            start_vim_operator(state, VimOperator::Change);
        }
        Action::VimStartYank => {
            start_vim_operator(state, VimOperator::Yank);
        }
        Action::VimCancel | Action::Close => clear_vim_pending(state),
        _ => clear_vim_pending(state),
    }
}

fn vim_operator_action(state: &mut AppState, action: Action) {
    if matches!(action, Action::VimCancel | Action::Close) {
        clear_vim_pending(state);
        return;
    }
    let Some(operator) = state.vim_operator else {
        clear_vim_pending(state);
        return;
    };
    if matches!(
        action,
        Action::VimSearchForward
            | Action::VimSearchBackward
            | Action::VimSearchNext
            | Action::VimSearchPrevious
    ) {
        handle_vim_search_command(state, action);
        return;
    }
    if let Some(motion) = vim_find_motion(action) {
        state.vim_find = Some(motion);
        return;
    }
    let mut repeat_change: Option<(VimRepeatBase, usize, bool)> = None;
    match action {
        Action::VimSelectInner => {
            state.vim_text_scope = Some(VimTextObjectScope::Inner);
            return;
        }
        Action::VimSelectAround => {
            state.vim_text_scope = Some(VimTextObjectScope::Around);
            return;
        }
        Action::DeleteLine if operator == VimOperator::Delete => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            vim_delete_current_line(state, count);
            if state.composer.text.len() != before {
                repeat_change = Some((VimRepeatBase::Delete(VimRepeatTarget::Line), count, true));
            }
        }
        Action::ChangeLine if operator == VimOperator::Change => {
            let count = take_vim_count(state);
            let before = state.composer.text.len();
            vim_change_current_line(state, count);
            repeat_change = Some((
                VimRepeatBase::Change(VimRepeatTarget::Line),
                count,
                state.composer.text.len() != before,
            ));
        }
        Action::YankLine if operator == VimOperator::Yank => {
            let count = take_vim_count(state);
            vim_yank_current_line(state, count);
        }
        _ => {
            if let Some(motion) = vim_motion(action) {
                let count = take_vim_count(state);
                let before = state.composer.text.len();
                if matches!(motion, VimMotion::DocumentStart | VimMotion::DocumentEnd) {
                    if let Some((start, end, linewise)) = vim_buffer_jump_range(state, motion) {
                        apply_vim_operator_range(state, operator, start, end, linewise);
                    }
                    match operator {
                        VimOperator::Delete if state.composer.text.len() != before => {
                            repeat_change = Some((
                                VimRepeatBase::Delete(VimRepeatTarget::Motion(motion)),
                                count,
                                true,
                            ));
                        }
                        VimOperator::Change => {
                            state.vim_mode = VimMode::Insert;
                            repeat_change = Some((
                                VimRepeatBase::Change(VimRepeatTarget::Motion(motion)),
                                count,
                                state.composer.text.len() != before,
                            ));
                        }
                        _ => {}
                    }
                } else if operator == VimOperator::Change && motion == VimMotion::WordForward {
                    if let Some((start, end)) = state.composer.vim_change_word_range_counted(count)
                    {
                        apply_vim_operator_range(state, operator, start, end, false);
                    } else {
                        state.vim_mode = VimMode::Insert;
                    }
                    if state.vim_mode == VimMode::Insert {
                        repeat_change = Some((
                            VimRepeatBase::Change(VimRepeatTarget::Motion(motion)),
                            count,
                            state.composer.text.len() != before,
                        ));
                    }
                } else if let Some((start, end, linewise)) =
                    state.composer.vim_motion_range_counted(motion, count)
                {
                    apply_vim_operator_range(state, operator, start, end, linewise);
                    match operator {
                        VimOperator::Delete if state.composer.text.len() != before => {
                            repeat_change = Some((
                                VimRepeatBase::Delete(VimRepeatTarget::Motion(motion)),
                                count,
                                true,
                            ));
                        }
                        VimOperator::Change => {
                            repeat_change = Some((
                                VimRepeatBase::Change(VimRepeatTarget::Motion(motion)),
                                count,
                                state.composer.text.len() != before,
                            ));
                        }
                        _ => {}
                    }
                } else if operator == VimOperator::Change && motion == VimMotion::LineEnd {
                    state.vim_mode = VimMode::Insert;
                    repeat_change = Some((
                        VimRepeatBase::Change(VimRepeatTarget::Motion(motion)),
                        count,
                        false,
                    ));
                }
            }
        }
    }
    clear_vim_pending(state);
    if let Some((base, count, changed)) = repeat_change {
        match base {
            VimRepeatBase::Delete(_) => record_vim_change(state, base, count),
            VimRepeatBase::Change(_) => begin_vim_change(state, base, count, changed),
            _ => {}
        }
    }
}

fn vim_buffer_jump_range(state: &AppState, motion: VimMotion) -> Option<(usize, usize, bool)> {
    let (line_start, line_end) = state.composer.line_bounds();
    let current_end = if line_end < state.composer.text.len() {
        line_end + 1
    } else {
        line_end
    };
    let (start, end) = if motion == VimMotion::DocumentEnd {
        (line_start, state.composer.text.len())
    } else {
        (0, current_end)
    };
    (end > start).then_some((start, end, true))
}

fn vim_text_object_action(state: &mut AppState, action: Action) {
    if matches!(action, Action::VimCancel | Action::Close) {
        clear_vim_pending(state);
        return;
    }
    let Some(scope) = state.vim_text_scope else {
        clear_vim_pending(state);
        return;
    };
    let Some(operator) = state.vim_operator else {
        clear_vim_pending(state);
        return;
    };
    let object = match action {
        Action::VimTextObjectWord => Some(VimTextObject::Word),
        Action::VimTextObjectBigWord => Some(VimTextObject::BigWord),
        Action::VimTextObjectParentheses => Some(VimTextObject::Parentheses),
        Action::VimTextObjectBrackets => Some(VimTextObject::Brackets),
        Action::VimTextObjectBraces => Some(VimTextObject::Braces),
        Action::VimTextObjectDoubleQuote => Some(VimTextObject::DoubleQuote),
        Action::VimTextObjectSingleQuote => Some(VimTextObject::SingleQuote),
        Action::VimTextObjectBacktick => Some(VimTextObject::Backtick),
        _ => None,
    };
    let before = state.composer.text.len();
    let mut repeat_change = None;
    if let Some(object) = object
        && let Some((start, end)) = state.composer.vim_text_object_range(object, scope)
    {
        apply_vim_operator_range(state, operator, start, end, false);
        match operator {
            VimOperator::Delete if state.composer.text.len() != before => {
                repeat_change = Some((
                    VimRepeatBase::Delete(VimRepeatTarget::TextObject { scope, object }),
                    1,
                    true,
                ));
            }
            VimOperator::Change => {
                repeat_change = Some((
                    VimRepeatBase::Change(VimRepeatTarget::TextObject { scope, object }),
                    1,
                    state.composer.text.len() != before,
                ));
            }
            _ => {}
        }
    }
    clear_vim_pending(state);
    if let Some((base, count, changed)) = repeat_change {
        match base {
            VimRepeatBase::Delete(_) => record_vim_change(state, base, count),
            VimRepeatBase::Change(_) => begin_vim_change(state, base, count, changed),
            _ => {}
        }
    }
}

fn consume_vim_count(state: &mut AppState, key: KeyEvent) -> bool {
    expire_vim_count(state);
    if key.modifiers != KeyModifiers::NONE {
        return false;
    }
    let KeyCode::Char(ch @ '0'..='9') = key.code else {
        return false;
    };
    if ch == '0' && state.vim_count == 0 {
        return false;
    }
    let digit = (ch as u8 - b'0') as usize;
    state.vim_count = if state.vim_count == 0 {
        digit
    } else {
        state
            .vim_count
            .saturating_mul(10)
            .saturating_add(digit)
            .min(999)
    };
    state.vim_count_deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(10));
    true
}

fn expire_vim_count(state: &mut AppState) {
    if state
        .vim_count_deadline
        .is_some_and(|deadline| std::time::Instant::now() >= deadline)
    {
        state.vim_count = 0;
        state.vim_operator_count = 1;
        state.vim_count_deadline = None;
    }
}

fn take_vim_count(state: &mut AppState) -> usize {
    expire_vim_count(state);
    let digits = if state.vim_count == 0 {
        1
    } else {
        state.vim_count
    };
    let count = digits
        .saturating_mul(state.vim_operator_count.max(1))
        .min(999);
    state.vim_count = 0;
    state.vim_operator_count = 1;
    state.vim_count_deadline = None;
    count
}

fn start_vim_operator(state: &mut AppState, operator: VimOperator) {
    let deadline = state.vim_count_deadline;
    let count = take_vim_count(state);
    state.vim_operator = Some(operator);
    state.vim_operator_count = count.max(1);
    if count > 1 {
        state.vim_count_deadline = deadline;
    }
    state.vim_text_scope = None;
    state.vim_find = None;
}

fn vim_command_char(key: KeyEvent) -> Option<char> {
    if key.code == KeyCode::Enter {
        return Some('\n');
    }
    vim_text_char(key)
}

fn vim_text_char(key: KeyEvent) -> Option<char> {
    let KeyCode::Char(ch) = key.code else {
        return None;
    };
    match key.modifiers {
        KeyModifiers::NONE | KeyModifiers::SHIFT => Some(ch),
        modifiers
            if modifiers.contains(KeyModifiers::CONTROL)
                && modifiers.contains(KeyModifiers::ALT) =>
        {
            Some(ch)
        }
        _ => None,
    }
}

fn apply_vim_replace_target(state: &mut AppState, key: KeyEvent) {
    let Some(target) = vim_command_char(key) else {
        clear_vim_pending(state);
        return;
    };
    let changed = replace_vim_char_once(state, target);
    clear_vim_pending(state);
    if changed {
        record_vim_change(state, VimRepeatBase::Replace(target), 1);
    }
}

fn replace_vim_char_once(state: &mut AppState, target: char) -> bool {
    let start = state.composer.cursor;
    let (_, line_end) = state.composer.line_bounds();
    if start < line_end {
        let end = state.composer.next_boundary(start).min(line_end);
        state.composer.begin_undo_group();
        state.composer.delete_range(start, end);
        state.composer.insert_str_at(start, &target.to_string());
        state.composer.cursor = start + usize::from(target == '\n');
        state.composer.end_undo_group();
        true
    } else {
        false
    }
}

fn vim_replace_character(state: &mut AppState, ch: char) {
    let start = state.composer.cursor.min(state.composer.text.len());
    let (_, line_end) = state.composer.line_bounds();
    let end = if start < line_end {
        state.composer.next_boundary(start).min(line_end)
    } else {
        start
    };
    let original = (end > start).then(|| state.composer.text[start..end].to_owned());
    if end > start {
        state.composer.delete_range(start, end);
    }
    let inserted = ch.to_string();
    state.composer.insert_str_at(start, &inserted);
    let new_end = start + inserted.len();
    state.composer.cursor = new_end;
    state.vim_replace_edits.push(VimReplaceEdit {
        start,
        end: new_end,
        inserted,
        original,
    });
    if state.vim_mode == VimMode::Replace {
        append_vim_change_text(state, &ch.to_string());
    }
}

fn vim_replace_text(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        vim_replace_character(state, ch);
    }
}

fn vim_replace_backspace(state: &mut AppState) {
    let before_len = state.composer.text.len();
    let before_cursor = state.composer.cursor;
    if let Some(edit) = state.vim_replace_edits.last() {
        let matches = edit.end == state.composer.cursor
            && state
                .composer
                .text
                .get(edit.start..edit.end)
                .is_some_and(|text| text == edit.inserted);
        if matches {
            let edit = state.vim_replace_edits.pop().expect("checked last edit");
            state.composer.delete_range(edit.start, edit.end);
            if let Some(original) = edit.original {
                state.composer.insert_str_at(edit.start, &original);
            }
            state.composer.cursor = edit.start.min(state.composer.text.len());
            append_vim_change_editor(state, Action::Backspace, true);
            return;
        }
    }
    state.vim_replace_edits.clear();
    state.composer.backspace();
    if state.composer.text.len() != before_len || state.composer.cursor != before_cursor {
        append_vim_change_editor(state, Action::Backspace, true);
    }
}

fn handle_vim_search_command(state: &mut AppState, action: Action) {
    match action {
        Action::VimSearchForward | Action::VimSearchBackward => {
            let forward = action == Action::VimSearchForward;
            if forward && state.vim_operator.is_none() && state.composer.text.is_empty() {
                clear_vim_pending(state);
                state.vim_mode = VimMode::Insert;
                state.composer.insert_str("/");
                state.refresh_popup();
                return;
            }
            state.vim_search = Some(VimSearchState {
                query: String::new(),
                cursor: 0,
                forward,
            });
        }
        Action::VimSearchNext | Action::VimSearchPrevious => {
            let Some(mut query) = state.vim_last_search.clone() else {
                clear_vim_pending(state);
                return;
            };
            if action == Action::VimSearchPrevious {
                query.forward = !query.forward;
            }
            let operator = state.vim_operator;
            apply_vim_search_with_repeat(state, &query, operator);
        }
        _ => {}
    }
}

fn handle_vim_search_key(state: &mut AppState, key: KeyEvent) -> Vec<AppAction> {
    let Some(mut search) = state.vim_search.take() else {
        return Vec::new();
    };
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Esc => {
            clear_vim_pending(state);
            return Vec::new();
        }
        KeyCode::Char('c' | 'C') if ctrl => {
            clear_vim_pending(state);
            return Vec::new();
        }
        KeyCode::Backspace => {
            if search.query.is_empty() {
                clear_vim_pending(state);
                return Vec::new();
            }
            if search.cursor > 0 {
                super::delete_before_cursor(&mut search.query, &mut search.cursor);
            }
        }
        KeyCode::Delete if !ctrl && !alt => {
            super::delete_at_cursor(&mut search.query, &mut search.cursor);
        }
        KeyCode::Left if !ctrl && !alt => {
            search.cursor = super::previous_char_boundary(&search.query, search.cursor);
        }
        KeyCode::Right if !ctrl && !alt => {
            search.cursor = super::next_char_boundary(&search.query, search.cursor);
        }
        KeyCode::Home => search.cursor = 0,
        KeyCode::End => search.cursor = search.query.len(),
        KeyCode::Char('u') if ctrl => {
            search.query.clear();
            search.cursor = 0;
        }
        KeyCode::Enter if !ctrl && !alt => {
            let text = if search.query.is_empty() {
                state
                    .vim_last_search
                    .as_ref()
                    .map(|last| last.text.clone())
                    .unwrap_or_default()
            } else {
                search.query.clone()
            };
            if text.is_empty() {
                clear_vim_pending(state);
                return Vec::new();
            }
            let query = VimSearchQuery {
                text,
                forward: search.forward,
            };
            state.vim_last_search = Some(query.clone());
            let operator = state.vim_operator;
            apply_vim_search_with_repeat(state, &query, operator);
            return Vec::new();
        }
        KeyCode::Char(ch) if !ctrl && !alt && !ch.is_control() => {
            super::insert_at_cursor(&mut search.query, &mut search.cursor, ch);
        }
        _ => {}
    }
    state.vim_search = Some(search);
    Vec::new()
}

fn append_vim_search(state: &mut AppState, text: &str) {
    let Some(search) = state.vim_search.as_mut() else {
        return;
    };
    for ch in text.chars().filter(|ch| *ch != '\r') {
        super::insert_at_cursor(&mut search.query, &mut search.cursor, ch);
    }
}

fn apply_vim_search_query(
    state: &mut AppState,
    query: &VimSearchQuery,
    operator: Option<VimOperator>,
) -> bool {
    if query.text.is_empty() {
        return false;
    }
    let text = &state.composer.text;
    let origin = state.composer.cursor.min(text.len());
    let Some((target, _)) = text.match_indices(&query.text).min_by_key(|(start, _)| {
        if query.forward {
            (*start <= origin, *start)
        } else {
            (*start >= origin, usize::MAX - *start)
        }
    }) else {
        return false;
    };
    if let Some(operator) = operator {
        if origin == target {
            return false;
        }
        let mut start = origin.min(target);
        let mut end = origin.max(target);
        let line_start = text[..start]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let ends_at_line_start = end == 0 || text[..end].ends_with('\n');
        let linewise = ends_at_line_start && text[line_start..start].trim().is_empty();
        if linewise {
            start = line_start;
        } else if ends_at_line_start && end > 0 {
            end -= 1;
        }
        if start <= end
            && end <= text.len()
            && text.is_char_boundary(start)
            && text.is_char_boundary(end)
        {
            apply_vim_operator_range(state, operator, start, end, linewise);
            return true;
        }
        false
    } else {
        state.composer.cursor = target;
        true
    }
}

fn apply_vim_search_with_repeat(
    state: &mut AppState,
    query: &VimSearchQuery,
    operator: Option<VimOperator>,
) -> bool {
    let before = state.composer.text.len();
    let applied = apply_vim_search_query(state, query, operator);
    clear_vim_pending(state);
    let Some(operator) = operator else {
        return applied;
    };
    if !applied {
        return false;
    }
    let changed = state.composer.text.len() != before;
    match operator {
        VimOperator::Delete if changed => record_vim_change(
            state,
            VimRepeatBase::Delete(VimRepeatTarget::Search(query.clone())),
            1,
        ),
        VimOperator::Change => begin_vim_change(
            state,
            VimRepeatBase::Change(VimRepeatTarget::Search(query.clone())),
            1,
            changed,
        ),
        VimOperator::Delete | VimOperator::Yank => {}
    }
    true
}

impl AppState {
    pub(crate) fn vim_search_highlight_ranges(&self) -> Vec<(usize, usize)> {
        let query = if let Some(search) = self.vim_search.as_ref() {
            search.query.as_str()
        } else if let Some(search) = self.vim_last_search.as_ref() {
            search.text.as_str()
        } else {
            return Vec::new();
        };
        if query.is_empty() {
            return Vec::new();
        }
        self.composer
            .text
            .match_indices(query)
            .map(|(start, _)| (start, start + query.len()))
            .collect()
    }
}

fn apply_vim_find_target(state: &mut AppState, key: KeyEvent) {
    let Some(motion) = state.vim_find.take() else {
        return;
    };
    let Some(target) = vim_command_char(key) else {
        clear_vim_pending(state);
        return;
    };
    let before = state.composer.text.len();
    let operator = state.vim_operator;
    let mut repeat_change = None;
    if let Some(operator) = operator {
        if let Some((start, end)) = state.composer.vim_find_operator_range(motion, target) {
            apply_vim_operator_range(state, operator, start, end, false);
            match operator {
                VimOperator::Delete if state.composer.text.len() != before => {
                    repeat_change = Some((
                        VimRepeatBase::Delete(VimRepeatTarget::Find { motion, target }),
                        1,
                        true,
                    ));
                }
                VimOperator::Change => {
                    repeat_change = Some((
                        VimRepeatBase::Change(VimRepeatTarget::Find { motion, target }),
                        1,
                        state.composer.text.len() != before,
                    ));
                }
                _ => {}
            }
        }
    } else if let Some(destination) = state.composer.vim_find_destination(motion, target) {
        state.composer.cursor = destination;
    }
    clear_vim_pending(state);
    if let Some((base, count, changed)) = repeat_change {
        match base {
            VimRepeatBase::Delete(_) => record_vim_change(state, base, count),
            VimRepeatBase::Change(_) => begin_vim_change(state, base, count, changed),
            _ => {}
        }
    }
}

fn vim_find_motion(action: Action) -> Option<VimFindMotion> {
    Some(match action {
        Action::VimFindForward => VimFindMotion::Forward,
        Action::VimFindBackward => VimFindMotion::Backward,
        Action::VimTillForward => VimFindMotion::TillForward,
        Action::VimTillBackward => VimFindMotion::TillBackward,
        _ => return None,
    })
}

fn vim_motion(action: Action) -> Option<VimMotion> {
    Some(match action {
        Action::MoveLeft => VimMotion::Left,
        Action::MoveRight => VimMotion::Right,
        Action::Up => VimMotion::Up,
        Action::Down => VimMotion::Down,
        Action::MoveWordRight => VimMotion::WordForward,
        Action::MoveWordLeft => VimMotion::WordBackward,
        Action::VimWordEnd => VimMotion::WordEnd,
        Action::Home => VimMotion::LineStart,
        Action::End => VimMotion::LineEnd,
        Action::VimFirstNonBlank => VimMotion::FirstNonBlank,
        Action::DocumentStart => VimMotion::DocumentStart,
        Action::DocumentEnd => VimMotion::DocumentEnd,
        _ => return None,
    })
}

fn clear_vim_pending(state: &mut AppState) {
    state.vim_operator = None;
    state.vim_text_scope = None;
    state.vim_find = None;
    state.vim_replace_pending = false;
    state.vim_replace_edits.clear();
    state.vim_search = None;
    state.vim_change = None;
    state.vim_count = 0;
    state.vim_count_deadline = None;
    state.vim_operator_count = 1;
}

fn apply_vim_operator_range(
    state: &mut AppState,
    operator: VimOperator,
    start: usize,
    end: usize,
    linewise: bool,
) {
    let end = end.min(state.composer.text.len());
    if start > end
        || !state.composer.text.is_char_boundary(start)
        || !state.composer.text.is_char_boundary(end)
    {
        return;
    }
    match operator {
        VimOperator::Delete => state.composer.delete_range(start, end),
        VimOperator::Yank => {
            state.vim_register = state.composer.text[start..end].to_owned();
            state.vim_register_linewise = linewise;
            state.composer.cursor = start;
        }
        VimOperator::Change => {
            let delete_end = if linewise
                && end > start
                && end < state.composer.text.len()
                && state.composer.text[end - 1..].starts_with('\n')
            {
                end - 1
            } else {
                end
            };
            state.composer.begin_undo_group();
            state.composer.delete_range(start, delete_end);
            state.composer.cursor = start.min(state.composer.text.len());
            state.vim_mode = VimMode::Insert;
        }
    }
}

fn vim_delete_current_line(state: &mut AppState, count: usize) {
    let (start, end) = state.composer.vim_line_with_newline_count(count);
    state.composer.delete_range(start, end);
    state.composer.vim_normalize_cursor();
}

fn vim_change_current_line(state: &mut AppState, count: usize) {
    let (start, end) = state.composer.vim_line_content_range(count);
    state.composer.begin_undo_group();
    state.composer.delete_range(start, end);
    state.composer.cursor = start.min(state.composer.text.len());
    clear_vim_pending(state);
    state.vim_mode = VimMode::Insert;
}

fn vim_yank_current_line(state: &mut AppState, count: usize) {
    let (start, end) = state.composer.vim_line_with_newline_count(count);
    state.vim_register = state.composer.text[start..end].to_owned();
    state.vim_register_linewise = true;
}

fn record_vim_change(state: &mut AppState, action: VimRepeatBase, count: usize) {
    state.vim_last_change = Some(VimChangeRecord {
        steps: vec![VimChangeStep::Base {
            action,
            count: count.clamp(1, 999),
        }],
        changed: true,
    });
}

fn begin_vim_change(state: &mut AppState, action: VimRepeatBase, count: usize, changed: bool) {
    state.vim_change = Some(VimChangeRecord {
        steps: vec![VimChangeStep::Base {
            action,
            count: count.clamp(1, 999),
        }],
        changed,
    });
}

fn append_vim_change_text(state: &mut AppState, text: &str) {
    if text.is_empty() {
        return;
    }
    let Some(change) = state.vim_change.as_mut() else {
        return;
    };
    if let Some(VimChangeStep::Text(existing)) = change.steps.last_mut() {
        existing.push_str(text);
    } else {
        change.steps.push(VimChangeStep::Text(text.to_owned()));
    }
    change.changed = true;
}

pub(super) fn record_vim_inserted_text(state: &mut AppState, text: &str) {
    append_vim_change_text(state, text);
}

fn append_vim_change_editor(state: &mut AppState, action: Action, changed: bool) {
    let Some(change) = state.vim_change.as_mut() else {
        return;
    };
    change.steps.push(VimChangeStep::Editor(action));
    change.changed |= changed;
}

fn finish_vim_change(state: &mut AppState) {
    if let Some(change) = state.vim_change.take()
        && change.changed
    {
        state.vim_last_change = Some(change);
    }
}

fn repeat_last_vim_change(state: &mut AppState) {
    let Some(record) = state.vim_last_change.clone() else {
        clear_vim_pending(state);
        return;
    };
    state.composer.begin_undo_group();
    let mut applied = false;
    for step in &record.steps {
        let ok = match step {
            VimChangeStep::Base { action, count } => apply_vim_repeat_base(state, action, *count),
            VimChangeStep::Text(text) => match state.vim_mode {
                VimMode::Insert => {
                    state.composer.insert_str(text);
                    true
                }
                VimMode::Replace => {
                    vim_replace_text(state, text);
                    true
                }
                VimMode::Normal => false,
            },
            VimChangeStep::Editor(action) => apply_vim_repeat_editor(state, *action),
        };
        if !ok {
            break;
        }
        applied = true;
    }
    let normalize_cursor = matches!(state.vim_mode, VimMode::Insert | VimMode::Replace);
    state.composer.end_undo_group();
    if applied && normalize_cursor {
        state.composer.vim_normalize_cursor();
    }
    state.vim_mode = VimMode::Normal;
    state.vim_replace_edits.clear();
    clear_vim_pending(state);
}

fn apply_vim_repeat_base(state: &mut AppState, base: &VimRepeatBase, count: usize) -> bool {
    match base {
        VimRepeatBase::Delete(target) => {
            apply_vim_repeat_target(state, VimOperator::Delete, target, count)
        }
        VimRepeatBase::Change(target) => {
            let applied = apply_vim_repeat_target(state, VimOperator::Change, target, count);
            if applied {
                state.vim_mode = VimMode::Insert;
            }
            applied
        }
        VimRepeatBase::Insert(target) => {
            apply_vim_repeat_insert(state, *target);
            state.vim_mode = VimMode::Insert;
            true
        }
        VimRepeatBase::EnterReplaceMode => {
            state.vim_mode = VimMode::Replace;
            true
        }
        VimRepeatBase::Replace(ch) => {
            state.vim_mode = VimMode::Normal;
            replace_vim_char_once(state, *ch)
        }
        VimRepeatBase::PasteAfter => {
            let before = state.composer.text.len();
            vim_paste(state, false);
            state.composer.text.len() != before
        }
        VimRepeatBase::PasteBefore => {
            let before = state.composer.text.len();
            vim_paste(state, true);
            state.composer.text.len() != before
        }
    }
}

fn apply_vim_repeat_target(
    state: &mut AppState,
    operator: VimOperator,
    target: &VimRepeatTarget,
    count: usize,
) -> bool {
    let before = state.composer.text.len();
    match target {
        VimRepeatTarget::CharacterForward => {
            state.composer.vim_delete_forward(count);
            if operator == VimOperator::Change {
                state.composer.cursor = state.composer.cursor.min(state.composer.text.len());
                state.vim_mode = VimMode::Insert;
                true
            } else {
                state.composer.text.len() != before
            }
        }
        VimRepeatTarget::CharacterBackward => {
            state.composer.vim_delete_backward(count);
            state.composer.text.len() != before
        }
        VimRepeatTarget::Line => {
            if operator == VimOperator::Delete {
                vim_delete_current_line(state, count);
                state.composer.text.len() != before
            } else {
                vim_change_current_line(state, count);
                state.vim_mode = VimMode::Insert;
                true
            }
        }
        VimRepeatTarget::LineEnd => {
            if operator == VimOperator::Delete {
                state.composer.vim_delete_to_line_end(count);
                state.composer.vim_clamp_cursor();
                state.composer.text.len() != before
            } else {
                state.composer.vim_change_to_line_end(count);
                state.composer.cursor = state.composer.cursor.min(state.composer.text.len());
                state.vim_mode = VimMode::Insert;
                true
            }
        }
        VimRepeatTarget::Motion(motion) => {
            if matches!(*motion, VimMotion::DocumentStart | VimMotion::DocumentEnd) {
                let Some((start, end, linewise)) = vim_buffer_jump_range(state, *motion) else {
                    if operator == VimOperator::Change {
                        state.vim_mode = VimMode::Insert;
                        return true;
                    }
                    return false;
                };
                apply_vim_operator_range(state, operator, start, end, linewise);
                operator == VimOperator::Change || state.composer.text.len() != before
            } else if operator == VimOperator::Change && *motion == VimMotion::WordForward {
                let Some((start, end)) = state.composer.vim_change_word_range_counted(count) else {
                    return false;
                };
                apply_vim_operator_range(state, operator, start, end, false);
                state.vim_mode = VimMode::Insert;
                true
            } else if let Some((start, end, linewise)) =
                state.composer.vim_motion_range_counted(*motion, count)
            {
                apply_vim_operator_range(state, operator, start, end, linewise);
                operator == VimOperator::Change || state.composer.text.len() != before
            } else if operator == VimOperator::Change && *motion == VimMotion::LineEnd {
                state.vim_mode = VimMode::Insert;
                true
            } else {
                false
            }
        }
        VimRepeatTarget::Find { motion, target } => {
            let Some((start, end)) = state.composer.vim_find_operator_range(*motion, *target)
            else {
                return false;
            };
            apply_vim_operator_range(state, operator, start, end, false);
            operator == VimOperator::Change || state.composer.text.len() != before
        }
        VimRepeatTarget::Search(query) => apply_vim_search_query(state, query, Some(operator)),
        VimRepeatTarget::TextObject { scope, object } => {
            let Some((start, end)) = state.composer.vim_text_object_range(*object, *scope) else {
                return false;
            };
            apply_vim_operator_range(state, operator, start, end, false);
            operator == VimOperator::Change || state.composer.text.len() != before
        }
    }
}

fn apply_vim_repeat_insert(state: &mut AppState, target: VimInsertTarget) {
    match target {
        VimInsertTarget::Cursor => {}
        VimInsertTarget::AfterCursor => state.composer.move_right(),
        VimInsertTarget::LineStart => state.composer.vim_move(VimMotion::FirstNonBlank),
        VimInsertTarget::LineEnd => state.composer.move_end(),
        VimInsertTarget::OpenAbove => {
            state.composer.move_home();
            state.composer.insert_newline();
            state.composer.move_up();
        }
        VimInsertTarget::OpenBelow => {
            state.composer.move_end();
            state.composer.insert_newline();
        }
    }
}

fn apply_vim_repeat_editor(state: &mut AppState, action: Action) -> bool {
    match action {
        Action::Backspace => {
            if state.vim_mode == VimMode::Replace {
                vim_replace_backspace(state);
            } else {
                state.composer.backspace();
            }
        }
        Action::DeleteWordBackward => kill_editor_word_left(state),
        Action::DeleteForward => state.composer.delete(),
        Action::DeleteWordForward => kill_editor_word_right(state),
        Action::DeleteToLineStart => kill_editor_to_line_start(state),
        Action::DeleteToLineEnd => kill_editor_to_line_end(state),
        Action::KillWholeLine => kill_editor_whole_line(state),
        Action::Yank => yank_editor_kill_buffer(state),
        Action::MoveLeft => state.composer.move_left(),
        Action::MoveRight => state.composer.move_right(),
        Action::MoveWordLeft => state.composer.move_word_left(),
        Action::MoveWordRight => state.composer.move_word_right(),
        Action::Up => state.composer.move_up(),
        Action::Down => state.composer.move_down(),
        Action::Home => state.composer.move_home(),
        Action::End => state.composer.move_end(),
        Action::DocumentStart => state.composer.cursor = 0,
        Action::DocumentEnd => state.composer.cursor = state.composer.text.len(),
        _ => return false,
    }
    true
}

fn vim_paste(state: &mut AppState, before: bool) {
    if state.vim_register.is_empty() {
        return;
    }
    let register = state.vim_register.clone();
    if state.vim_register_linewise {
        let (line_start, line_end) = state.composer.line_bounds();
        let body = register.strip_suffix('\n').unwrap_or(&register);
        if before {
            let payload = if register.ends_with('\n') {
                register.clone()
            } else {
                format!("{register}\n")
            };
            state.composer.insert_str_at(line_start, &payload);
            state.composer.cursor = line_start;
        } else if line_end < state.composer.text.len() {
            let payload = if register.ends_with('\n') {
                register.clone()
            } else {
                format!("{register}\n")
            };
            state.composer.insert_str_at(line_end + 1, &payload);
            state.composer.cursor = line_end + 1;
        } else {
            let index = state.composer.text.len();
            state.composer.insert_str_at(index, &format!("\n{body}"));
            state.composer.cursor = index + 1;
        }
    } else {
        let cursor = state.composer.cursor;
        let index = if before {
            cursor
        } else if cursor < state.composer.text.len() {
            cursor
                + state.composer.text[cursor..]
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or(0)
        } else {
            cursor
        };
        state.composer.insert_str_at(index, &register);
        state.composer.cursor = index;
    }
}

fn fallback_key(state: &mut AppState, primary: KeyContext, key: KeyEvent) -> Vec<AppAction> {
    match primary {
        KeyContext::Composer | KeyContext::Editor | KeyContext::Chat | KeyContext::Popup => {
            let control = key.modifiers.contains(KeyModifiers::CONTROL);
            let alt = key.modifiers.contains(KeyModifiers::ALT);
            let alt_gr = control && alt;
            if (control || alt) && !alt_gr {
                return Vec::new();
            }
            if let KeyCode::Char(value) = key.code {
                if !value.is_control() {
                    state.composer.insert_str(&value.to_string());
                    append_vim_change_text(state, &value.to_string());
                    state.refresh_popup();
                }
            }
            Vec::new()
        }
        KeyContext::VimNormal
        | KeyContext::VimOperator
        | KeyContext::VimSearch
        | KeyContext::VimTextObject => Vec::new(),
        KeyContext::Approval
        | KeyContext::Prompt
        | KeyContext::UserInput
        | KeyContext::List
        | KeyContext::Agents
        | KeyContext::History
        | KeyContext::Pager => dispatch_legacy(state, primary, key),
        KeyContext::Global => Vec::new(),
    }
}

fn dispatch_legacy(state: &mut AppState, context: KeyContext, key: KeyEvent) -> Vec<AppAction> {
    match context {
        KeyContext::Approval | KeyContext::Prompt | KeyContext::UserInput => {
            state.handle_modal_key(key)
        }
        KeyContext::List | KeyContext::Agents | KeyContext::History | KeyContext::Pager => {
            state.handle_overlay_key(key)
        }
        _ => Vec::new(),
    }
}

fn canonical_pager_key(action: Action) -> Option<KeyEvent> {
    match action {
        Action::Toggle => Some(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE)),
        Action::CopyMarkdown => Some(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE)),
        _ => canonical_legacy_key(action),
    }
}

fn canonical_legacy_key(action: Action) -> Option<KeyEvent> {
    if action == Action::OpenTranscript {
        return Some(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL));
    }
    let code = match action {
        Action::Up => KeyCode::Up,
        Action::Down => KeyCode::Down,
        Action::MoveLeft => KeyCode::Left,
        Action::MoveRight => KeyCode::Right,
        Action::PageUp => KeyCode::PageUp,
        Action::PageDown => KeyCode::PageDown,
        Action::Accept | Action::Submit => KeyCode::Enter,
        Action::Close => KeyCode::Esc,
        Action::Backspace => KeyCode::Backspace,
        Action::Next => KeyCode::Tab,
        Action::Previous => KeyCode::BackTab,
        Action::Top => KeyCode::Char('g'),
        Action::Bottom => KeyCode::Char('G'),
        Action::Toggle => KeyCode::Char(' '),
        Action::Search => KeyCode::Char('/'),
        Action::NextMatch => KeyCode::Char('n'),
        Action::PreviousMatch => KeyCode::Char('N'),
        Action::Copy => KeyCode::Char('y'),
        Action::Approve => KeyCode::Char('y'),
        Action::ApprovePrefix => KeyCode::Char('p'),
        Action::ApproveSession => KeyCode::Char('s'),
        Action::Deny => KeyCode::Char('n'),
        _ => return None,
    };
    Some(KeyEvent::new(code, KeyModifiers::NONE))
}

fn agent_action_key(action: Action) -> Option<KeyEvent> {
    let event = match action {
        Action::NextGroup => KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT),
        Action::PreviousGroup => KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT),
        Action::Resume => KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE),
        Action::NewTask => KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE),
        Action::NewWorktree => KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE),
        Action::Fork => KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE),
        Action::Rename => KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE),
        Action::Stop => KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE),
        Action::Archive => KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
        Action::Delete => KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
        Action::Hide => KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE),
        Action::TogglePin => KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
        Action::ToggleGrouping => KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
        _ => return None,
    };
    Some(event)
}

fn handle_mouse(state: &mut AppState, mouse: MouseEvent) -> Vec<AppAction> {
    let target = state.hit_map.target_at(mouse.column, mouse.row);
    match mouse.kind {
        MouseEventKind::ScrollUp => {
            scroll_at(state, target, -3);
            if matches!(target, Some(HitTarget::Pager | HitTarget::PagerLine(_)))
                && state.overlay.as_ref().is_some_and(|overlay| {
                    overlay.kind == OverlayKind::Transcript
                        && overlay.transcript.as_ref().is_some_and(|transcript| {
                            transcript.cursor == 0 && transcript.scroll == 0
                        })
                })
            {
                return state.load_older_transcript_history();
            }
        }
        MouseEventKind::ScrollDown => scroll_at(state, target, 3),
        MouseEventKind::Moved => hover_at(state, target),
        MouseEventKind::Down(MouseButton::Left) => {
            click_at(state, target, mouse.column, mouse.row, mouse.modifiers)
        }
        MouseEventKind::Drag(MouseButton::Left) => drag_at(state, target, mouse.column),
        _ => {}
    }
    Vec::new()
}

fn scroll_at(state: &mut AppState, target: Option<HitTarget>, amount: isize) {
    if state.has_terminal_pane()
        && matches!(
            target,
            Some(HitTarget::Overlay | HitTarget::Pager | HitTarget::PagerLine(_))
        )
    {
        if let Some(pane) = state
            .overlay
            .as_mut()
            .and_then(|overlay| overlay.terminal.as_mut())
        {
            pane.scroll_by(-amount);
        }
        return;
    }
    match target {
        Some(HitTarget::PopupRow(_)) => {
            state.move_popup(if amount < 0 { -1 } else { 1 });
        }
        Some(HitTarget::OverlayItem(_)) => move_overlay_selection(state, amount),
        Some(HitTarget::PagerLine(_) | HitTarget::Pager) => {
            move_pager_selection(state, amount);
        }
        Some(HitTarget::ModalBackdrop | HitTarget::PromptInput | HitTarget::ConfirmOption(_)) => {}
        _ => {
            if amount < 0 {
                state.scroll_up(amount.unsigned_abs());
            } else {
                state.scroll_down(amount as usize);
            }
        }
    }
}

fn hover_at(state: &mut AppState, target: Option<HitTarget>) {
    match target {
        Some(HitTarget::PopupRow(index)) => {
            if let Some(popup) = state.popup.as_mut() {
                if index < popup.items.len() {
                    popup.selected = index;
                }
            }
        }
        Some(HitTarget::OverlayItem(index)) => {
            if let Some(overlay) = state.overlay.as_mut() {
                if index < overlay.items.len() {
                    if overlay.kind == OverlayKind::AgentCenter {
                        crate::app::agent_center::agent_center_hover_index(overlay, index);
                    } else {
                        overlay.selected = index;
                    }
                }
            }
        }
        Some(HitTarget::ApprovalOption(index)) => {
            if let Some(Modal::Approval(approval)) = state.modals.front_mut() {
                if index < approval.option_count() {
                    approval.selected = index;
                }
            }
        }
        Some(HitTarget::PermissionOption(index)) => {
            if let Some(Modal::Permission(permission)) = state.modals.front_mut() {
                if index < permission.option_count() {
                    permission.selected = index;
                }
            }
        }
        Some(HitTarget::ConfirmOption(index)) => {
            if let Some(Modal::Confirm(confirm)) = state.modals.front_mut() {
                if index < 2 {
                    confirm.selected = index;
                }
            }
        }
        Some(HitTarget::UserInputOption(index)) => {
            if let Some(Modal::UserInput(input)) = state.modals.front_mut() {
                if let Some(question) = input.questions.get(input.index) {
                    if index < question.options.len() {
                        input.selected = index;
                    }
                }
            }
        }
        _ => {}
    }
}

fn click_at(
    state: &mut AppState,
    target: Option<HitTarget>,
    column: u16,
    row: u16,
    modifiers: KeyModifiers,
) {
    match target {
        Some(HitTarget::PopupRow(index)) => hover_at(state, Some(HitTarget::PopupRow(index))),
        Some(HitTarget::OverlayItem(index)) => {
            hover_at(state, Some(HitTarget::OverlayItem(index)));
            state.toggle_status_surface_item(index);
        }
        Some(HitTarget::PagerLine(index)) => {
            let page = state.transcript_page_height.get().max(1);
            let text_x = state.transcript_text_x.get();
            if let Some(overlay) = state.overlay.as_mut() {
                if let Some(transcript) = overlay.transcript.as_mut() {
                    if let Some(line) = transcript.lines.get(index) {
                        let byte = super::transcript_byte_at_display_column(
                            line,
                            usize::from(column.saturating_sub(text_x)),
                        );
                        let point = TranscriptPoint {
                            line: index,
                            column: byte,
                        };
                        if modifiers.contains(KeyModifiers::SHIFT) && transcript.anchor.is_some() {
                            transcript.last_click = None;
                            if let Some((table, row, column)) = transcript
                                .anchor
                                .and_then(|point| super::table::cell_key(&transcript.lines, point))
                                && let Some((other, other_row, other_column)) =
                                    super::table::cell_key(&transcript.lines, point)
                                && table == other
                                && (row, column) != (other_row, other_column)
                            {
                                transcript.selection_unit = TranscriptSelectionUnit::Table;
                            }
                        } else {
                            let clicks = click_count(&mut transcript.last_click, column, row);
                            let table_cell =
                                super::table::cell_key(&transcript.lines, point).is_some();
                            transcript.selection_unit = match clicks {
                                2 => TranscriptSelectionUnit::Word,
                                3 if table_cell => TranscriptSelectionUnit::Table,
                                3 => TranscriptSelectionUnit::Line,
                                _ => TranscriptSelectionUnit::Character,
                            };
                            transcript.anchor = Some(point);
                        }
                        transcript.cursor = index;
                        transcript.cursor_column = byte;
                        transcript.preferred_column = None;
                        if index < transcript.scroll {
                            transcript.scroll = index;
                        } else if index >= transcript.scroll.saturating_add(page) {
                            transcript.scroll = index.saturating_sub(page / 2);
                        }
                    }
                }
            }
        }
        Some(HitTarget::ApprovalOption(index)) => {
            hover_at(state, Some(HitTarget::ApprovalOption(index)));
        }
        Some(HitTarget::PermissionOption(index)) => {
            hover_at(state, Some(HitTarget::PermissionOption(index)));
        }
        Some(HitTarget::ConfirmOption(index)) => {
            hover_at(state, Some(HitTarget::ConfirmOption(index)));
        }
        Some(HitTarget::UserInputOption(index)) => {
            hover_at(state, Some(HitTarget::UserInputOption(index)));
        }
        Some(HitTarget::UserInputCustom) => {
            if let Some(Modal::UserInput(input)) = state.modals.front_mut() {
                input.custom_focus = true;
                input.error = None;
            }
        }
        Some(HitTarget::EmptyLogo) => {
            if state.composer.text.is_empty() {
                state.empty_state_animation.borrow_mut().replay();
            }
        }
        Some(HitTarget::ComposerCell(byte)) => {
            if byte <= state.composer.text.len() && state.composer.text.is_char_boundary(byte) {
                state.composer.cursor = byte;
                state.refresh_popup();
            }
        }
        Some(HitTarget::Composer) => {
            state.composer.cursor = state.composer.text.len();
            state.refresh_popup();
        }
        _ => {}
    }
}

fn drag_at(state: &mut AppState, target: Option<HitTarget>, column: u16) {
    let text_x = state.transcript_text_x.get();
    if let Some(HitTarget::PagerLine(index)) = target {
        if let Some(overlay) = state.overlay.as_mut() {
            if let Some(transcript) = overlay.transcript.as_mut() {
                if let Some(line) = transcript.lines.get(index) {
                    if transcript.anchor.is_none() {
                        transcript.anchor = Some(super::transcript_cursor_point(transcript));
                        transcript.selection_unit = TranscriptSelectionUnit::Character;
                    }
                    transcript.cursor = index;
                    transcript.cursor_column = super::transcript_byte_at_display_column(
                        line,
                        usize::from(column.saturating_sub(text_x)),
                    );
                    transcript.preferred_column = None;
                    super::table::sync_selection_unit(transcript);
                }
            }
        }
    }
}

fn click_count(last_click: &mut Option<(Instant, u16, u16, u8)>, column: u16, row: u16) -> u8 {
    let now = Instant::now();
    let clicks = last_click
        .as_ref()
        .copied()
        .filter(|(at, x, y, _)| {
            now.duration_since(*at) < Duration::from_millis(400) && *x == column && *y == row
        })
        .map_or(1, |(_, _, _, clicks)| clicks % 3 + 1);
    *last_click = Some((now, column, row, clicks));
    clicks
}

fn move_overlay_selection(state: &mut AppState, amount: isize) {
    let Some(overlay) = state.overlay.as_mut() else {
        return;
    };
    if overlay.items.is_empty() {
        return;
    }
    if overlay.kind == OverlayKind::AgentCenter {
        crate::app::agent_center::agent_center_move_selection(overlay, amount);
        return;
    }
    let max = overlay.items.len() - 1;
    overlay.selected = if amount < 0 {
        overlay.selected.saturating_sub(amount.unsigned_abs())
    } else {
        (overlay.selected + amount as usize).min(max)
    };
}

fn move_pager_half_page(state: &mut AppState, forward: bool) {
    let step = (state.transcript_page_height.get().max(2) / 2).max(1);
    let Some(transcript) = state
        .overlay
        .as_mut()
        .and_then(|overlay| overlay.transcript.as_mut())
    else {
        return;
    };
    let max = transcript.lines.len().saturating_sub(1);
    if forward {
        transcript.cursor = (transcript.cursor + step).min(max);
        transcript.scroll = (transcript.scroll + step).min(max);
    } else {
        transcript.cursor = transcript.cursor.saturating_sub(step);
        transcript.scroll = transcript.scroll.saturating_sub(step);
    }
}

fn move_pager_selection(state: &mut AppState, amount: isize) {
    let Some(overlay) = state.overlay.as_mut() else {
        return;
    };
    let Some(transcript) = overlay.transcript.as_mut() else {
        return;
    };
    let max = transcript.lines.len().saturating_sub(1);
    transcript.cursor = if amount < 0 {
        transcript.cursor.saturating_sub(amount.unsigned_abs())
    } else {
        (transcript.cursor + amount as usize).min(max)
    };
    transcript.scroll = transcript.scroll.min(transcript.cursor);
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::RpcTag;
    use crate::app::{AppEvent, ChatItem, ChatItemKind, Overlay, OverlayItem, TranscriptSelection};
    use crate::keymap::BindingSpec;
    use crate::protocol::methods;
    use crate::session::SessionSnapshot;
    use crate::theme;
    use ratatui::layout::Rect;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn state() -> AppState {
        let snapshot = SessionSnapshot {
            session_id: "session-1".to_owned(),
            workspace: "D:\\project".to_owned(),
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
            true,
            true,
            theme::builtin("codex").unwrap(),
            Vec::new(),
            Vec::new(),
            false,
            false,
        )
    }

    fn key(code: KeyCode, modifiers: KeyModifiers) -> AppEvent {
        AppEvent::Terminal(Event::Key(KeyEvent::new(code, modifiers)))
    }

    fn transcript_state(lines: &[&str]) -> AppState {
        let mut state = state();
        state.overlay = Some(Overlay {
            kind: OverlayKind::Transcript,
            title: "Transcript".to_owned(),
            items: Vec::new(),
            selected: 0,
            scroll: 0,
            detail: None,
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: Some(TranscriptSelection {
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
            }),
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        });
        for index in 0..lines.len() {
            state.hit_map.add(
                Rect::new(0, (index + 2) as u16, 40, 1),
                HitTarget::PagerLine(index),
            );
        }
        state
    }

    fn mouse_event(
        kind: MouseEventKind,
        column: u16,
        row: u16,
        modifiers: KeyModifiers,
    ) -> AppEvent {
        AppEvent::Terminal(Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers,
        }))
    }

    #[test]
    fn configured_keymap_drives_semantic_submit_without_legacy_branching() {
        let mut overrides = BTreeMap::new();
        let mut composer = BTreeMap::new();
        composer.insert(
            "submit".to_owned(),
            BindingSpec::Bindings(vec!["ctrl+o".to_owned()]),
        );
        overrides.insert("composer".to_owned(), composer);
        let mut state = state();
        state.keymap = state.keymap.with_overrides(&overrides).unwrap();
        state.composer.set_text("ship it");

        let actions = state.handle(key(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::PersistHistory, AppAction::SendTurn { prompt, .. }] if prompt == "ship it"
        ));
    }

    #[test]
    fn configured_global_action_opens_agent_command_center() {
        let mut overrides = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "open_agents".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        overrides.insert("global".to_owned(), global);
        let mut state = state();
        state.keymap = state.keymap.with_overrides(&overrides).unwrap();

        let actions = state.handle(key(KeyCode::F(12), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::LoadSessionList { append: false, .. }]
        ));
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::AgentCenter)
        );
    }

    #[test]
    fn f2_opens_warnings_and_requests_core_doctor() {
        let mut state = state();
        let actions = state.handle(key(KeyCode::F(2), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Warnings),
                method,
                ..
            }] if *method == methods::DOCTOR
        ));
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::Warnings)
        );
    }

    #[test]
    fn shared_leader_sequences_open_agents_and_transcript_selection() {
        let mut agent_state = state();
        assert!(
            agent_state
                .handle(key(KeyCode::Char('x'), KeyModifiers::CONTROL))
                .is_empty()
        );
        assert!(agent_state.overlay.is_none());
        let actions = agent_state.handle(key(KeyCode::Char('a'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::LoadSessionList { append: false, .. }]
        ));
        assert_eq!(
            agent_state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::AgentCenter)
        );

        let mut selection_state = state();
        assert!(
            selection_state
                .handle(key(KeyCode::Char('x'), KeyModifiers::CONTROL))
                .is_empty()
        );
        assert!(
            selection_state
                .handle(key(KeyCode::Char('['), KeyModifiers::NONE))
                .is_empty()
        );
        let transcript = selection_state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .expect("leader [ opens transcript selection");
        assert!(transcript.anchor.is_some());
    }

    #[test]
    fn chat_permission_shortcuts_step_forward_and_backward() {
        let mut overrides = BTreeMap::new();
        let mut chat = BTreeMap::new();
        chat.insert(
            "next_permission_mode".to_owned(),
            BindingSpec::Bindings(vec!["f8".to_owned()]),
        );
        chat.insert(
            "previous_permission_mode".to_owned(),
            BindingSpec::Bindings(vec!["f7".to_owned()]),
        );
        overrides.insert("chat".to_owned(), chat);
        let mut state = state();
        state.keymap = state.keymap.with_overrides(&overrides).unwrap();
        state.permission = crate::app::ApprovalMode::Ask;

        let actions = state.handle(key(KeyCode::F(8), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SetPermission {
                    mode: crate::app::ApprovalMode::AcceptEdits
                },
                method,
                ..
            }] if *method == methods::PERMISSIONS_SET
        ));

        let actions = state.handle(key(KeyCode::F(7), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::SetPermission {
                    mode: crate::app::ApprovalMode::ReadOnly
                },
                method,
                ..
            }] if *method == methods::PERMISSIONS_SET
        ));
    }

    #[test]
    fn chat_scroll_and_interrupt_aliases_dispatch() {
        let mut overrides = BTreeMap::new();
        let mut chat = BTreeMap::new();
        for (name, binding) in [
            ("scroll_up", "f5"),
            ("scroll_down", "f6"),
            ("interrupt_turn", "f4"),
        ] {
            chat.insert(
                name.to_owned(),
                BindingSpec::Bindings(vec![binding.to_owned()]),
            );
        }
        overrides.insert("chat".to_owned(), chat);
        let mut state = state();
        state.keymap = state.keymap.with_overrides(&overrides).unwrap();
        state.scroll = 2;
        assert!(
            state
                .handle(key(KeyCode::F(5), KeyModifiers::NONE))
                .is_empty()
        );
        assert_eq!(state.scroll, 1);
        assert!(
            state
                .handle(key(KeyCode::F(6), KeyModifiers::NONE))
                .is_empty()
        );
        assert_eq!(state.scroll, 2);

        state.active_turn = Some("turn-1".to_owned());
        let actions = state.handle(key(KeyCode::F(4), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::CancelTurn { turn_id }] if turn_id == "turn-1"
        ));
    }

    #[test]
    fn focus_main_composer_leader_closes_overlay_and_returns_from_side() {
        let mut overlay_state = state();
        let _ = overlay_state.open_overlay(OverlayKind::Warnings);
        assert!(overlay_state.overlay.is_some());
        assert!(
            overlay_state
                .handle(key(KeyCode::Char('x'), KeyModifiers::CONTROL))
                .is_empty()
        );
        assert!(
            overlay_state
                .handle(key(KeyCode::Char('c'), KeyModifiers::NONE))
                .is_empty()
        );
        assert!(overlay_state.overlay.is_none());

        let mut side = state();
        side.snapshot.kind = crate::protocol::SessionKind::Side;
        side.snapshot.parent_session_id = Some("parent-1".to_owned());
        assert!(
            side.handle(key(KeyCode::Char('x'), KeyModifiers::CONTROL))
                .is_empty()
        );
        let actions = side.handle(key(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SwitchSession(parent)] if parent == "parent-1"
        ));
    }

    #[test]
    fn chat_open_presets_leader_opens_the_agent_preset_picker() {
        let mut state = state();
        assert!(
            state
                .handle(key(KeyCode::Char('x'), KeyModifiers::CONTROL))
                .is_empty()
        );
        let actions = state.handle(key(KeyCode::Char('p'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc {
                tag: RpcTag::Overlay(OverlayKind::Agents),
                method,
                ..
            }] if *method == methods::AGENT_LIST
        ));
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::Agents)
        );
    }

    #[test]
    fn skip_question_omits_the_focused_question_and_submits_remaining_answers() {
        let question = |id: &str| crate::protocol::UserQuestion {
            id: id.to_owned(),
            header: String::new(),
            question: format!("question {id}"),
            options: vec![crate::protocol::QuestionOption {
                label: "yes".to_owned(),
                description: String::new(),
            }],
            multiple: false,
            allow_other: false,
        };
        let mut overrides = BTreeMap::new();
        let mut chat = BTreeMap::new();
        chat.insert(
            "skip_question".to_owned(),
            BindingSpec::Bindings(vec!["f9".to_owned()]),
        );
        overrides.insert("chat".to_owned(), chat);
        let mut skip_state = state();
        skip_state.keymap = skip_state.keymap.with_overrides(&overrides).unwrap();
        skip_state
            .modals
            .push_back(Modal::UserInput(crate::app::UserInputModal {
                request_id: "request-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                source: "ask_user".to_owned(),
                title: "Questions".to_owned(),
                questions: vec![question("one"), question("two")],
                index: 0,
                selected: 0,
                selections: vec![vec!["yes".to_owned()], Vec::new()],
                custom: vec![String::new(), String::new()],
                custom_cursors: vec![0, 0],
                skipped: vec![false, false],
                custom_focus: false,
                error: None,
            }));

        assert!(
            skip_state
                .handle(key(KeyCode::F(9), KeyModifiers::NONE))
                .is_empty()
        );
        let input = match skip_state.modals.front().unwrap() {
            Modal::UserInput(input) => input,
            other => panic!("expected user input modal, got {other:?}"),
        };
        assert_eq!(input.index, 1);
        assert!(input.skipped[0]);

        let actions = skip_state.handle(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondUserInput {
                request_id,
                action: crate::protocol::UserInputAction::Submit,
                answers,
            }] if request_id == "request-1"
                && answers.len() == 1
                && answers.get("one").is_none()
                && answers.get("two").is_some()
        ));
        assert!(skip_state.modals.is_empty());

        let mut last = state();
        last.modals
            .push_back(Modal::UserInput(crate::app::UserInputModal {
                request_id: "request-2".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-2".to_owned(),
                source: "ask_user".to_owned(),
                title: "Question".to_owned(),
                questions: vec![question("only")],
                index: 0,
                selected: 0,
                selections: vec![Vec::new()],
                custom: vec![String::new()],
                custom_cursors: vec![0],
                skipped: vec![false],
                custom_focus: false,
                error: None,
            }));
        let actions = last.handle(key(KeyCode::Char(']'), KeyModifiers::CONTROL));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondUserInput {
                request_id,
                action: crate::protocol::UserInputAction::Submit,
                answers,
            }] if request_id == "request-2" && answers.is_empty()
        ));
        assert!(last.modals.is_empty());
    }

    #[test]
    fn clear_terminal_and_configured_toggle_vim_actions_dispatch() {
        let mut state = state();
        let actions = state.handle(key(KeyCode::Char('l'), KeyModifiers::CONTROL));
        assert!(matches!(actions.as_slice(), [AppAction::ClearTerminal]));

        let mut overrides = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "toggle_vim_mode".to_owned(),
            BindingSpec::Bindings(vec!["f6".to_owned()]),
        );
        overrides.insert("global".to_owned(), global);
        state.keymap = state.keymap.with_overrides(&overrides).unwrap();
        assert!(
            state
                .handle(key(KeyCode::F(6), KeyModifiers::NONE))
                .is_empty()
        );
        assert!(state.vim_enabled);
        assert_eq!(state.vim_mode, VimMode::Insert);
        assert!(
            state
                .handle(key(KeyCode::F(6), KeyModifiers::NONE))
                .is_empty()
        );
        assert!(!state.vim_enabled);
    }

    #[test]
    fn raw_output_and_reasoning_effort_shortcuts_match_codex() {
        let mut state = state();
        let actions = state.handle(key(KeyCode::Char('r'), KeyModifiers::ALT));
        assert!(actions.is_empty());
        assert!(state.raw_output);
        let actions = state.handle(key(KeyCode::Char('r'), KeyModifiers::ALT));
        assert!(actions.is_empty());
        assert!(!state.raw_output);

        state.reasoning_effort = "medium".to_owned();
        let actions = state.handle(key(KeyCode::Char('.'), KeyModifiers::ALT));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SetEffort(Some(effort))] if effort == "high"
        ));
        let actions = state.handle(key(KeyCode::Down, KeyModifiers::SHIFT));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SetEffort(Some(effort))] if effort == "medium"
        ));
        let actions = state.handle(key(KeyCode::Char(','), KeyModifiers::ALT));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::SetEffort(Some(effort))] if effort == "low"
        ));
        let actions = state.handle(key(KeyCode::Char(','), KeyModifiers::ALT));
        assert!(actions.is_empty());
        assert_eq!(state.reasoning_effort, "low");
        assert!(state.items.iter().any(|item| matches!(
            &item.kind,
            ChatItemKind::Info(text) if text.contains("lowest level (low)")
        )));

        state.reasoning_effort = "max".to_owned();
        let actions = state.handle(key(KeyCode::Up, KeyModifiers::SHIFT));
        assert!(actions.is_empty());
        assert_eq!(state.reasoning_effort, "max");
    }

    #[test]
    fn popup_enter_completes_before_submitting_and_escape_only_closes_popup() {
        let mut state = state();
        state.composer.set_text("/he");
        state.refresh_popup();
        assert!(state.popup.is_some());
        let actions = state.handle(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(actions.is_empty());
        assert_eq!(state.composer.text, "/help");
        assert!(state.popup.is_none());

        state.composer.set_text("/he");
        state.refresh_popup();
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(state.composer.text, "/he");
        assert!(state.popup.is_none());
    }

    #[test]
    fn mouse_hover_and_click_select_rows_and_drag_selects_transcript() {
        let mut state = state();
        state.overlay = Some(Overlay {
            kind: OverlayKind::Sessions,
            title: "Sessions".to_owned(),
            items: vec![
                OverlayItem {
                    label: "one".to_owned(),
                    detail: String::new(),
                    data: json!({}),
                },
                OverlayItem {
                    label: "two".to_owned(),
                    detail: String::new(),
                    data: json!({}),
                },
            ],
            selected: 0,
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
        });
        state
            .hit_map
            .add(Rect::new(4, 4, 12, 2), HitTarget::OverlayItem(1));
        state.handle(AppEvent::Terminal(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column: 5,
            row: 5,
            modifiers: KeyModifiers::NONE,
        })));
        assert_eq!(state.overlay.as_ref().unwrap().selected, 1);

        state.overlay = Some(Overlay {
            kind: OverlayKind::Transcript,
            title: "Transcript".to_owned(),
            items: Vec::new(),
            selected: 0,
            scroll: 0,
            detail: None,
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: Some(TranscriptSelection {
                lines: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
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
            }),
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        });
        state.hit_map = crate::ui::HitMap::default();
        state
            .hit_map
            .add(Rect::new(0, 2, 20, 1), HitTarget::PagerLine(0));
        state
            .hit_map
            .add(Rect::new(0, 3, 20, 1), HitTarget::PagerLine(2));
        state.handle(AppEvent::Terminal(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 2,
            row: 2,
            modifiers: KeyModifiers::NONE,
        })));
        state.handle(AppEvent::Terminal(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Drag(MouseButton::Left),
            column: 2,
            row: 3,
            modifiers: KeyModifiers::NONE,
        })));
        let transcript = state.overlay.as_ref().unwrap().transcript.as_ref().unwrap();
        assert_eq!(
            transcript.anchor,
            Some(crate::app::TranscriptPoint { line: 0, column: 1 })
        );
        assert_eq!(transcript.cursor, 2);
    }

    #[test]
    fn empty_logo_click_replays_only_with_an_empty_composer() {
        let mut state = state();
        state
            .hit_map
            .add(Rect::new(10, 2, 20, 8), HitTarget::EmptyLogo);
        state.empty_state_animation.borrow_mut().dismiss();
        let click = || {
            AppEvent::Terminal(Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 12,
                row: 4,
                modifiers: KeyModifiers::NONE,
            }))
        };
        state.handle(click());
        assert!(state.empty_state_animation.borrow().is_replaying());

        state.empty_state_animation.borrow_mut().dismiss();
        state.composer.set_text("draft");
        state.handle(click());
        assert!(!state.empty_state_animation.borrow().is_replaying());
    }
    #[test]
    fn altgr_text_is_not_dropped() {
        let mut state = state();
        state.handle(key(
            KeyCode::Char('@'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ));
        assert_eq!(state.composer.text, "@");
    }
    #[test]
    fn composer_arrows_move_cursor_and_insert_in_place() {
        let mut state = state();
        state.composer.set_text("a\u{4f60}b");
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(state.composer.cursor, 4);
        state.handle(key(KeyCode::Char('X'), KeyModifiers::NONE));
        assert_eq!(state.composer.text, "a\u{4f60}Xb");
        assert_eq!(state.composer.cursor, 5);

        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        state.handle(key(KeyCode::Delete, KeyModifiers::NONE));
        assert_eq!(state.composer.text, "a\u{4f60}b");
        state.handle(key(KeyCode::Right, KeyModifiers::NONE));
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(state.composer.text, "ab");
        assert_eq!(state.composer.cursor, 1);
    }

    #[test]
    fn empty_composer_left_opens_agent_center() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(2),
                text: "first".to_owned(),
                attachments: Vec::new(),
            },
        });

        let actions = state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        assert!(!actions.is_empty());
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::AgentCenter)
        );
        assert!(!state.backtrack.active);
    }

    #[test]
    fn left_arrow_preserves_editing_and_active_turns() {
        let mut state = state();
        state.composer.set_text("abc");
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(state.composer.cursor, 2);
        assert!(state.overlay.is_none());
        assert!(!state.backtrack.active);

        state.composer.clear();
        state.active_turn = Some("turn-1".to_owned());
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(2),
                text: "first".to_owned(),
                attachments: Vec::new(),
            },
        });
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::AgentCenter)
        );
        assert!(!state.backtrack.active);
        assert_eq!(state.active_turn.as_deref(), Some("turn-1"));
        state.overlay = None;

        state.active_turn = None;
        state.turn_starting = true;
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!state.turn_starting);
        assert!(state.overlay.is_none());
    }

    #[test]
    fn esc_primes_then_opens_backtrack_and_typing_resets_prime() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(2),
                text: "first".to_owned(),
                attachments: Vec::new(),
            },
        });

        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.backtrack.primed);
        assert!(!state.backtrack.active);
        assert!(state.overlay.is_none());

        state.handle(key(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(!state.backtrack.primed);
        assert_eq!(state.composer.text, "x");

        state.composer.clear();
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.backtrack.primed);
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!state.backtrack.primed);
        assert!(state.backtrack.active);
        assert!(state.overlay.is_some());
    }

    #[test]
    fn empty_composer_left_without_history_opens_agent_center() {
        let mut state = state();
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::AgentCenter)
        );
        assert!(!state.backtrack.active);
    }

    #[test]
    fn composer_codex_navigation_and_word_editing_aliases() {
        let mut state = state();
        state.composer.set_text("alpha beta gamma");
        state.handle(key(KeyCode::Home, KeyModifiers::NONE));
        assert_eq!(state.composer.cursor, 0);
        state.handle(key(KeyCode::Char('f'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 1);
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        state.handle(key(KeyCode::Right, KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 5);
        state.handle(key(KeyCode::Char('f'), KeyModifiers::ALT));
        assert_eq!(state.composer.cursor, 10);
        state.handle(key(KeyCode::Left, KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 6);
        state.handle(key(KeyCode::Char('b'), KeyModifiers::ALT));
        assert_eq!(state.composer.cursor, 0);
        state.handle(key(KeyCode::Char('e'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, state.composer.text.len());
        state.handle(key(KeyCode::Left, KeyModifiers::SUPER));
        assert_eq!(state.composer.cursor, 0);

        state.handle(key(KeyCode::Char('d'), KeyModifiers::ALT));
        assert_eq!(state.composer.text, " beta gamma");
        state.handle(key(KeyCode::Char('d'), KeyModifiers::ALT));
        assert_eq!(state.composer.text, " gamma");
    }

    #[test]
    fn composer_kill_line_shortcuts_preserve_other_lines() {
        let mut state = state();
        state.composer.set_text("one two\nthree\nfour");
        state.composer.cursor = 3;
        state.handle(key(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "one\nthree\nfour");
        assert_eq!(state.composer.cursor, 3);
        state.handle(key(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "onethree\nfour");
        assert_eq!(state.composer.cursor, 3);

        state.composer.set_text("one\ntwo");
        state.composer.cursor = 5;
        state.handle(key(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "one\nwo");
        assert_eq!(state.composer.cursor, 4);
        state.handle(key(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "onewo");
        assert_eq!(state.composer.cursor, 3);
    }

    #[test]
    fn editor_kill_whole_line_and_yank_share_vim_register() {
        let mut overrides = BTreeMap::new();
        let mut editor = BTreeMap::new();
        editor.insert(
            "kill_whole_line".to_owned(),
            BindingSpec::Bindings(vec!["ctrl+shift+u".to_owned()]),
        );
        overrides.insert("editor".to_owned(), editor);

        let mut state = state();
        state.keymap = state.keymap.with_overrides(&overrides).unwrap();
        state.composer.set_text("one\ntwo\nthree\nfour");
        state.composer.cursor = 4;

        state.handle(key(
            KeyCode::Char('u'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ));
        assert_eq!(state.composer.text, "one\nthree\nfour");
        assert_eq!(state.composer.cursor, 4);
        assert_eq!(state.vim_register, "two\n");
        assert!(state.vim_register_linewise);

        state.handle(key(KeyCode::Char('y'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "one\ntwo\nthree\nfour");
        assert_eq!(state.composer.cursor, 8);

        state.composer.clear();
        state.handle(key(KeyCode::Char('y'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "two\n");
        assert_eq!(state.composer.cursor, 4);
    }

    #[test]
    fn editor_ctrl_a_e_cross_line_boundaries() {
        let mut state = state();
        state.composer.set_text("one\ntwo\nthree");

        state.composer.cursor = 4;
        state.handle(key(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 0);

        state.composer.cursor = 7;
        state.handle(key(KeyCode::Char('e'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, state.composer.text.len());

        state.composer.cursor = 5;
        state.handle(key(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 4);

        state.composer.cursor = 6;
        state.handle(key(KeyCode::Char('e'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 7);

        state.handle(key(KeyCode::Home, KeyModifiers::NONE));
        assert_eq!(state.composer.cursor, 4);
        state.handle(key(KeyCode::End, KeyModifiers::NONE));
        assert_eq!(state.composer.cursor, 7);
    }

    #[test]
    fn editor_word_motion_uses_unicode_word_boundaries() {
        let mut state = state();
        state.composer.set_text("alpha你beta");
        state.composer.cursor = state.composer.text.len();

        state.handle(key(KeyCode::Left, KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 8);
        state.handle(key(KeyCode::Left, KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 5);
        state.handle(key(KeyCode::Left, KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 0);

        state.handle(key(KeyCode::Right, KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 5);
        state.handle(key(KeyCode::Right, KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, 8);
        state.handle(key(KeyCode::Right, KeyModifiers::CONTROL));
        assert_eq!(state.composer.cursor, state.composer.text.len());
    }

    #[test]
    fn composer_undo_redo_restore_text_and_cursor() {
        let mut state = state();
        state.composer.set_text("abc");
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        state.handle(key(KeyCode::Char('X'), KeyModifiers::NONE));
        assert_eq!(state.composer.text, "abXc");
        state.handle(key(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "abc");
        assert_eq!(state.composer.cursor, 2);
        state.handle(key(
            KeyCode::Char('z'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ));
        assert_eq!(state.composer.text, "abXc");
        assert_eq!(state.composer.cursor, 3);
    }

    #[test]
    fn f3_opens_transcript_and_starts_search() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("needle one".to_owned()),
        });
        state.handle(key(KeyCode::F(3), KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .expect("transcript overlay");
        assert!(transcript.find_input);

        state.handle(key(KeyCode::Char('n'), KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.find_query, "n");
        assert!(!transcript.matches.is_empty());
    }

    #[test]
    fn select_transcript_enters_keyboard_selection_and_esc_clears_first() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("first line\nsecond line".to_owned()),
        });
        state.handle(key(KeyCode::Char(' '), KeyModifiers::CONTROL));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .expect("transcript overlay");
        let anchor = transcript.anchor.expect("selection anchor");
        assert_eq!(anchor.line, transcript.cursor);
        assert!(
            anchor.line > 0,
            "opening at the latest transcript line starts on a later row"
        );

        state.handle(key(KeyCode::Up, KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.anchor, Some(anchor));
        assert_eq!(transcript.cursor, anchor.line - 1);

        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .expect("first escape keeps the transcript open");
        assert!(transcript.anchor.is_none());
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.overlay.is_none());
    }

    #[test]
    fn select_transcript_copies_the_selected_range_and_is_remappable() {
        let mut overrides = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert(
            "select_transcript".to_owned(),
            BindingSpec::Bindings(vec!["f12".to_owned()]),
        );
        overrides.insert("global".to_owned(), global);

        let mut state = state();
        state.keymap = state.keymap.with_overrides(&overrides).unwrap();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("first line\nsecond line".to_owned()),
        });
        state.handle(key(KeyCode::F(12), KeyModifiers::NONE));
        state.handle(key(KeyCode::Up, KeyModifiers::NONE));
        state.handle(key(KeyCode::Char('y'), KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert!(transcript.anchor.is_none());
        assert!(matches!(
            state.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(message)) if message == "copied transcript selection"
        ));
    }

    #[test]
    fn transcript_mouse_click_units_and_drag_select_exact_text() {
        let mut state = transcript_state(&["alpha beta"]);
        for _ in 0..3 {
            state.handle(mouse_event(
                MouseEventKind::Down(MouseButton::Left),
                2,
                2,
                KeyModifiers::NONE,
            ));
        }
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(
            transcript.anchor,
            Some(crate::app::TranscriptPoint { line: 0, column: 2 })
        );
        assert_eq!(transcript.selection_unit, TranscriptSelectionUnit::Line);
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("alpha beta")
        );

        let mut state = transcript_state(&["alpha beta"]);
        state.handle(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            2,
            2,
            KeyModifiers::NONE,
        ));
        state.handle(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            2,
            2,
            KeyModifiers::NONE,
        ));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.selection_unit, TranscriptSelectionUnit::Word);
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("alpha")
        );

        let mut state = transcript_state(&["alpha beta", "gamma"]);
        state.handle(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            0,
            2,
            KeyModifiers::NONE,
        ));
        state.handle(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            3,
            3,
            KeyModifiers::SHIFT,
        ));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(
            transcript.anchor,
            Some(crate::app::TranscriptPoint { line: 0, column: 0 })
        );
        assert_eq!((transcript.cursor, transcript.cursor_column), (1, 3));
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("alpha beta\ngamm")
        );

        let mut state = transcript_state(&["alpha beta", "gamma"]);
        state.handle(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            0,
            2,
            KeyModifiers::NONE,
        ));
        state.handle(mouse_event(
            MouseEventKind::Drag(MouseButton::Left),
            3,
            3,
            KeyModifiers::NONE,
        ));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("alpha beta\ngamm")
        );
    }

    #[test]
    fn transcript_keyboard_motion_selection_and_line_toggle() {
        let mut state = transcript_state(&["alpha beta", "gamma delta"]);
        state.handle(key(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .transcript
                .as_ref()
                .unwrap()
                .cursor_column,
            1
        );
        state.handle(key(KeyCode::Right, KeyModifiers::CONTROL));
        assert_eq!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .transcript
                .as_ref()
                .unwrap()
                .cursor_column,
            6
        );
        state.handle(key(KeyCode::Char('b'), KeyModifiers::NONE));
        assert_eq!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .transcript
                .as_ref()
                .unwrap()
                .cursor_column,
            0
        );
        state.handle(key(KeyCode::Char(' '), KeyModifiers::CONTROL));
        state.handle(key(KeyCode::Right, KeyModifiers::SHIFT));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(
            transcript.selection_unit,
            TranscriptSelectionUnit::Character
        );
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("al")
        );
        state.handle(key(KeyCode::End, KeyModifiers::SHIFT));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("alpha beta")
        );
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.overlay.is_some());
        assert!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .transcript
                .as_ref()
                .unwrap()
                .anchor
                .is_none()
        );
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.overlay.is_none());

        let mut state = transcript_state(&["alpha", "beta"]);
        state
            .overlay
            .as_mut()
            .unwrap()
            .transcript
            .as_mut()
            .unwrap()
            .cursor = 1;
        state.handle(key(KeyCode::Char('V'), KeyModifiers::SHIFT));
        state.handle(key(KeyCode::Up, KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.selection_unit, TranscriptSelectionUnit::Line);
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("alpha\nbeta")
        );
        state.handle(key(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(
            state.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(message)) if message == "copied transcript selection"
        ));
        state.handle(key(KeyCode::Char('v'), KeyModifiers::NONE));
        assert!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .transcript
                .as_ref()
                .unwrap()
                .anchor
                .is_some()
        );
        state.handle(key(KeyCode::Char('v'), KeyModifiers::NONE));
        assert!(
            state
                .overlay
                .as_ref()
                .unwrap()
                .transcript
                .as_ref()
                .unwrap()
                .anchor
                .is_none()
        );
    }

    #[test]
    fn transcript_table_cell_keyboard_and_triple_click_selection() {
        let lines = [
            "| Left | Right |",
            "|---|---|",
            "| alpha | Beta |",
            "| Gamma | delta |",
        ];
        let mut state = transcript_state(&lines);
        state
            .overlay
            .as_mut()
            .unwrap()
            .transcript
            .as_mut()
            .unwrap()
            .cursor = 2;
        state
            .overlay
            .as_mut()
            .unwrap()
            .transcript
            .as_mut()
            .unwrap()
            .cursor_column = 10;
        state.handle(key(KeyCode::Char('m'), KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.selection_unit, TranscriptSelectionUnit::Table);
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("Beta")
        );
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        state.handle(key(KeyCode::Down, KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("|  |  |\n|---|---|\n| alpha | Beta |\n| Gamma | delta |")
        );
        state.handle(key(KeyCode::Char('m'), KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert!(transcript.anchor.is_none());
        assert_eq!(
            transcript.selection_unit,
            TranscriptSelectionUnit::Character
        );

        let mut state = transcript_state(&lines);
        for _ in 0..3 {
            state.handle(mouse_event(
                MouseEventKind::Down(MouseButton::Left),
                2,
                4,
                KeyModifiers::NONE,
            ));
        }
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.selection_unit, TranscriptSelectionUnit::Table);
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("alpha")
        );
        state.handle(mouse_event(
            MouseEventKind::Drag(MouseButton::Left),
            10,
            4,
            KeyModifiers::NONE,
        ));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(
            super::super::transcript_selected_text(transcript).as_deref(),
            Some("|  |  |\n|---|---|\n| alpha | Beta |")
        );
    }

    #[test]
    fn focus_activity_opens_the_latest_tool_block_with_details() {
        let mut state = state();
        state.items = vec![
            ChatItem {
                kind: ChatItemKind::User {
                    seq: Some(1),
                    text: "run it".to_owned(),
                    attachments: Vec::new(),
                },
            },
            ChatItem {
                kind: ChatItemKind::Tool(crate::app::ToolCell {
                    call_id: "call-1".to_owned(),
                    name: "shell".to_owned(),
                    args: "{\"cmd\":\"echo ok\"}".to_owned(),
                    summary: "echo ok".to_owned(),
                    output: "ok".to_owned(),
                    diff: None,
                    status: crate::app::ToolStatus::Ok,
                    expanded: false,
                }),
            },
        ];

        state.handle(key(KeyCode::F(4), KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .expect("transcript overlay");
        assert!(transcript.detailed);
        let marked = transcript
            .marked_block
            .and_then(|index| transcript.blocks.get(index))
            .expect("focused activity block");
        assert!(marked.label.starts_with("Tool "));
        assert_eq!(transcript.cursor, marked.start_line);
        assert!(
            transcript.lines[transcript.cursor..=marked.end_line]
                .iter()
                .any(|line| line.contains("output: ok"))
        );

        state.handle(key(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(matches!(
            state.items.last().map(|item| &item.kind),
            Some(ChatItemKind::Info(message)) if message.contains("copied Tool shell")
        ));
    }

    #[test]
    fn inline_activity_focus_toggles_expands_navigates_and_releases_input() {
        let mut state = state();
        let tool = |call_id: &str| ChatItem {
            kind: ChatItemKind::Tool(crate::app::ToolCell {
                call_id: call_id.to_owned(),
                name: "shell".to_owned(),
                args: "echo ok".to_owned(),
                summary: "echo ok".to_owned(),
                output: "ok".to_owned(),
                diff: None,
                status: crate::app::ToolStatus::Ok,
                expanded: false,
            }),
        };
        state.items = vec![
            ChatItem {
                kind: ChatItemKind::User {
                    seq: Some(1),
                    text: "run it".to_owned(),
                    attachments: Vec::new(),
                },
            },
            tool("call-1"),
            ChatItem {
                kind: ChatItemKind::Reasoning("checking".to_owned()),
            },
            tool("call-2"),
            ChatItem {
                kind: ChatItemKind::Info("subagent completed: abc".to_owned()),
            },
        ];

        state.handle(key(KeyCode::F(4), KeyModifiers::NONE));
        assert!(state.overlay.is_some());
        assert_eq!(state.focused_activity, Some(4));
        assert!(!state.focused_activity_expanded);
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.overlay.is_none());

        state.handle(key(KeyCode::F(4), KeyModifiers::NONE));
        assert!(state.overlay.is_none());
        assert_eq!(state.focused_activity, None);

        state.handle(key(KeyCode::F(4), KeyModifiers::NONE));
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(state.focused_activity, Some(4));
        assert!(!state.focused_activity_expanded);

        state.handle(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(state.focused_activity_expanded);
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        assert!(!state.focused_activity_expanded);
        state.handle(key(KeyCode::Right, KeyModifiers::NONE));
        assert!(state.focused_activity_expanded);
        state.handle(key(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(state.focused_activity, Some(3));
        assert!(!state.focused_activity_expanded);
        state.handle(key(KeyCode::Home, KeyModifiers::NONE));
        assert_eq!(state.focused_activity, Some(1));
        state.handle(key(KeyCode::PageDown, KeyModifiers::NONE));
        assert_eq!(state.focused_activity, Some(4));
        state.handle(key(KeyCode::End, KeyModifiers::NONE));
        assert_eq!(state.focused_activity, Some(4));
        state.handle(key(KeyCode::PageUp, KeyModifiers::NONE));
        assert_eq!(state.focused_activity, Some(1));
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(state.focused_activity, None);

        state.handle(key(KeyCode::F(4), KeyModifiers::NONE));
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(state.focused_activity, Some(4));
        state.handle(key(KeyCode::Char('x'), KeyModifiers::NONE));
        assert_eq!(state.focused_activity, None);
        assert_eq!(state.composer.text, "x");
    }

    #[test]
    fn shortcut_overlay_toggles_closed_with_the_configured_binding() {
        let mut state = state();
        state.handle(key(KeyCode::Char('?'), KeyModifiers::SHIFT));
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::Help)
        );
        state.handle(key(KeyCode::Char('?'), KeyModifiers::SHIFT));
        assert!(state.overlay.is_none());

        let mut overrides = BTreeMap::new();
        let mut composer = BTreeMap::new();
        composer.insert(
            "toggle_shortcuts".to_owned(),
            BindingSpec::Bindings(vec!["f6".to_owned()]),
        );
        overrides.insert("composer".to_owned(), composer);
        state.keymap = state.keymap.with_overrides(&overrides).unwrap();
        state.handle(key(KeyCode::F(6), KeyModifiers::NONE));
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::Help)
        );
        state.handle(key(KeyCode::F(6), KeyModifiers::NONE));
        assert!(state.overlay.is_none());
    }

    #[test]
    fn pager_half_page_shortcuts_move_the_transcript_cursor() {
        let mut state = state();
        for index in 0..60 {
            state.items.push(ChatItem {
                kind: ChatItemKind::Assistant(format!("line {index}")),
            });
        }
        state.open_transcript();
        let transcript = state
            .overlay
            .as_mut()
            .and_then(|overlay| overlay.transcript.as_mut())
            .unwrap();
        transcript.cursor = 40;
        transcript.scroll = 20;

        state.handle(key(KeyCode::Char('u'), KeyModifiers::CONTROL));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.cursor, 30);
        assert_eq!(transcript.scroll, 10);

        state.handle(key(KeyCode::Char('d'), KeyModifiers::CONTROL));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.cursor, 40);
        assert_eq!(transcript.scroll, 20);

        state.transcript_page_height.set(7);
        let transcript = state
            .overlay
            .as_mut()
            .and_then(|overlay| overlay.transcript.as_mut())
            .unwrap();
        transcript.cursor = 30;
        transcript.scroll = 20;
        state.handle(key(KeyCode::Char('d'), KeyModifiers::CONTROL));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.cursor, 33);
        assert_eq!(transcript.scroll, 23);
        state.handle(key(KeyCode::Char('u'), KeyModifiers::CONTROL));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.cursor, 30);
        assert_eq!(transcript.scroll, 20);
        state.handle(key(KeyCode::PageDown, KeyModifiers::NONE));
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .unwrap();
        assert_eq!(transcript.cursor, 37);
        assert_eq!(transcript.scroll, 30);
    }

    #[test]
    fn history_search_left_right_edit_filter_in_place() {
        let mut state = state();
        state.history = vec!["alpha".to_owned(), "beta".to_owned()];
        state.composer.set_text("/history");
        state.handle(key(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(
            state.overlay.as_ref().map(|overlay| overlay.kind),
            Some(OverlayKind::History)
        );
        assert_eq!(state.overlay.as_ref().unwrap().selected, 1);
        state.handle(key(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(state.overlay.as_ref().unwrap().selected, 0);
        state.handle(key(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert_eq!(state.overlay.as_ref().unwrap().selected, 1);
        state.handle(key(KeyCode::Char('a'), KeyModifiers::NONE));
        state.handle(key(KeyCode::Char('b'), KeyModifiers::NONE));
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        state.handle(key(KeyCode::Char('x'), KeyModifiers::NONE));
        let overlay = state.overlay.as_ref().unwrap();
        assert_eq!(overlay.filter, "axb");
        assert_eq!(overlay.filter_cursor, 2);

        state.handle(key(KeyCode::Home, KeyModifiers::NONE));
        state.handle(key(KeyCode::Delete, KeyModifiers::NONE));
        assert_eq!(state.overlay.as_ref().unwrap().filter, "xb");
        state.handle(key(KeyCode::End, KeyModifiers::NONE));
        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(state.overlay.as_ref().unwrap().filter, "x");
        assert_eq!(state.overlay.as_ref().unwrap().filter_cursor, 1);
    }

    #[test]
    fn inline_history_search_steps_unique_matches_and_restores_draft() {
        use crate::app::HistorySearchStatus;

        let mut state = state();
        state.history = vec![
            "older build".to_owned(),
            "other".to_owned(),
            "newer build".to_owned(),
            "newer build".to_owned(),
            "build test".to_owned(),
        ];
        state.composer.set_text("draft");
        state.composer.insert_str("!");
        state.composer.cursor = 2;

        state.handle(key(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert!(state.overlay.is_none());
        let search = state.history_search.as_ref().expect("inline search");
        assert_eq!(search.status, HistorySearchStatus::Idle);
        assert_eq!(state.composer.text, "draft!");
        assert_eq!(state.composer.cursor, 2);

        for ch in "build".chars() {
            state.handle(key(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        assert_eq!(state.composer.text, "build test");
        assert_eq!(
            state.history_search.as_ref().unwrap().status,
            HistorySearchStatus::Match
        );
        assert_eq!(state.history_search_highlight_ranges(), vec![(0, 5)]);

        state.handle(key(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "newer build");
        state.handle(key(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "older build");
        assert_eq!(state.history_search_highlight_ranges(), vec![(6, 11)]);
        state.handle(key(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "older build");

        state.handle(key(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "newer build");
        state.handle(key(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "build test");
        state.handle(key(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert_eq!(state.composer.text, "build test");

        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.history_search.is_none());
        assert_eq!(state.composer.text, "draft!");
        assert_eq!(state.composer.cursor, 2);
        state.composer.undo();
        assert_eq!(state.composer.text, "draft");
    }

    #[test]
    fn inline_history_search_keeps_no_match_open_and_accepts_only_a_match() {
        use crate::app::HistorySearchStatus;

        let mut state = state();
        state.history = vec!["build now".to_owned(), "fix build".to_owned()];
        state.composer.set_text("draft");
        state.handle(key(KeyCode::Char('r'), KeyModifiers::CONTROL));
        state.handle(AppEvent::Terminal(Event::Paste("zz".to_owned())));
        assert_eq!(state.history_search.as_ref().unwrap().query, "zz");
        assert_eq!(
            state.history_search.as_ref().unwrap().status,
            HistorySearchStatus::NoMatch
        );
        assert_eq!(state.composer.text, "draft");
        state.handle(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(state.history_search.is_some());

        state.handle(key(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(
            state.history_search.as_ref().unwrap().status,
            HistorySearchStatus::Idle
        );
        assert_eq!(state.composer.text, "draft");
        for ch in "build".chars() {
            state.handle(key(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        assert_eq!(state.composer.text, "fix build");
        state.handle(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(state.history_search.is_none());
        assert!(state.overlay.is_none());
        assert_eq!(state.composer.text, "fix build");
    }

    #[test]
    fn ctrl_c_cancels_inline_history_search_without_clearing_draft() {
        let mut state = state();
        state.history = vec!["build".to_owned()];
        state.composer.set_text("keep this");
        state.handle(key(KeyCode::Char('r'), KeyModifiers::CONTROL));
        state.handle(key(KeyCode::Char('b'), KeyModifiers::NONE));
        assert_eq!(state.composer.text, "build");
        state.handle(key(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(state.history_search.is_none());
        assert_eq!(state.composer.text, "keep this");
        assert!(state.items.is_empty());
    }

    #[test]
    fn pager_mouse_scroll_at_top_requests_older_history_once() {
        let mut state = state();
        state.items = vec![
            ChatItem {
                kind: ChatItemKind::User {
                    seq: Some(3),
                    text: "recent".to_owned(),
                    attachments: Vec::new(),
                },
            },
            ChatItem {
                kind: ChatItemKind::Assistant("reply".to_owned()),
            },
        ];
        state.open_transcript();
        state.history_next_cursor = Some("item_recent".to_owned());
        state
            .hit_map
            .add(ratatui::layout::Rect::new(0, 2, 20, 4), HitTarget::Pager);
        let scroll = || {
            AppEvent::Terminal(Event::Mouse(MouseEvent {
                kind: MouseEventKind::ScrollUp,
                column: 2,
                row: 2,
                modifiers: KeyModifiers::NONE,
            }))
        };
        let actions = state.handle(scroll());
        assert!(matches!(
            actions.as_slice(),
            [AppAction::Rpc { tag: crate::app::RpcTag::HistoryOlder, method, params }]
                if *method == crate::protocol::methods::SESSION_ITEM_LIST
                    && params["cursor"] == "item_recent"
        ));
        assert!(state.backtrack.loading_older);
        assert!(state.handle(scroll()).is_empty());
    }

    fn vim_state(text: &str, cursor: usize) -> AppState {
        let mut state = state();
        state.vim_enabled = true;
        state.vim_mode = VimMode::Normal;
        state.composer.set_text(text);
        state.composer.cursor = cursor;
        state
    }

    fn send_keys(state: &mut AppState, keys: &str) {
        for ch in keys.chars() {
            let code = match ch {
                '\x1b' => KeyCode::Esc,
                '\n' => KeyCode::Enter,
                other => KeyCode::Char(other),
            };
            state.handle(key(code, KeyModifiers::NONE));
        }
    }

    #[test]
    fn vim_operators_cover_motions_text_objects_register_and_undo() {
        let mut state = vim_state("one two three", 0);
        send_keys(&mut state, "dw");
        assert_eq!(state.composer.text, "two three");
        assert_eq!(state.vim_mode, VimMode::Normal);

        let mut state = vim_state("alpha beta gamma", 7);
        send_keys(&mut state, "ciwX\x1b");
        assert_eq!(state.composer.text, "alpha X gamma");
        assert_eq!(state.vim_mode, VimMode::Normal);
        send_keys(&mut state, "u");
        assert_eq!(state.composer.text, "alpha beta gamma");

        let mut state = vim_state("alpha beta gamma", 7);
        send_keys(&mut state, "daw");
        assert_eq!(state.composer.text, "alpha gamma");

        let mut state = vim_state("call(alpha, beta)", 6);
        send_keys(&mut state, "yi(");
        assert_eq!(state.vim_register, "alpha, beta");
        assert!(!state.vim_register_linewise);
        send_keys(&mut state, "0P");
        assert_eq!(state.composer.text, "alpha, betacall(alpha, beta)");

        let mut state = vim_state("one\ntwo", 0);
        send_keys(&mut state, "yyGp");
        assert_eq!(state.composer.text, "one\ntwo\none");
        assert!(state.vim_register_linewise);

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "d\x1bx");
        assert_eq!(state.composer.text, "bc");
        assert!(state.vim_operator.is_none());

        let mut state = vim_state("one\ntwo", 1);
        send_keys(&mut state, "D");
        assert_eq!(state.composer.text, "o\ntwo");
        assert_eq!(state.composer.cursor, 0);

        let mut state = vim_state("one\ntwo", 1);
        send_keys(&mut state, "CX\x1b");
        assert_eq!(state.composer.text, "oX\ntwo");

        let mut state = vim_state("one\ntwo", 1);
        send_keys(&mut state, "Yp");
        assert_eq!(state.composer.text, "one\none\ntwo");
    }

    #[test]
    fn vim_text_objects_handle_cjk_nested_pairs_and_empty_quotes() {
        let mut state = vim_state("你好 世界 test", 7);
        send_keys(&mut state, "diw");
        assert_eq!(state.composer.text, "你好  test");

        let mut state = vim_state("outer(inner(keep) tail)", 14);
        send_keys(&mut state, "di(");
        assert_eq!(state.composer.text, "outer(inner() tail)");

        let mut state = vim_state("let s = \"a\\\"b\";", 10);
        send_keys(&mut state, "di\"");
        assert_eq!(state.composer.text, "let s = \"\";");

        let mut state = vim_state("foo = \"\"", 7);
        send_keys(&mut state, "ci\"x\x1b");
        assert_eq!(state.composer.text, "foo = \"x\"");
        assert_eq!(state.vim_mode, VimMode::Normal);
    }

    #[test]
    fn vim_counts_apply_to_motions_operators_and_line_edits() {
        let mut state = vim_state("one two three four", 0);
        send_keys(&mut state, "3w2b");
        assert_eq!(state.composer.text, "one two three four");
        assert_eq!(state.composer.cursor, 4);

        let mut state = vim_state("one two three four", 0);
        send_keys(&mut state, "3e");
        assert_eq!(state.composer.cursor, 12);

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "02x");
        assert_eq!(state.composer.text, "c");

        let mut state = vim_state("one two three four", 0);
        send_keys(&mut state, "3dw");
        assert_eq!(state.composer.text, "four");
        assert_eq!(state.composer.cursor, 0);

        let mut state = vim_state("one two three four", 0);
        send_keys(&mut state, "d3w");
        assert_eq!(state.composer.text, "four");

        let mut state = vim_state("one two three four five six seven", 0);
        send_keys(&mut state, "2d3w");
        assert_eq!(state.composer.text, "seven");

        let mut state = vim_state("a\nb c", 0);
        send_keys(&mut state, "d2w");
        assert_eq!(state.composer.text, "c");

        let mut state = vim_state("abc\n\ntail", 0);
        send_keys(&mut state, "ld2$");
        assert_eq!(state.composer.text, "a\ntail");
        assert_eq!(state.composer.cursor, 1);

        let mut state = vim_state("one two three four", 0);
        send_keys(&mut state, "2cw");
        assert_eq!(state.composer.text, " three four");
        assert_eq!(state.vim_mode, VimMode::Insert);

        let mut state = vim_state("one two three", 0);
        send_keys(&mut state, "2ye");
        assert_eq!(state.composer.text, "one two three");
        assert_eq!(state.vim_register, "one two");
        assert!(!state.vim_register_linewise);

        let mut state = vim_state("a\nb\nc", 0);
        send_keys(&mut state, "2dd");
        assert_eq!(state.composer.text, "c");

        let mut state = vim_state("a\nb\nc", 0);
        send_keys(&mut state, "2yy");
        assert_eq!(state.vim_register, "a\nb\n");
        assert!(state.vim_register_linewise);

        let mut state = vim_state("a\nb\nc", 0);
        send_keys(&mut state, "2cc");
        assert_eq!(state.composer.text, "\nc");
        assert_eq!(state.vim_mode, VimMode::Insert);

        for (text, cursor, command, expected, expected_cursor) in [
            ("abc", 0, "2x", "c", 0),
            ("abc", 2, "2X", "c", 0),
            ("ab\ncd\nef", 0, "2D", "\nef", 0),
        ] {
            let mut state = vim_state(text, cursor);
            send_keys(&mut state, command);
            assert_eq!(state.composer.text, expected, "{command}");
            assert_eq!(state.composer.cursor, expected_cursor, "{command}");
        }
    }

    #[test]
    fn vim_find_and_till_are_line_local_and_work_with_operators() {
        let mut state = vim_state("alpha beta\nbeta", 0);
        send_keys(&mut state, "fb");
        assert_eq!(state.composer.cursor, 6);
        send_keys(&mut state, "Fa");
        assert_eq!(state.composer.cursor, 4);
        send_keys(&mut state, "fz");
        assert_eq!(state.composer.cursor, 4);

        let text = "abcrdef";
        for (motion, cursor, destination, range) in [
            ("fr", 0, 3, 0..4),
            ("tr", 0, 2, 0..3),
            ("Fb", 3, 1, 1..3),
            ("Tb", 3, 2, 2..3),
        ] {
            let mut state = vim_state(text, cursor);
            send_keys(&mut state, motion);
            assert_eq!(state.composer.text, text, "{motion}");
            assert_eq!(state.composer.cursor, destination, "{motion}");

            for operator in ['c', 'd', 'y'] {
                let mut state = vim_state(text, cursor);
                send_keys(&mut state, &format!("{operator}{motion}"));
                let expected = if operator == 'y' {
                    text.to_owned()
                } else {
                    format!("{}{}", &text[..range.start], &text[range.end..])
                };
                assert_eq!(state.composer.text, expected, "{operator}{motion}");
                assert_eq!(state.composer.cursor, range.start, "{operator}{motion}");
                assert_eq!(
                    state.vim_mode,
                    if operator == 'c' {
                        VimMode::Insert
                    } else {
                        VimMode::Normal
                    },
                    "{operator}{motion}"
                );
                if operator == 'y' {
                    assert_eq!(
                        state.vim_register,
                        &text[range.clone()],
                        "{operator}{motion}"
                    );
                }
            }
        }

        let mut state = vim_state("\nabc", 0);
        send_keys(&mut state, "fx");
        assert_eq!(state.composer.text, "\nabc");
        assert_eq!(state.composer.cursor, 0);

        for motion in ["f", "F", "t", "T"] {
            for operator in ["", "c", "d", "y"] {
                let mut state = vim_state("abc\nz", 1);
                send_keys(&mut state, &format!("{operator}{motion}z"));
                assert_eq!(state.composer.text, "abc\nz", "{operator}{motion}z");
                assert_eq!(state.composer.cursor, 1, "{operator}{motion}z");
                assert_eq!(state.vim_mode, VimMode::Normal, "{operator}{motion}z");
                send_keys(&mut state, &format!("{operator}{motion}\x1b"));
                assert!(state.vim_operator.is_none(), "{operator}{motion} esc");
                assert!(state.vim_find.is_none(), "{operator}{motion} esc");
            }
        }

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "ctb");
        assert_eq!(state.composer.text, "bc");
        assert_eq!(state.vim_mode, VimMode::Insert);

        let mut state = vim_state("abc", 2);
        send_keys(&mut state, "cTb");
        assert_eq!(state.composer.text, "abc");
        assert_eq!(state.vim_mode, VimMode::Insert);

        let mut state = vim_state("你好 世界", 0);
        send_keys(&mut state, "f好");
        assert_eq!(state.composer.cursor, 3);
    }

    #[test]
    fn vim_find_and_till_use_configured_codex_binding_names() {
        let mut overrides = BTreeMap::new();
        let mut normal = BTreeMap::new();
        normal.insert(
            "find_forward".to_owned(),
            BindingSpec::Bindings(vec!["z".to_owned()]),
        );
        overrides.insert("vim_normal".to_owned(), normal);
        let mut operator = BTreeMap::new();
        operator.insert(
            "motion_find_forward".to_owned(),
            BindingSpec::Bindings(vec!["q".to_owned()]),
        );
        overrides.insert("vim_operator".to_owned(), operator);

        let mut state = vim_state("alpha beta", 0);
        state.keymap = crate::keymap::RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        send_keys(&mut state, "zb");
        assert_eq!(state.composer.cursor, 6);

        let mut state = vim_state("alpha beta", 0);
        state.keymap = crate::keymap::RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        send_keys(&mut state, "dqb");
        assert_eq!(state.composer.text, "eta");
    }

    #[test]
    fn vim_count_expires_and_invalid_input_clears_pending_state() {
        let mut state = vim_state("one two three", 0);
        send_keys(&mut state, "2");
        state.vim_count_deadline =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
        send_keys(&mut state, "dw");
        assert_eq!(state.composer.text, "two three");

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "2z");
        assert_eq!(state.vim_count, 0);
        assert_eq!(state.vim_count_deadline, None);
        assert!(state.vim_find.is_none());
    }

    #[test]
    fn vim_replace_and_substitute_commands_follow_codex_semantics() {
        let mut state = vim_state("a👩c", 1);
        send_keys(&mut state, "rZ");
        assert_eq!(state.composer.text, "aZc");
        assert_eq!(state.composer.cursor, 1);
        assert_eq!(state.vim_mode, VimMode::Normal);

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "r\n");
        assert_eq!(state.composer.text, "\nbc");
        assert_eq!(state.composer.cursor, 1);
        assert_eq!(state.vim_mode, VimMode::Normal);

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "r\x1b");
        assert_eq!(state.composer.text, "abc");
        assert!(!state.vim_replace_pending);

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "2s");
        assert_eq!(state.composer.text, "c");
        assert_eq!(state.composer.cursor, 0);
        assert_eq!(state.vim_mode, VimMode::Insert);

        let mut state = vim_state("", 0);
        send_keys(&mut state, "2s");
        assert_eq!(state.composer.text, "");
        assert_eq!(state.vim_mode, VimMode::Insert);

        let mut state = vim_state("abc\ndef", 1);
        send_keys(&mut state, "Snew\x1b");
        assert_eq!(state.composer.text, "new\ndef");
        assert_eq!(state.composer.cursor, 2);
        assert_eq!(state.vim_mode, VimMode::Normal);

        let mut state = vim_state("abc\ndef\nghi", 1);
        send_keys(&mut state, "2Snew\x1b");
        assert_eq!(state.composer.text, "new\nghi");
        assert_eq!(state.composer.cursor, 2);
        assert_eq!(state.vim_mode, VimMode::Normal);
    }

    #[test]
    fn vim_replace_mode_overwrites_appends_pastes_and_restores_backspace() {
        let mut state = vim_state("abcd", 0);
        send_keys(&mut state, "RXY");
        assert_eq!(state.composer.text, "XYcd");
        assert_eq!(state.composer.cursor, 2);
        assert_eq!(state.vim_mode, VimMode::Replace);

        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(state.composer.text, "Xbcd");
        assert_eq!(state.composer.cursor, 1);
        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(state.composer.text, "abcd");
        assert_eq!(state.composer.cursor, 0);
        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(state.composer.text, "abcd");

        send_keys(&mut state, "\x1b");
        assert_eq!(state.vim_mode, VimMode::Normal);
        assert!(state.vim_replace_edits.is_empty());

        let mut state = vim_state("abcd", 0);
        send_keys(&mut state, "RXY");
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(state.composer.text, "Ycd");
        assert_eq!(state.composer.cursor, 0);

        let mut state = vim_state("abc", 3);
        send_keys(&mut state, "RXY");
        assert_eq!(state.composer.text, "abcXY");
        assert_eq!(state.composer.cursor, 5);
        send_keys(&mut state, "\x1b");
        assert_eq!(state.composer.cursor, 4);

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "R");
        state.handle(key(KeyCode::Enter, KeyModifiers::SHIFT));
        send_keys(&mut state, "X");
        assert_eq!(state.composer.text, "\nXc");
        assert_eq!(state.composer.cursor, 2);
        assert_eq!(state.vim_mode, VimMode::Replace);

        let mut state = vim_state("abcd", 0);
        send_keys(&mut state, "R");
        state.handle(AppEvent::Terminal(crossterm::event::Event::Paste(
            "XY".to_owned(),
        )));
        assert_eq!(state.composer.text, "XYcd");
        assert_eq!(state.composer.cursor, 2);
        assert_eq!(state.vim_mode, VimMode::Replace);
    }

    #[test]
    fn vim_replace_mode_undoes_as_one_group() {
        let mut state = vim_state("abcd", 0);
        send_keys(&mut state, "RXY\x1bu");
        assert_eq!(state.composer.text, "abcd");
        assert_eq!(state.vim_mode, VimMode::Normal);
    }

    #[test]
    fn vim_search_wraps_repeats_and_reuses_the_last_query() {
        let mut state = vim_state("one two one two", 0);
        send_keys(&mut state, "/two\n");
        assert_eq!(state.composer.cursor, 4);
        assert_eq!(
            state.vim_last_search,
            Some(VimSearchQuery {
                text: "two".to_owned(),
                forward: true,
            })
        );
        assert!(state.vim_search.is_none());

        send_keys(&mut state, "n");
        assert_eq!(state.composer.cursor, 12);
        send_keys(&mut state, "n");
        assert_eq!(state.composer.cursor, 4);
        send_keys(&mut state, "N");
        assert_eq!(state.composer.cursor, 12);

        send_keys(&mut state, "?one\n");
        assert_eq!(state.composer.cursor, 8);
        send_keys(&mut state, "n");
        assert_eq!(state.composer.cursor, 0);
        send_keys(&mut state, "N");
        assert_eq!(state.composer.cursor, 8);

        send_keys(&mut state, "/\n");
        assert_eq!(state.composer.cursor, 0);
        assert_eq!(state.vim_search_highlight_ranges(), vec![(0, 3), (8, 11)]);
    }

    #[test]
    fn vim_search_edits_query_and_cancels_empty_input() {
        let mut state = vim_state("one two", 0);
        send_keys(&mut state, "d/");
        assert!(state.vim_operator.is_some());
        assert!(state.vim_search.is_some());
        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        assert!(state.vim_operator.is_none());
        assert!(state.vim_search.is_none());
        assert_eq!(state.composer.text, "one two");

        send_keys(&mut state, "/");
        state.handle(AppEvent::Terminal(crossterm::event::Event::Paste(
            "tw".to_owned(),
        )));
        state.handle(key(KeyCode::Home, KeyModifiers::NONE));
        send_keys(&mut state, "o");
        state.handle(key(KeyCode::Right, KeyModifiers::NONE));
        state.handle(key(KeyCode::Delete, KeyModifiers::NONE));
        send_keys(&mut state, "wo");
        let search = state.vim_search.as_ref().expect("active search");
        assert_eq!(search.query, "otwo");
        assert_eq!(search.cursor, 4);
        send_keys(&mut state, "\x1b");
        assert!(state.vim_search.is_none());
        assert_eq!(state.composer.text, "one two");
    }

    #[test]
    fn vim_search_works_as_an_operator_motion() {
        let mut state = vim_state("one two three", 0);
        send_keys(&mut state, "d/two\n");
        assert_eq!(state.composer.text, "two three");
        assert_eq!(state.composer.cursor, 0);
        assert_eq!(state.vim_mode, VimMode::Normal);

        let mut state = vim_state("one two three", 0);
        send_keys(&mut state, "c/three\nX\x1b");
        assert_eq!(state.composer.text, "Xthree");
        assert_eq!(state.vim_mode, VimMode::Normal);

        let mut state = vim_state("one two three", 0);
        send_keys(&mut state, "y/two\n");
        assert_eq!(state.composer.text, "one two three");
        assert_eq!(state.vim_register, "one ");
    }

    #[test]
    fn empty_vim_normal_slash_opens_command_input() {
        let mut state = vim_state("", 0);
        send_keys(&mut state, "/");
        assert_eq!(state.composer.text, "/");
        assert_eq!(state.vim_mode, VimMode::Insert);
        assert!(state.vim_search.is_none());
    }

    #[test]
    fn vim_dot_repeat_replays_delete_change_insert_and_replace() {
        let mut state = vim_state("alpha beta gamma", 0);
        send_keys(&mut state, "dw.");
        assert_eq!(state.composer.text, "gamma");

        let mut state = vim_state("one two three", 0);
        send_keys(&mut state, "cwX\x1bw.");
        assert_eq!(state.composer.text, "X X three");
        assert_eq!(state.vim_mode, VimMode::Normal);

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "ix");
        state.handle(key(KeyCode::Left, KeyModifiers::NONE));
        send_keys(&mut state, "y\x1b.");
        assert_eq!(state.composer.text, "yxyxabc");
        assert_eq!(state.composer.cursor, 0);

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "rXl.");
        assert_eq!(state.composer.text, "XXc");
        assert_eq!(state.vim_mode, VimMode::Normal);

        let mut state = vim_state("abcd", 0);
        send_keys(&mut state, "RXY\x1bl.");
        assert_eq!(state.composer.text, "XYXY");
        assert_eq!(state.vim_mode, VimMode::Normal);
    }

    #[test]
    fn vim_dot_repeat_replays_counts_find_search_and_text_objects() {
        let mut state = vim_state("one two three four five", 0);
        send_keys(&mut state, "d2w.");
        assert_eq!(state.composer.text, "five");

        let mut state = vim_state("one:two:three", 0);
        send_keys(&mut state, "df:.");
        assert_eq!(state.composer.text, "three");

        let mut state = vim_state("a b c b d b", 0);
        send_keys(&mut state, "c/b\nX\x1bl.");
        assert_eq!(state.composer.text, "XXb d b");
        assert_eq!(state.composer.cursor, 1);

        let mut state = vim_state("one two three", 0);
        send_keys(&mut state, "ciwX\x1bw.");
        assert_eq!(state.composer.text, "X X three");

        let mut state = vim_state("one\ntwo\nthree\nfour\nfive", "one\n".len());
        send_keys(&mut state, "dggj.");
        assert_eq!(state.composer.text, "five");
    }

    #[test]
    fn vim_dot_repeat_handles_paste_and_noop_insert_deletions() {
        let mut state = vim_state("one\ntwo", 0);
        send_keys(&mut state, "yyp.");
        assert_eq!(state.composer.text, "one\none\none\ntwo");

        let mut state = vim_state("abcd", 3);
        send_keys(&mut state, "i");
        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        send_keys(&mut state, "\x1bl.");
        assert_eq!(state.composer.text, "ad");

        let mut state = vim_state("abc", 0);
        send_keys(&mut state, "xi");
        state.handle(key(KeyCode::Backspace, KeyModifiers::NONE));
        send_keys(&mut state, "\x1b.");
        assert_eq!(state.composer.text, "c");
    }

    #[test]
    fn vim_dot_repeat_uses_resolved_commands_after_keymap_changes() {
        let mut state = vim_state("one two three four five", 0);
        let mut operator = std::collections::BTreeMap::new();
        operator.insert(
            "motion_word_forward".to_owned(),
            crate::keymap::BindingSpec::Bindings(vec!["z".to_owned()]),
        );
        let mut overrides = std::collections::BTreeMap::new();
        overrides.insert("vim_operator".to_owned(), operator);
        state.keymap = crate::keymap::RuntimeKeymap::defaults()
            .with_overrides(&overrides)
            .unwrap();
        send_keys(&mut state, "d2z.");
        assert_eq!(state.composer.text, "five");
    }

    #[test]
    fn permission_option_mouse_selection_can_be_confirmed_with_enter() {
        let mut state = state();
        state
            .modals
            .push_back(Modal::Permission(crate::app::PermissionModal {
                request_id: "permission-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                reason: Some("write output".to_owned()),
                permissions: crate::protocol::RequestPermissionProfile::default(),
                selected: 0,
                fullscreen: false,
                detail_scroll: 0,
            }));
        state.hit_map = crate::ui::HitMap::default();
        state.hit_map.add(
            Rect::new(0, 2, 20, 1),
            crate::ui::HitTarget::PermissionOption(1),
        );
        state.handle(AppEvent::Terminal(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 2,
            row: 2,
            modifiers: KeyModifiers::NONE,
        })));
        assert!(matches!(
            state.modals.front(),
            Some(Modal::Permission(permission)) if permission.selected == 1
        ));
        let actions = state.handle(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondPermissions {
                request_id,
                scope: crate::protocol::PermissionGrantScope::Session,
                ..
            }] if request_id == "permission-1"
        ));
    }

    #[test]
    fn permission_fullscreen_scrolls_and_exits_before_denying() {
        let mut state = state();
        state
            .modals
            .push_back(Modal::Permission(crate::app::PermissionModal {
                request_id: "permission-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                reason: Some("need files".to_owned()),
                permissions: crate::protocol::RequestPermissionProfile::default(),
                selected: 0,
                fullscreen: false,
                detail_scroll: 0,
            }));

        state.handle(key(KeyCode::Char('a'), KeyModifiers::CONTROL));
        let permission = match state.modals.front().unwrap() {
            Modal::Permission(permission) => permission,
            other => panic!("expected permission modal, got {other:?}"),
        };
        assert!(permission.fullscreen);
        state.handle(key(KeyCode::PageDown, KeyModifiers::NONE));
        let permission = match state.modals.front().unwrap() {
            Modal::Permission(permission) => permission,
            other => panic!("expected permission modal, got {other:?}"),
        };
        assert_eq!(permission.detail_scroll, 10);

        assert!(
            state
                .handle(key(KeyCode::Esc, KeyModifiers::NONE))
                .is_empty()
        );
        let permission = match state.modals.front().unwrap() {
            Modal::Permission(permission) => permission,
            other => panic!("expected permission modal, got {other:?}"),
        };
        assert!(!permission.fullscreen);
        assert_eq!(permission.detail_scroll, 0);

        let actions = state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondPermissions { request_id, scope, permissions, .. }]
                if request_id == "permission-1"
                    && *scope == crate::protocol::PermissionGrantScope::Turn
                    && permissions.is_empty()
        ));
    }

    #[test]
    fn user_input_question_navigation_preserves_previous_answers() {
        let mut state = state();
        let question = |id: &str| crate::protocol::UserQuestion {
            id: id.to_owned(),
            header: String::new(),
            question: format!("question {id}"),
            options: vec![crate::protocol::QuestionOption {
                label: "yes".to_owned(),
                description: String::new(),
            }],
            multiple: false,
            allow_other: true,
        };
        state
            .modals
            .push_back(Modal::UserInput(crate::app::UserInputModal {
                request_id: "request-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                source: "ask_user".to_owned(),
                title: "Questions".to_owned(),
                questions: vec![question("one"), question("two")],
                index: 1,
                selected: 0,
                selections: vec![vec!["one answer".to_owned()], vec!["two answer".to_owned()]],
                custom: vec![String::new(), String::new()],
                custom_cursors: vec![0, 0],
                skipped: vec![false, false],
                custom_focus: false,
                error: None,
            }));

        state.handle(key(KeyCode::Right, KeyModifiers::SHIFT));
        let input = match state.modals.front().unwrap() {
            Modal::UserInput(input) => input,
            other => panic!("expected user input modal, got {other:?}"),
        };
        assert_eq!(input.index, 0);
        assert_eq!(input.selections[0], vec!["one answer"]);
        assert_eq!(input.selections[1], vec!["two answer"]);

        state.handle(key(KeyCode::Left, KeyModifiers::SHIFT));
        let input = match state.modals.front().unwrap() {
            Modal::UserInput(input) => input,
            other => panic!("expected user input modal, got {other:?}"),
        };
        assert_eq!(input.index, 1);
        state.handle(key(KeyCode::Down, KeyModifiers::ALT));
        let input = match state.modals.front().unwrap() {
            Modal::UserInput(input) => input,
            other => panic!("expected user input modal, got {other:?}"),
        };
        assert_eq!(input.index, 0);
        state.handle(key(KeyCode::Up, KeyModifiers::ALT));
        let input = match state.modals.front().unwrap() {
            Modal::UserInput(input) => input,
            other => panic!("expected user input modal, got {other:?}"),
        };
        assert_eq!(input.index, 1);
    }

    #[test]
    fn approval_fullscreen_toggles_scrolls_and_exits_before_denying() {
        let mut state = state();
        state
            .modals
            .push_back(Modal::Approval(crate::app::ApprovalModal {
                approval_id: "approval-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                action: "run".to_owned(),
                resource: "cargo test".to_owned(),
                resources: vec!["cargo test".to_owned()],
                reason: "verify".to_owned(),
                args: (0..40)
                    .map(|index| format!("line {index}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
                proposed_execpolicy_amendment: None,
                selected: 0,
                fullscreen: false,
                detail_scroll: 0,
            }));

        state.handle(key(KeyCode::Char('a'), KeyModifiers::CONTROL));
        let approval = match state.modals.front().unwrap() {
            Modal::Approval(approval) => approval,
            other => panic!("expected approval modal, got {other:?}"),
        };
        assert!(approval.fullscreen);
        state.handle(key(KeyCode::PageDown, KeyModifiers::NONE));
        let approval = match state.modals.front().unwrap() {
            Modal::Approval(approval) => approval,
            other => panic!("expected approval modal, got {other:?}"),
        };
        assert_eq!(approval.detail_scroll, 10);

        assert!(
            state
                .handle(key(KeyCode::Esc, KeyModifiers::NONE))
                .is_empty()
        );
        let approval = match state.modals.front().unwrap() {
            Modal::Approval(approval) => approval,
            other => panic!("expected approval modal, got {other:?}"),
        };
        assert!(!approval.fullscreen);
        assert_eq!(approval.detail_scroll, 0);

        let actions = state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondApproval { approval_id, decision }]
                if approval_id == "approval-1" && *decision == crate::protocol::ApprovalDecision::Deny
        ));
    }

    #[test]
    fn approval_cancel_aborts_the_active_turn_and_clears_its_queued_decisions() {
        let mut state = state();
        state.active_turn = Some("turn-1".to_owned());
        state
            .modals
            .push_back(Modal::Approval(crate::app::ApprovalModal {
                approval_id: "approval-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                action: "run".to_owned(),
                resource: "cargo test".to_owned(),
                resources: vec!["cargo test".to_owned()],
                reason: "verify".to_owned(),
                args: "cargo test".to_owned(),
                proposed_execpolicy_amendment: None,
                selected: 0,
                fullscreen: false,
                detail_scroll: 0,
            }));
        state
            .modals
            .push_back(Modal::Permission(crate::app::PermissionModal {
                request_id: "permission-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-2".to_owned(),
                reason: None,
                permissions: crate::protocol::RequestPermissionProfile::default(),
                selected: 0,
                fullscreen: false,
                detail_scroll: 0,
            }));
        state
            .modals
            .push_back(Modal::Approval(crate::app::ApprovalModal {
                approval_id: "approval-2".to_owned(),
                turn_id: "turn-2".to_owned(),
                call_id: "call-3".to_owned(),
                name: "shell".to_owned(),
                action: "run".to_owned(),
                resource: "echo ok".to_owned(),
                resources: vec!["echo ok".to_owned()],
                reason: "other turn".to_owned(),
                args: "echo ok".to_owned(),
                proposed_execpolicy_amendment: None,
                selected: 0,
                fullscreen: false,
                detail_scroll: 0,
            }));

        let actions = state.handle(key(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::CancelTurn { turn_id }] if turn_id == "turn-1"
        ));
        assert_eq!(state.modals.len(), 1);
        assert!(matches!(
            state.modals.front(),
            Some(Modal::Approval(approval)) if approval.turn_id == "turn-2"
        ));
    }

    #[test]
    fn approval_deny_continues_the_turn_and_cancel_option_aborts_it() {
        let mut denied = state();
        denied.active_turn = Some("turn-1".to_owned());
        denied
            .modals
            .push_back(Modal::Approval(crate::app::ApprovalModal {
                approval_id: "approval-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                action: "run".to_owned(),
                resource: "cargo test".to_owned(),
                resources: vec!["cargo test".to_owned()],
                reason: "verify".to_owned(),
                args: "cargo test".to_owned(),
                proposed_execpolicy_amendment: None,
                selected: 0,
                fullscreen: false,
                detail_scroll: 0,
            }));
        let actions = denied.handle(key(KeyCode::Char('d'), KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::RespondApproval { approval_id, decision }]
                if approval_id == "approval-1"
                    && *decision == crate::protocol::ApprovalDecision::Deny
        ));
        assert_eq!(denied.active_turn.as_deref(), Some("turn-1"));

        let mut cancelled = state();
        cancelled.active_turn = Some("turn-1".to_owned());
        cancelled
            .modals
            .push_back(Modal::Approval(crate::app::ApprovalModal {
                approval_id: "approval-2".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-2".to_owned(),
                name: "shell".to_owned(),
                action: "run".to_owned(),
                resource: "cargo test".to_owned(),
                resources: vec!["cargo test".to_owned()],
                reason: "verify".to_owned(),
                args: "cargo test".to_owned(),
                proposed_execpolicy_amendment: None,
                selected: 3,
                fullscreen: false,
                detail_scroll: 0,
            }));
        let actions = cancelled.handle(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            actions.as_slice(),
            [AppAction::CancelTurn { turn_id }] if turn_id == "turn-1"
        ));
        assert!(cancelled.modals.is_empty());
    }

    #[test]
    fn permission_deny_and_decline_do_not_cancel_the_active_turn() {
        for key_code in [KeyCode::Char('d'), KeyCode::Char('n'), KeyCode::Esc] {
            let mut state = state();
            state.active_turn = Some("turn-1".to_owned());
            state
                .modals
                .push_back(Modal::Permission(crate::app::PermissionModal {
                    request_id: "permission-1".to_owned(),
                    turn_id: "turn-1".to_owned(),
                    call_id: "call-1".to_owned(),
                    reason: Some("write output".to_owned()),
                    permissions: crate::protocol::RequestPermissionProfile::default(),
                    selected: 0,
                    fullscreen: false,
                    detail_scroll: 0,
                }));
            let actions = state.handle(key(key_code, KeyModifiers::NONE));
            assert!(matches!(
                actions.as_slice(),
                [AppAction::RespondPermissions {
                    request_id,
                    permissions,
                    ..
                }] if request_id == "permission-1" && permissions.is_empty()
            ));
            assert_eq!(state.active_turn.as_deref(), Some("turn-1"));
        }
    }

    #[test]
    fn approval_thread_opens_the_matching_tool_and_restores_the_modal() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Tool(crate::app::ToolCell {
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                args: "{\"cmd\":\"cargo test\"}".to_owned(),
                summary: "cargo test".to_owned(),
                output: "ok".to_owned(),
                diff: None,
                status: crate::app::ToolStatus::Ok,
                expanded: false,
            }),
        });
        state
            .modals
            .push_back(Modal::Approval(crate::app::ApprovalModal {
                approval_id: "approval-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                action: "run".to_owned(),
                resource: "cargo test".to_owned(),
                resources: vec!["cargo test".to_owned()],
                reason: "verify".to_owned(),
                args: "cargo test".to_owned(),
                proposed_execpolicy_amendment: None,
                selected: 0,
                fullscreen: false,
                detail_scroll: 0,
            }));

        state.handle(key(KeyCode::Char('o'), KeyModifiers::NONE));
        assert!(state.modals.is_empty());
        assert!(state.pending_modals.is_some());
        let transcript = state
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .expect("approval thread transcript");
        assert!(transcript.detailed);
        assert!(transcript.lines[transcript.cursor].contains("shell"));

        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.overlay.is_none());
        assert_eq!(state.modals.len(), 1);
        assert!(matches!(state.modals.front(), Some(Modal::Approval(_))));
        assert!(state.pending_modals.is_none());

        state.handle(key(KeyCode::Char('o'), KeyModifiers::NONE));
        assert!(state.pending_modals.is_some());
        state.handle(AppEvent::Core(json!({
            "jsonrpc": "2.0",
            "method": "event",
            "params": {
                "session_id": "session-1",
                "seq": 1,
                "event": {
                    "type": "tool.approval.resolved",
                    "data": {"approval_id": "approval-1"}
                }
            }
        })));
        assert!(state.pending_modals.is_none());
        state.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(state.overlay.is_none());
        assert!(state.modals.is_empty());
    }
}
