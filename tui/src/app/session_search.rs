//! Cross-session conversation search overlay.

use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionSearchState {
    pub request_id: u64,
    pub editing: bool,
    pub workspace_only: bool,
    pub archived_only: bool,
    pub status: Option<String>,
}

impl AppState {
    pub(super) fn open_session_search(&mut self, query: &str) -> Vec<AppAction> {
        let mut overlay = Overlay::loading(OverlayKind::SessionSearch);
        overlay.loading = false;
        overlay.filter = query.trim().to_owned();
        overlay.filter_cursor = overlay.filter.len();
        overlay.search = Some(SessionSearchState {
            editing: overlay.filter.is_empty(),
            ..SessionSearchState::default()
        });
        overlay.footer = session_search_footer(&overlay);
        if overlay.search.as_ref().is_some_and(|search| search.editing) {
            self.overlay = Some(overlay);
            return Vec::new();
        }
        let action = self.session_search_action(&mut overlay, false);
        self.overlay = Some(overlay);
        vec![action]
    }

    pub(super) fn handle_session_search_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> (bool, Vec<AppAction>) {
        let Some(search) = overlay.search.as_mut() else {
            return (true, Vec::new());
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let alt_gr = ctrl && alt;
        if search.editing {
            match key.code {
                KeyCode::Esc => return (false, Vec::new()),
                KeyCode::Enter => {
                    if overlay.filter.trim().is_empty() {
                        search.status = Some("query must not be empty".to_owned());
                        overlay.footer = session_search_footer(overlay);
                        return (true, Vec::new());
                    }
                    search.editing = false;
                    search.status = None;
                    overlay.selected = 0;
                    overlay.scroll = 0;
                    let action = self.session_search_action(overlay, false);
                    return (true, vec![action]);
                }
                KeyCode::Left => {
                    overlay.filter_cursor = previous_char_boundary(
                        &overlay.filter,
                        overlay.filter_cursor.min(overlay.filter.len()),
                    )
                }
                KeyCode::Right => {
                    overlay.filter_cursor = next_char_boundary(
                        &overlay.filter,
                        overlay.filter_cursor.min(overlay.filter.len()),
                    )
                }
                KeyCode::Home => overlay.filter_cursor = 0,
                KeyCode::End => overlay.filter_cursor = overlay.filter.len(),
                KeyCode::Backspace => {
                    let cursor = overlay.filter_cursor.min(overlay.filter.len());
                    let previous = previous_char_boundary(&overlay.filter, cursor);
                    if previous < cursor {
                        overlay.filter.replace_range(previous..cursor, "");
                        overlay.filter_cursor = previous;
                    }
                }
                KeyCode::Delete => {
                    let cursor = overlay.filter_cursor.min(overlay.filter.len());
                    let next = next_char_boundary(&overlay.filter, cursor);
                    if cursor < next {
                        overlay.filter.replace_range(cursor..next, "");
                    }
                }
                KeyCode::Char('a') if ctrl => overlay.filter_cursor = 0,
                KeyCode::Char('e') if ctrl => overlay.filter_cursor = overlay.filter.len(),
                KeyCode::Char('u') if ctrl => {
                    overlay.filter.clear();
                    overlay.filter_cursor = 0;
                }
                KeyCode::Char(value) if (!ctrl || alt_gr) && !alt && !value.is_control() => {
                    insert_at_cursor(&mut overlay.filter, &mut overlay.filter_cursor, value);
                }
                _ => {}
            }
            overlay.footer = session_search_footer(overlay);
            return (true, Vec::new());
        }

        match key.code {
            KeyCode::Esc => return (false, Vec::new()),
            KeyCode::Up => overlay.selected = overlay.selected.saturating_sub(1),
            KeyCode::Down => {
                overlay.selected =
                    (overlay.selected + 1).min(overlay.items.len().saturating_sub(1));
                if overlay.selected + 3 >= overlay.items.len() {
                    if let Some(action) = self.load_more_session_search(overlay) {
                        return (true, vec![action]);
                    }
                }
            }
            KeyCode::PageUp => overlay.selected = overlay.selected.saturating_sub(10),
            KeyCode::PageDown => {
                overlay.selected =
                    (overlay.selected + 10).min(overlay.items.len().saturating_sub(1));
                if overlay.selected + 3 >= overlay.items.len() {
                    if let Some(action) = self.load_more_session_search(overlay) {
                        return (true, vec![action]);
                    }
                }
            }
            KeyCode::Home | KeyCode::Char('g') => overlay.selected = 0,
            KeyCode::End | KeyCode::Char('G') => {
                overlay.selected = overlay.items.len().saturating_sub(1)
            }
            KeyCode::Enter => {
                if let Some(item) = overlay.items.get(overlay.selected) {
                    if let Some(session_id) = item
                        .data
                        .get("session_id")
                        .and_then(Value::as_str)
                        .filter(|session_id| !session_id.is_empty())
                    {
                        return (false, vec![AppAction::SwitchSession(session_id.to_owned())]);
                    }
                }
            }
            KeyCode::Char('/') | KeyCode::Char('i') => {
                search.editing = true;
                search.status = None;
                overlay.filter_cursor = overlay.filter.len();
            }
            KeyCode::Char('r') => {
                search.status = None;
                return (true, vec![self.session_search_action(overlay, false)]);
            }
            KeyCode::Char('w') => {
                search.workspace_only = !search.workspace_only;
                return (true, vec![self.session_search_action(overlay, false)]);
            }
            KeyCode::Char('a') => {
                search.archived_only = !search.archived_only;
                return (true, vec![self.session_search_action(overlay, false)]);
            }
            _ => {}
        }
        overlay.footer = session_search_footer(overlay);
        (true, Vec::new())
    }

    pub(super) fn apply_session_search_result(
        &mut self,
        request_id: u64,
        append: bool,
        result: Result<Value, String>,
    ) {
        let Some(overlay) = self.overlay.as_mut() else {
            return;
        };
        let Some(search) = overlay.search.as_mut() else {
            return;
        };
        if search.request_id != request_id {
            return;
        }
        let outcome = result.map_err(|error| error.to_string()).and_then(|value| {
            serde_json::from_value::<SessionSearchResult>(value)
                .map_err(|error| format!("invalid session search response: {error}"))
        });
        overlay.loading = false;
        overlay.loading_more = false;
        match outcome {
            Ok(page) => {
                if !append {
                    overlay.items.clear();
                    overlay.selected = 0;
                    overlay.scroll = 0;
                }
                overlay.items.extend(page.matches.iter().map(search_item));
                overlay.next_cursor = page.next_cursor;
                search.status = None;
            }
            Err(error) => search.status = Some(format!("search failed: {error}")),
        }
        overlay.footer = session_search_footer(overlay);
    }

    fn session_search_action(&mut self, overlay: &mut Overlay, append: bool) -> AppAction {
        let request_id = self.next_picker_request_id;
        self.next_picker_request_id = self.next_picker_request_id.saturating_add(1);
        let cursor = append.then_some(overlay.next_cursor).flatten();
        let (workspace, archived) = overlay
            .search
            .as_ref()
            .map(|search| {
                (
                    search
                        .workspace_only
                        .then(|| self.snapshot.workspace.clone()),
                    search.archived_only,
                )
            })
            .unwrap_or((None, false));
        if let Some(search) = overlay.search.as_mut() {
            search.request_id = request_id;
            search.status = None;
        }
        overlay.loading = !append;
        overlay.loading_more = append;
        overlay.footer = session_search_footer(overlay);
        let params = SessionSearchParams {
            query: overlay.filter.trim().to_owned(),
            session_id: None,
            workspace,
            archived,
            cursor,
            limit: Some(20),
        };
        self.rpc_action(
            RpcTag::SessionSearch { request_id, append },
            methods::SESSION_SEARCH,
            serde_json::to_value(params).unwrap_or(Value::Null),
        )
    }

    fn load_more_session_search(&mut self, overlay: &mut Overlay) -> Option<AppAction> {
        overlay.next_cursor?;
        if overlay.loading_more {
            return None;
        }
        Some(self.session_search_action(overlay, true))
    }
}

fn search_item(hit: &SessionSearchMatch) -> OverlayItem {
    let snippet = match hit.snippet.get(hit.match_start..hit.match_end) {
        Some(matched) if !matched.is_empty() => format!(
            "{}[{}]{}",
            &hit.snippet[..hit.match_start],
            matched,
            &hit.snippet[hit.match_end..]
        ),
        _ => hit.snippet.clone(),
    };
    let title = hit
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or("(untitled)");
    OverlayItem {
        label: format!("{}  {snippet}", hit.role),
        detail: format!("{title} · {}", hit.workspace),
        data: serde_json::to_value(hit).unwrap_or(Value::Null),
    }
}

fn session_search_footer(overlay: &Overlay) -> String {
    let Some(search) = overlay.search.as_ref() else {
        return String::new();
    };
    if search.editing {
        return "type query · enter search · esc close".to_owned();
    }
    if overlay.loading_more {
        return "loading more matches…".to_owned();
    }
    if let Some(status) = search.status.as_deref() {
        return format!("{status} · / edit · r rerun · esc close");
    }
    format!(
        "↑↓ choose · enter switch · / edit · r rerun · w workspace ({}) · a archived ({}) · esc close",
        if search.workspace_only {
            "current"
        } else {
            "all"
        },
        if search.archived_only {
            "only"
        } else {
            "active"
        }
    )
}
