//! Session picker state, filtering, pagination, preview and lifecycle actions.

use super::*;

fn session_title(session: &SessionInfo) -> &str {
    session
        .name
        .as_deref()
        .or(session.task.as_deref())
        .or(session.prompt.as_deref())
        .unwrap_or(&session.session_id)
}

pub(super) fn matches_query(session: &SessionInfo, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    [
        Some(session.session_id.as_str()),
        Some(session.workspace.as_str()),
        session.name.as_deref(),
        session.task.as_deref(),
        session.prompt.as_deref(),
        session.last_message.as_deref(),
        Some(session.provider.as_str()),
        Some(session.model.as_str()),
    ]
    .into_iter()
    .flatten()
    .any(|value| value.to_lowercase().contains(&query))
}

fn sort_sessions(sessions: &mut [SessionInfo], sort: SessionSort) {
    match sort {
        SessionSort::Updated => {
            sessions.sort_by(|left, right| right.updated_at.cmp(&left.updated_at))
        }
        SessionSort::Created => {
            sessions.sort_by(|left, right| right.created_at.cmp(&left.created_at))
        }
        SessionSort::Title => sessions.sort_by(|left, right| {
            session_title(left)
                .to_lowercase()
                .cmp(&session_title(right).to_lowercase())
        }),
        SessionSort::Messages => sessions.sort_by(|left, right| {
            right
                .message_count
                .cmp(&left.message_count)
                .then_with(|| right.updated_at.cmp(&left.updated_at))
        }),
    }
}

pub(super) fn picker_item(session: &SessionInfo) -> OverlayItem {
    let title = session_title(session);
    let pinned = if session.pinned { "★ " } else { "" };
    let hidden = if session.hidden { "[hidden] " } else { "" };
    let marker = if session.archived { "[archived] " } else { "" };
    let agent_marker = if session.kind == SessionKind::Subagent {
        "[subagent] "
    } else if session.kind == SessionKind::Side {
        "[side] "
    } else {
        ""
    };
    let child = if session.parent_session_id.is_some() {
        "↳ "
    } else {
        ""
    };
    OverlayItem {
        label: format!(
            "{pinned}{hidden}{marker}{child}{agent_marker}{title}  ·  {}/{}  ·  {} msgs  ·  {}  ·  {}",
            session.provider,
            session.model,
            session.message_count,
            session.updated_at,
            transcript_path(&session.workspace)
        ),
        detail: format!(
            "id: {}\nname: {}\nworkspace: {}\nprovider/model: {}/{}\ncreated: {}\nupdated: {}\nmessages: {}\nturn: {}\narchived: {}\npinned: {}\nhidden: {}\nkind: {}\nparent: {}",
            session.session_id,
            session.name.as_deref().unwrap_or("(unnamed)"),
            session.workspace,
            session.provider,
            session.model,
            session.created_at,
            session.updated_at,
            session.message_count,
            session.turn_state,
            session.archived,
            session.pinned,
            session.hidden,
            session.kind.as_str(),
            session.parent_session_id.as_deref().unwrap_or("(none)")
        ),
        data: serde_json::to_value(session).unwrap_or(Value::Null),
    }
}

fn transcript_path(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(trimmed)
        .to_owned()
}

fn session_list_params(
    workspace: &str,
    overlay: &Overlay,
    cursor: Option<usize>,
) -> SessionListParams {
    let Some(picker) = overlay.picker.as_ref() else {
        return SessionListParams::default();
    };
    if picker.mode == SessionPickerMode::AgentCenter {
        return SessionListParams {
            include_hidden: picker.include_hidden,
            sort: Some(SessionSort::Updated),
            cursor,
            limit: None,
            ..SessionListParams::default()
        };
    }
    SessionListParams {
        query: None,
        workspace: picker
            .workspace_only
            .then(|| workspace.trim_end_matches(['/', '\\']).to_owned())
            .filter(|value| !value.is_empty()),
        archived: picker.archive.as_param(),
        sort: Some(picker.sort),
        include_hidden: false,
        cursor,
        limit: Some(50),
    }
}

fn list_action(
    overlay: &Overlay,
    request_id: u64,
    workspace: &str,
    cursor: Option<usize>,
    append: bool,
) -> AppAction {
    let params = session_list_params(workspace, overlay, cursor);
    AppAction::LoadSessionList {
        request_id,
        params,
        append,
    }
}

pub(super) fn session_picker_footer(overlay: &Overlay) -> String {
    let Some(picker) = overlay.picker.as_ref() else {
        return "↑↓ choose · enter open · esc close".to_owned();
    };
    if picker.mode == SessionPickerMode::AgentCenter {
        return super::agent_center::agent_center_footer(overlay);
    }
    if let Some(session_id) = picker.confirm_delete.as_deref() {
        return format!("Delete session {session_id}?  y confirm · esc cancel");
    }
    if picker.loading_more {
        return "Loading more sessions…".to_owned();
    }
    match picker.focus {
        SessionPickerFocus::Search => {
            "type to search · ←→ cursor · ctrl+u clear · tab focus · enter open · esc clear/close"
                .to_owned()
        }
        SessionPickerFocus::Sort => format!(
            "←→ sort: {} · tab focus · enter open · esc close",
            sort_label(picker.sort)
        ),
        SessionPickerFocus::Scope => format!(
            "←→ archive: {} · w workspace: {} · tab focus · enter open · esc close",
            picker.archive.label(),
            if picker.workspace_only {
                "current"
            } else {
                "all"
            }
        ),
        SessionPickerFocus::List => {
            let mut footer = format!(
                "↑↓ choose · type search · tab focus · enter {} · ctrl+t preview · f fork · a archive · d delete · s sort · A filter · esc close",
                if picker.mode == SessionPickerMode::Fork {
                    "fork"
                } else {
                    "resume"
                }
            );
            if let Some(status) = &picker.status {
                footer = format!("{status}  ·  {footer}");
            }
            footer
        }
    }
}

pub(super) fn sort_label(sort: SessionSort) -> &'static str {
    match sort {
        SessionSort::Updated => "updated",
        SessionSort::Created => "created",
        SessionSort::Title => "title",
        SessionSort::Messages => "messages",
    }
}

pub(super) fn cycle_sort(sort: SessionSort, delta: isize) -> SessionSort {
    let values = [
        SessionSort::Updated,
        SessionSort::Created,
        SessionSort::Title,
        SessionSort::Messages,
    ];
    let index = values.iter().position(|value| *value == sort).unwrap_or(0);
    let next = if delta < 0 {
        (index + values.len() - 1) % values.len()
    } else {
        (index + 1) % values.len()
    };
    values[next]
}

pub(super) fn refresh_session_overlay(overlay: &mut Overlay) {
    let Some(picker) = overlay.picker.as_ref() else {
        return;
    };
    if picker.mode == SessionPickerMode::AgentCenter {
        super::agent_center::refresh_agent_center_overlay(overlay);
        return;
    }
    let sort = picker.sort;
    let query = overlay.filter.clone();
    let archive = picker.archive.as_param();
    let mut visible = picker
        .all
        .iter()
        .filter(|session| {
            matches_query(session, &query)
                && archive.is_none_or(|archived| session.archived == archived)
        })
        .cloned()
        .collect::<Vec<_>>();
    sort_sessions(&mut visible, sort);
    let selected_id = overlay
        .items
        .get(overlay.selected)
        .and_then(|item| item.data.get("session_id"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    overlay.items = visible.iter().map(picker_item).collect();
    overlay.selected = selected_id
        .and_then(|id| {
            overlay
                .items
                .iter()
                .position(|item| item.data["session_id"] == id)
        })
        .unwrap_or_else(|| overlay.selected.min(overlay.items.len().saturating_sub(1)));
    overlay.loading = false;
    overlay.loading_more = picker.loading_more;
    overlay.next_cursor = picker.next_cursor;
    overlay.detail = overlay
        .items
        .get(overlay.selected)
        .map(|item| item.detail.clone());
    overlay.footer = session_picker_footer(overlay);
}

pub(super) fn selected_session(overlay: &Overlay) -> Option<SessionInfo> {
    overlay
        .items
        .get(overlay.selected)
        .and_then(|item| serde_json::from_value::<SessionInfo>(item.data.clone()).ok())
}

impl AppState {
    pub fn open_session_picker(&mut self, mode: SessionPickerMode) -> Vec<AppAction> {
        let request_id = self.next_picker_request_id;
        self.next_picker_request_id += 1;
        let mut picker = SessionPicker::new(mode);
        picker.request_id = request_id;
        let mut overlay = Overlay::loading(OverlayKind::Sessions);
        overlay.title = match mode {
            SessionPickerMode::Resume => "Sessions".to_owned(),
            SessionPickerMode::Fork => "Fork session".to_owned(),
            SessionPickerMode::AgentCenter => "Agent command center".to_owned(),
        };
        overlay.picker = Some(picker);
        overlay.footer = session_picker_footer(&overlay);
        let action = list_action(&overlay, request_id, &self.snapshot.workspace, None, false);
        self.overlay_return = None;
        self.overlay = Some(overlay);
        vec![action]
    }

    pub(super) fn reload_session_picker(
        &mut self,
        overlay: &mut Overlay,
        workspace: &str,
    ) -> AppAction {
        let request_id = self.next_picker_request_id;
        self.next_picker_request_id += 1;
        if let Some(picker) = overlay.picker.as_mut() {
            picker.request_id = request_id;
            picker.all.clear();
            picker.next_cursor = None;
            picker.loading_more = false;
            picker.confirm_delete = None;
            picker.preview_loading = false;
        }
        overlay.loading = true;
        overlay.loading_more = false;
        overlay.items.clear();
        overlay.selected = 0;
        overlay.scroll = 0;
        overlay.next_cursor = None;
        overlay.detail = None;
        overlay.footer = session_picker_footer(overlay);
        list_action(overlay, request_id, workspace, None, false)
    }

    fn load_more_session_picker(
        &mut self,
        overlay: &mut Overlay,
        workspace: &str,
    ) -> Option<AppAction> {
        let next = overlay.picker.as_ref()?.next_cursor?;
        if overlay
            .picker
            .as_ref()
            .is_some_and(|picker| picker.loading_more)
        {
            return None;
        }
        let request_id = self.next_picker_request_id;
        self.next_picker_request_id += 1;
        if let Some(picker) = overlay.picker.as_mut() {
            picker.request_id = request_id;
            picker.loading_more = true;
        }
        overlay.loading_more = true;
        overlay.footer = session_picker_footer(overlay);
        Some(list_action(
            overlay,
            request_id,
            workspace,
            Some(next),
            true,
        ))
    }

    pub(super) fn apply_session_list_result(
        &mut self,
        request_id: u64,
        append: bool,
        result: Result<Value, String>,
    ) {
        let Some(overlay) = self.overlay.as_mut() else {
            return;
        };
        if !matches!(
            overlay.kind,
            OverlayKind::Sessions | OverlayKind::AgentCenter
        ) || overlay.picker.is_none()
        {
            return;
        }
        let result = match result.map_err(|error| error.to_string()).and_then(|value| {
            serde_json::from_value::<SessionListResult>(value)
                .map_err(|error| format!("invalid session list response: {error}"))
        }) {
            Ok(result) => result,
            Err(error) => {
                if let Some(picker) = overlay.picker.as_mut() {
                    if picker.request_id != request_id {
                        return;
                    }
                    picker.loading_more = false;
                    picker.status = Some(format!("session list failed: {error}"));
                }
                overlay.loading = false;
                overlay.loading_more = false;
                overlay.footer = session_picker_footer(overlay);
                return;
            }
        };
        let Some(picker) = overlay.picker.as_mut() else {
            return;
        };
        if picker.request_id != request_id {
            return;
        }
        if !append {
            picker.all.clear();
        }
        for session in result.sessions {
            if !picker
                .all
                .iter()
                .any(|existing| existing.session_id == session.session_id)
            {
                picker.all.push(session);
            }
        }
        picker.next_cursor = result.next_cursor;
        picker.loading_more = false;
        picker.status = None;
        refresh_session_overlay(overlay);
    }

    pub(super) fn apply_session_archive_result(
        &mut self,
        session_id: &str,
        archived: bool,
        result: Result<Value, String>,
    ) {
        let Some(overlay) = self.overlay.as_mut() else {
            return;
        };
        if !matches!(
            overlay.kind,
            OverlayKind::Sessions | OverlayKind::AgentCenter
        ) {
            return;
        }
        let outcome = result.map_err(|error| error.to_string()).and_then(|value| {
            serde_json::from_value::<SessionArchiveResult>(value)
                .map_err(|error| format!("invalid archive response: {error}"))
        });
        if let Some(picker) = overlay.picker.as_mut() {
            match outcome {
                Ok(changed) => {
                    if let Some(session) = picker
                        .all
                        .iter_mut()
                        .find(|session| session.session_id == session_id)
                    {
                        session.archived = changed.archived;
                    }
                    picker.status = Some(format!(
                        "{} {}",
                        session_id,
                        if changed.archived {
                            "archived"
                        } else {
                            "unarchived"
                        }
                    ));
                }
                Err(error) => {
                    picker.status = Some(format!(
                        "{} {session_id} failed: {error}",
                        if archived { "archive" } else { "unarchive" }
                    ));
                }
            }
        }
        refresh_session_overlay(overlay);
    }

    pub(super) fn apply_session_delete_result(
        &mut self,
        session_id: &str,
        result: Result<Value, String>,
    ) {
        let Some(overlay) = self.overlay.as_mut() else {
            return;
        };
        if !matches!(
            overlay.kind,
            OverlayKind::Sessions | OverlayKind::AgentCenter
        ) {
            return;
        }
        let outcome = result.map_err(|error| error.to_string()).and_then(|value| {
            serde_json::from_value::<SessionDeleteResult>(value)
                .map_err(|error| format!("invalid delete response: {error}"))
        });
        if let Some(picker) = overlay.picker.as_mut() {
            picker.confirm_delete = None;
            match outcome {
                Ok(deleted) if deleted.deleted => {
                    picker
                        .all
                        .retain(|session| session.session_id != session_id);
                    picker.status = Some(format!("{session_id} deleted"));
                }
                Ok(_) => picker.status = Some("session was not deleted".to_owned()),
                Err(error) => picker.status = Some(format!("delete failed: {error}")),
            }
        }
        refresh_session_overlay(overlay);
    }

    pub(super) fn apply_session_preview_result(
        &mut self,
        session_id: &str,
        result: Result<Value, String>,
    ) {
        let history = match result.map_err(|error| error.to_string()).and_then(|value| {
            serde_json::from_value::<SessionItemListResult>(value)
                .map_err(|error| format!("invalid preview response: {error}"))
        }) {
            Ok(history) => history,
            Err(error) => {
                if let Some(overlay) = self.overlay.as_mut() {
                    if let Some(picker) = overlay.picker.as_mut() {
                        picker.preview_loading = false;
                        picker.status = Some(format!("preview failed: {error}"));
                    }
                    refresh_session_overlay(overlay);
                }
                return;
            }
        };
        let items = super::backtrack::history_items(&history);
        let preview = super::backtrack::build_transcript_overlay(
            format!("Session preview  /  {session_id}"),
            session_id.to_owned(),
            &items,
            false,
            true,
            None,
        );
        if let Some(mut previous) = self.overlay.take() {
            if let Some(picker) = previous.picker.as_mut() {
                picker.preview_loading = false;
            }
            self.overlay_return = Some(Box::new(previous));
        }
        self.overlay = Some(preview);
    }

    pub(super) fn handle_session_picker_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> (bool, Vec<AppAction>) {
        let workspace = self.snapshot.workspace.clone();
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if let Some(session_id) = overlay
            .picker
            .as_ref()
            .and_then(|picker| picker.confirm_delete.clone())
        {
            match key.code {
                KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                    if let Some(picker) = overlay.picker.as_mut() {
                        picker.confirm_delete = None;
                    }
                    overlay.footer = session_picker_footer(overlay);
                }
                KeyCode::Char('y' | 'Y') => {
                    if let Some(picker) = overlay.picker.as_mut() {
                        picker.confirm_delete = None;
                        picker.status = Some(format!("deleting {session_id}..."));
                    }
                    overlay.footer = session_picker_footer(overlay);
                    return (true, vec![AppAction::DeleteSession { session_id }]);
                }
                _ => {}
            }
            return (true, Vec::new());
        }
        if overlay.kind == OverlayKind::AgentCenter {
            return self.handle_agent_center_key(overlay, key);
        }
        if key.code == KeyCode::Esc {
            if !overlay.filter.is_empty() {
                overlay.filter.clear();
                overlay.filter_cursor = 0;
                refresh_session_overlay(overlay);
                return (true, Vec::new());
            }
            return (false, Vec::new());
        }
        match key.code {
            KeyCode::Tab => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.focus = picker.focus.next();
                }
                overlay.footer = session_picker_footer(overlay);
                return (true, Vec::new());
            }
            KeyCode::BackTab => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.focus = picker.focus.previous();
                }
                overlay.footer = session_picker_footer(overlay);
                return (true, Vec::new());
            }
            _ => {}
        }
        if ctrl && matches!(key.code, KeyCode::Char('t')) {
            if let Some(session) = selected_session(overlay) {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.preview_loading = true;
                    picker.status = Some(format!("loading preview for {}...", session.session_id));
                }
                overlay.footer = session_picker_footer(overlay);
                return (
                    true,
                    vec![AppAction::PreviewSession {
                        session_id: session.session_id,
                    }],
                );
            }
            return (true, Vec::new());
        }
        let focus = overlay
            .picker
            .as_ref()
            .map(|picker| picker.focus)
            .unwrap_or(SessionPickerFocus::List);
        match focus {
            SessionPickerFocus::Search => {
                let mut changed = false;
                match key.code {
                    KeyCode::Up => {
                        overlay.selected = overlay.selected.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        overlay.selected =
                            (overlay.selected + 1).min(overlay.items.len().saturating_sub(1));
                    }
                    KeyCode::PageUp => {
                        overlay.selected = overlay.selected.saturating_sub(10);
                    }
                    KeyCode::PageDown => {
                        overlay.selected =
                            (overlay.selected + 10).min(overlay.items.len().saturating_sub(1));
                    }
                    KeyCode::Enter => {
                        return self.activate_session_picker(overlay);
                    }
                    KeyCode::Left => {
                        overlay.filter_cursor =
                            previous_char_boundary(&overlay.filter, overlay.filter_cursor);
                    }
                    KeyCode::Right => {
                        overlay.filter_cursor =
                            next_char_boundary(&overlay.filter, overlay.filter_cursor);
                    }
                    KeyCode::Home => overlay.filter_cursor = 0,
                    KeyCode::End => overlay.filter_cursor = overlay.filter.len(),
                    KeyCode::Backspace => {
                        let cursor = overlay.filter_cursor.min(overlay.filter.len());
                        let previous = previous_char_boundary(&overlay.filter, cursor);
                        if previous < cursor {
                            overlay.filter.replace_range(previous..cursor, "");
                            overlay.filter_cursor = previous;
                            changed = true;
                        }
                    }
                    KeyCode::Delete => {
                        let cursor = overlay.filter_cursor.min(overlay.filter.len());
                        let next = next_char_boundary(&overlay.filter, cursor);
                        if cursor < next {
                            overlay.filter.replace_range(cursor..next, "");
                            changed = true;
                        }
                    }
                    KeyCode::Char('a') if ctrl => overlay.filter_cursor = 0,
                    KeyCode::Char('e') if ctrl => overlay.filter_cursor = overlay.filter.len(),
                    KeyCode::Char('u') if ctrl => {
                        overlay.filter.clear();
                        overlay.filter_cursor = 0;
                        changed = true;
                    }
                    KeyCode::Char(value) if !ctrl && !alt && !value.is_control() => {
                        insert_at_cursor(&mut overlay.filter, &mut overlay.filter_cursor, value);
                        changed = true;
                    }
                    _ => {}
                }
                if changed {
                    overlay.selected = 0;
                    refresh_session_overlay(overlay);
                } else {
                    overlay.detail = overlay
                        .items
                        .get(overlay.selected)
                        .map(|item| item.detail.clone());
                }
                overlay.footer = session_picker_footer(overlay);
                return (true, Vec::new());
            }
            SessionPickerFocus::Sort => {
                let mut reload = false;
                if matches!(key.code, KeyCode::Left | KeyCode::Right) {
                    if let Some(picker) = overlay.picker.as_mut() {
                        picker.sort =
                            cycle_sort(picker.sort, if key.code == KeyCode::Left { -1 } else { 1 });
                    }
                    reload = true;
                } else if key.code == KeyCode::Enter {
                    return self.activate_session_picker(overlay);
                }
                if reload {
                    let action = self.reload_session_picker(overlay, &workspace);
                    return (true, vec![action]);
                }
                return (true, Vec::new());
            }
            SessionPickerFocus::Scope => {
                let mut reload = false;
                if matches!(key.code, KeyCode::Left | KeyCode::Right) {
                    if let Some(picker) = overlay.picker.as_mut() {
                        picker.archive =
                            picker
                                .archive
                                .cycle(if key.code == KeyCode::Left { -1 } else { 1 });
                    }
                    reload = true;
                } else if key.code == KeyCode::Char('w') {
                    if let Some(picker) = overlay.picker.as_mut() {
                        picker.workspace_only = !picker.workspace_only;
                    }
                    reload = true;
                } else if key.code == KeyCode::Enter {
                    return self.activate_session_picker(overlay);
                }
                if reload {
                    let action = self.reload_session_picker(overlay, &workspace);
                    return (true, vec![action]);
                }
                return (true, Vec::new());
            }
            SessionPickerFocus::List => {}
        }

        let mut actions = Vec::new();
        match key.code {
            KeyCode::Up => {
                overlay.selected = overlay.selected.saturating_sub(1);
                overlay.scroll = overlay.scroll.min(overlay.selected);
            }
            KeyCode::Down => {
                overlay.selected =
                    (overlay.selected + 1).min(overlay.items.len().saturating_sub(1));
                if overlay.selected + 3 >= overlay.items.len() {
                    if let Some(action) = self.load_more_session_picker(overlay, &workspace) {
                        actions.push(action);
                    }
                }
            }
            KeyCode::PageUp => overlay.selected = overlay.selected.saturating_sub(10),
            KeyCode::PageDown => {
                overlay.selected =
                    (overlay.selected + 10).min(overlay.items.len().saturating_sub(1));
                if overlay.selected + 3 >= overlay.items.len() {
                    if let Some(action) = self.load_more_session_picker(overlay, &workspace) {
                        actions.push(action);
                    }
                }
            }
            KeyCode::Char('/') => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.focus = SessionPickerFocus::Search;
                }
                overlay.footer = session_picker_footer(overlay);
                return (true, Vec::new());
            }
            KeyCode::Home | KeyCode::Char('g') => overlay.selected = 0,
            KeyCode::End | KeyCode::Char('G') => {
                overlay.selected = overlay.items.len().saturating_sub(1)
            }
            KeyCode::Enter => return self.activate_session_picker(overlay),
            KeyCode::Char('a') if !ctrl && !alt => {
                if let Some(session) = selected_session(overlay) {
                    let archived = !session.archived;
                    if let Some(picker) = overlay.picker.as_mut() {
                        picker.status = Some(format!(
                            "{} {}...",
                            if archived { "archiving" } else { "unarchiving" },
                            session.session_id
                        ));
                    }
                    overlay.footer = session_picker_footer(overlay);
                    actions.push(AppAction::ArchiveSession {
                        session_id: session.session_id,
                        archived,
                    });
                }
            }
            KeyCode::Char('d') if !ctrl && !alt => {
                if let Some(session) = selected_session(overlay) {
                    if let Some(picker) = overlay.picker.as_mut() {
                        picker.confirm_delete = Some(session.session_id);
                    }
                    overlay.footer = session_picker_footer(overlay);
                }
            }
            KeyCode::Char('f') if !ctrl && !alt => {
                if let Some(session) = selected_session(overlay) {
                    return (
                        false,
                        vec![AppAction::ForkSession(Some(session.session_id))],
                    );
                }
            }
            KeyCode::Char('w') if !ctrl && !alt => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.workspace_only = !picker.workspace_only;
                }
                return (true, vec![self.reload_session_picker(overlay, &workspace)]);
            }
            KeyCode::Char('s') if !ctrl && !alt => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.sort = cycle_sort(picker.sort, 1);
                }
                return (true, vec![self.reload_session_picker(overlay, &workspace)]);
            }
            KeyCode::Char('A') => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.archive = picker.archive.cycle(1);
                }
                return (true, vec![self.reload_session_picker(overlay, &workspace)]);
            }
            KeyCode::Char('u') if ctrl => {
                overlay.filter.clear();
                overlay.filter_cursor = 0;
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.focus = SessionPickerFocus::Search;
                }
                refresh_session_overlay(overlay);
            }
            KeyCode::Char(value) if !ctrl && !alt && !value.is_control() => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.focus = SessionPickerFocus::Search;
                }
                overlay.filter_cursor = 0;
                insert_at_cursor(&mut overlay.filter, &mut overlay.filter_cursor, value);
                overlay.selected = 0;
                refresh_session_overlay(overlay);
            }
            _ => {}
        }
        overlay.detail = overlay
            .items
            .get(overlay.selected)
            .map(|item| item.detail.clone());
        if actions.is_empty() {
            overlay.footer = session_picker_footer(overlay);
        }
        (true, actions)
    }

    fn activate_session_picker(&mut self, overlay: &Overlay) -> (bool, Vec<AppAction>) {
        let Some(session) = selected_session(overlay) else {
            return (true, Vec::new());
        };
        let mode = overlay
            .picker
            .as_ref()
            .map(|picker| picker.mode)
            .unwrap_or(SessionPickerMode::Resume);
        let action = match mode {
            SessionPickerMode::Resume => AppAction::SwitchSession(session.session_id),
            SessionPickerMode::Fork => AppAction::ForkSession(Some(session.session_id)),
            SessionPickerMode::AgentCenter => AppAction::SwitchSession(session.session_id),
        };
        (false, vec![action])
    }
}
