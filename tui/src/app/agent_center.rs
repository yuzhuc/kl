//! Agent command center: grouped sessions, lifecycle actions and filtered navigation.

use super::session_picker::{
    cycle_sort, matches_query, picker_item, refresh_session_overlay, selected_session,
};
use super::*;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

const AGENT_CENTER_HELP: &str = "Agent command center\n\
o / Enter  resume\n\
n  new task\n\
w  new worktree\n\
f  fork\n\
r  rename\n\
x  stop\n\
a  archive / unarchive\n\
h  hide / unhide\n\
p  pin / unpin\n\
v  show hidden sessions\n\
/ or F3  search\n\
Tab / Shift+Tab  status filter\n\
Ctrl+G  cycle grouping\n\
?  hide help · Esc close";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AgentStatusGroup {
    NeedsYou,
    Working,
    Ready,
    Inactive,
}

impl AgentStatusGroup {
    fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "Needs you",
            Self::Working => "Working",
            Self::Ready => "Ready",
            Self::Inactive => "Inactive",
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::NeedsYou => 0,
            Self::Working => 1,
            Self::Ready => 2,
            Self::Inactive => 3,
        }
    }
}

fn session_status_group(session: &SessionInfo) -> AgentStatusGroup {
    let status = session.status.as_deref();
    if matches!(status, Some("waiting_approval" | "waiting_input"))
        || matches!(
            session.turn_state.as_str(),
            "waiting_approval" | "waiting_input"
        )
    {
        return AgentStatusGroup::NeedsYou;
    }
    if status == Some("working") || session.turn_state != "idle" {
        return AgentStatusGroup::Working;
    }
    if session.archived
        || matches!(
            status,
            Some("completed" | "cancelled" | "failed" | "closed")
        )
    {
        return AgentStatusGroup::Inactive;
    }
    AgentStatusGroup::Ready
}

fn status_filter_matches(session: &SessionInfo, filter: AgentCenterStatusFilter) -> bool {
    match filter {
        AgentCenterStatusFilter::All => true,
        AgentCenterStatusFilter::NeedsYou => {
            session_status_group(session) == AgentStatusGroup::NeedsYou
        }
        AgentCenterStatusFilter::Working => {
            session_status_group(session) == AgentStatusGroup::Working
        }
        AgentCenterStatusFilter::Ready => session_status_group(session) == AgentStatusGroup::Ready,
        AgentCenterStatusFilter::Inactive => {
            session_status_group(session) == AgentStatusGroup::Inactive
        }
    }
}

fn group_key(session: &SessionInfo, grouping: AgentCenterGrouping) -> (u8, String) {
    match grouping {
        AgentCenterGrouping::Workspace => (0, session.workspace.clone()),
        AgentCenterGrouping::Status => {
            let group = session_status_group(session);
            (group.rank(), group.label().to_owned())
        }
        AgentCenterGrouping::Kind => {
            let (rank, label) = match session.kind {
                SessionKind::Main => (0, "Main"),
                SessionKind::Subagent => (1, "Subagent"),
                SessionKind::Side => (2, "Side"),
            };
            (rank, label.to_owned())
        }
        AgentCenterGrouping::Model => (0, format!("{}/{}", session.provider, session.model)),
    }
}

fn order_related_sessions(mut sessions: Vec<SessionInfo>) -> Vec<SessionInfo> {
    sessions.sort_by(|left, right| {
        right
            .updated_at
            .cmp(&left.updated_at)
            .then_with(|| left.session_id.cmp(&right.session_id))
    });
    let ids = sessions
        .iter()
        .map(|session| session.session_id.clone())
        .collect::<HashSet<_>>();
    let mut roots = Vec::new();
    let mut children: HashMap<String, Vec<SessionInfo>> = HashMap::new();
    for session in sessions {
        if let Some(parent) = session.parent_session_id.as_deref()
            && ids.contains(parent)
        {
            children.entry(parent.to_owned()).or_default().push(session);
        } else {
            roots.push(session);
        }
    }
    let mut ordered = Vec::new();
    for root in roots {
        let id = root.session_id.clone();
        ordered.push(root);
        if let Some(mut nested) = children.remove(&id) {
            nested.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
            ordered.extend(nested);
        }
    }
    for (_, mut orphaned) in children {
        orphaned.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
        ordered.extend(orphaned);
    }
    ordered
}

fn order_group_sessions(mut sessions: Vec<SessionInfo>, sort: SessionSort) -> Vec<SessionInfo> {
    match sort {
        SessionSort::Updated => order_related_sessions(sessions),
        SessionSort::Created => {
            sessions.sort_by(|left, right| right.created_at.cmp(&left.created_at));
            sessions
        }
        SessionSort::Title => {
            sessions.sort_by(|left, right| {
                let title = |session: &SessionInfo| {
                    session
                        .name
                        .as_deref()
                        .or(session.task.as_deref())
                        .or(session.prompt.as_deref())
                        .unwrap_or(&session.session_id)
                        .to_lowercase()
                };
                title(left).cmp(&title(right))
            });
            sessions
        }
        SessionSort::Messages => {
            sessions.sort_by(|left, right| {
                right
                    .message_count
                    .cmp(&left.message_count)
                    .then_with(|| right.updated_at.cmp(&left.updated_at))
            });
            sessions
        }
    }
}

fn is_header(item: &OverlayItem) -> bool {
    item.data
        .get("agent_center_header")
        .and_then(Value::as_bool)
        == Some(true)
}

fn header(label: &str, count: usize) -> OverlayItem {
    OverlayItem {
        label: format!("▾ {label}  {count}"),
        detail: String::new(),
        data: json!({"agent_center_header": true, "group": label}),
    }
}

fn push_group(items: &mut Vec<OverlayItem>, label: &str, sessions: Vec<SessionInfo>) {
    if sessions.is_empty() {
        return;
    }
    items.push(header(label, sessions.len()));
    items.extend(sessions.iter().map(picker_item));
}

fn selectable_indices(overlay: &Overlay) -> Vec<usize> {
    overlay
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| (!is_header(item)).then_some(index))
        .collect()
}

fn sync_detail(overlay: &mut Overlay) {
    if overlay
        .picker
        .as_ref()
        .is_some_and(|picker| picker.show_help)
    {
        overlay.detail = Some(AGENT_CENTER_HELP.to_owned());
        return;
    }
    overlay.detail = overlay
        .items
        .get(overlay.selected)
        .filter(|item| !is_header(item))
        .map(|item| item.detail.clone())
        .or_else(|| {
            overlay
                .items
                .iter()
                .find(|item| !is_header(item))
                .map(|item| item.detail.clone())
        });
}

fn select_first(overlay: &mut Overlay) {
    if let Some(index) = selectable_indices(overlay).first().copied() {
        overlay.selected = index;
    }
    sync_detail(overlay);
}

fn select_last(overlay: &mut Overlay) {
    if let Some(index) = selectable_indices(overlay).last().copied() {
        overlay.selected = index;
    }
    sync_detail(overlay);
}

fn move_selection(overlay: &mut Overlay, delta: isize) {
    let indices = selectable_indices(overlay);
    if indices.is_empty() {
        return;
    }
    let current = indices
        .iter()
        .position(|index| *index == overlay.selected)
        .unwrap_or(0) as isize;
    let next = (current + delta).clamp(0, indices.len().saturating_sub(1) as isize) as usize;
    overlay.selected = indices[next];
    sync_detail(overlay);
}

fn jump_group(overlay: &mut Overlay, direction: isize) {
    let headers = overlay
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| is_header(item).then_some(index))
        .collect::<Vec<_>>();
    if headers.is_empty() {
        return;
    }
    let current = headers
        .iter()
        .rposition(|index| *index <= overlay.selected)
        .unwrap_or(0) as isize
        + direction;
    let Some(&target) = usize::try_from(current)
        .ok()
        .and_then(|index| headers.get(index))
    else {
        return;
    };
    if let Some(index) =
        (target + 1..overlay.items.len()).find(|index| !is_header(&overlay.items[*index]))
    {
        overlay.selected = index;
        sync_detail(overlay);
    }
}

pub(super) fn agent_center_hover_index(overlay: &mut Overlay, index: usize) -> bool {
    if overlay
        .items
        .get(index)
        .is_some_and(|item| !is_header(item))
    {
        overlay.selected = index;
        sync_detail(overlay);
        true
    } else {
        false
    }
}

pub(super) fn agent_center_move_selection(overlay: &mut Overlay, amount: isize) {
    move_selection(overlay, amount);
}

pub(super) fn agent_center_top_bottom(overlay: &mut Overlay, bottom: bool) {
    if bottom {
        select_last(overlay);
    } else {
        select_first(overlay);
    }
}

pub(super) fn agent_center_footer(overlay: &Overlay) -> String {
    let Some(picker) = overlay.picker.as_ref() else {
        return "esc close".to_owned();
    };
    if overlay.loading {
        return "Loading agent command center…".to_owned();
    }
    if let Some(session_id) = picker.confirm_delete.as_deref() {
        return format!("Delete session {session_id}?  y confirm · esc cancel");
    }
    if picker.show_help {
        return "? close help · esc close".to_owned();
    }
    if picker.focus == SessionPickerFocus::Search {
        let sort = match picker.sort {
            SessionSort::Updated => "updated",
            SessionSort::Created => "created",
            SessionSort::Title => "title",
            SessionSort::Messages => "messages",
        };
        return format!(
            "type to search · tab sort ({sort}) · ctrl+g group ({}) · enter resume · esc back",
            picker.grouping.label()
        );
    }
    let status = picker
        .status
        .as_deref()
        .map(|status| format!("{status}  ·  "))
        .unwrap_or_default();
    format!(
        "{status}↑↓ · enter resume · n new · / search · tab {} · ctrl+g {} · ? help · esc",
        picker.status_filter.label(),
        picker.grouping.label()
    )
}

pub(super) fn refresh_agent_center_overlay(overlay: &mut Overlay) {
    let selected_id = overlay
        .items
        .get(overlay.selected)
        .filter(|item| !is_header(item))
        .and_then(|item| item.data.get("session_id"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let (include_hidden, grouping, status_filter, sort, show_help) = {
        let Some(picker) = overlay.picker.as_ref() else {
            return;
        };
        (
            picker.include_hidden,
            picker.grouping,
            picker.status_filter,
            picker.sort,
            picker.show_help,
        )
    };
    let query = overlay.filter.clone();
    let mut visible = overlay
        .picker
        .as_ref()
        .map(|picker| {
            picker
                .all
                .iter()
                .filter(|session| include_hidden || !session.hidden)
                .filter(|session| matches_query(session, &query))
                .filter(|session| status_filter_matches(session, status_filter))
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let (pinned, rest): (Vec<_>, Vec<_>) = visible.drain(..).partition(|session| session.pinned);
    let (archived, active): (Vec<_>, Vec<_>) =
        rest.into_iter().partition(|session| session.archived);
    let mut items = Vec::new();
    push_group(&mut items, "Pinned", order_group_sessions(pinned, sort));
    let mut groups: BTreeMap<(u8, String), Vec<SessionInfo>> = BTreeMap::new();
    for session in active {
        let key = group_key(&session, grouping);
        groups.entry(key).or_default().push(session);
    }
    for ((_, label), sessions) in groups {
        push_group(&mut items, &label, order_group_sessions(sessions, sort));
    }
    push_group(&mut items, "Archived", order_group_sessions(archived, sort));
    overlay.items = items;
    overlay.selected = selected_id
        .and_then(|id| {
            overlay
                .items
                .iter()
                .position(|item| item.data["session_id"] == id)
        })
        .unwrap_or_else(|| selectable_indices(overlay).first().copied().unwrap_or(0));
    overlay.loading = false;
    overlay.loading_more = false;
    overlay.next_cursor = overlay
        .picker
        .as_ref()
        .and_then(|picker| picker.next_cursor);
    if show_help {
        overlay.detail = Some(AGENT_CENTER_HELP.to_owned());
    } else {
        sync_detail(overlay);
    }
    overlay.footer = agent_center_footer(overlay);
}

impl AppState {
    pub(crate) fn open_agent_center(&mut self) -> Vec<AppAction> {
        let request_id = self.next_picker_request_id;
        self.next_picker_request_id += 1;
        let mut picker = SessionPicker::new(SessionPickerMode::AgentCenter);
        picker.request_id = request_id;
        picker.archive = ArchiveFilter::All;
        let mut overlay = Overlay::loading(OverlayKind::AgentCenter);
        overlay.title = OverlayKind::AgentCenter.title().to_owned();
        overlay.picker = Some(picker);
        let workspace = self.snapshot.workspace.clone();
        let action = self.reload_session_picker(&mut overlay, &workspace);
        self.overlay_return = None;
        self.overlay = Some(overlay);
        vec![action]
    }

    pub(super) fn handle_agent_center_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> (bool, Vec<AppAction>) {
        let focus = overlay
            .picker
            .as_ref()
            .map(|picker| picker.focus)
            .unwrap_or(SessionPickerFocus::List);
        if focus == SessionPickerFocus::Search {
            return self.handle_agent_center_search_key(overlay, key);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') if !ctrl => (false, Vec::new()),
            KeyCode::Up if shift => {
                jump_group(overlay, -1);
                (true, Vec::new())
            }
            KeyCode::Down if shift => {
                jump_group(overlay, 1);
                (true, Vec::new())
            }
            KeyCode::Up => {
                move_selection(overlay, -1);
                (true, Vec::new())
            }
            KeyCode::Down => {
                move_selection(overlay, 1);
                (true, Vec::new())
            }
            KeyCode::PageUp => {
                move_selection(overlay, -10);
                (true, Vec::new())
            }
            KeyCode::PageDown => {
                move_selection(overlay, 10);
                (true, Vec::new())
            }
            KeyCode::Home => {
                select_first(overlay);
                (true, Vec::new())
            }
            KeyCode::End => {
                select_last(overlay);
                (true, Vec::new())
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let delta = if key.code == KeyCode::BackTab || shift {
                    -1
                } else {
                    1
                };
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.status_filter = picker.status_filter.cycle(delta);
                    picker.status = None;
                }
                refresh_session_overlay(overlay);
                (true, Vec::new())
            }
            KeyCode::Char('g') if ctrl => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.grouping = picker.grouping.cycle(1);
                    picker.status = None;
                }
                refresh_session_overlay(overlay);
                (true, Vec::new())
            }
            KeyCode::Char('g') if !alt => {
                select_first(overlay);
                (true, Vec::new())
            }
            KeyCode::Char('G') if !alt => {
                select_last(overlay);
                (true, Vec::new())
            }
            KeyCode::Char('/') | KeyCode::F(3) => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.focus = SessionPickerFocus::Search;
                    picker.show_help = false;
                }
                overlay.footer = agent_center_footer(overlay);
                (true, Vec::new())
            }
            KeyCode::Enter | KeyCode::Char('o') if !ctrl && !alt => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                (false, vec![AppAction::SwitchSession(session.session_id)])
            }
            KeyCode::Char('n') if !ctrl && !alt => (false, vec![AppAction::CreateSession]),
            KeyCode::Char('w') if !ctrl && !alt => {
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::AgentNewWorktree,
                    title: "New worktree task (worktree name)".to_owned(),
                    input: String::new(),
                    cursor: 0,
                    mask: false,
                    error: None,
                }));
                (true, Vec::new())
            }
            KeyCode::Char('f') if !ctrl && !alt => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                (
                    false,
                    vec![AppAction::ForkSession(Some(session.session_id))],
                )
            }
            KeyCode::Char('r') if !ctrl && !alt => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                let current = session.name.unwrap_or_default();
                let cursor = current.len();
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::AgentRename {
                        session_id: session.session_id.clone(),
                        current: current.clone(),
                    },
                    title: format!("Rename {}", short_id(&session.session_id)),
                    input: current,
                    cursor,
                    mask: false,
                    error: None,
                }));
                (true, Vec::new())
            }
            KeyCode::Char('x') if !ctrl && !alt => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.status = Some(format!("stopping {}", short_id(&session.session_id)));
                }
                (
                    true,
                    vec![self.rpc_action(
                        RpcTag::AgentCenterAction {
                            label: "session stop requested".to_owned(),
                        },
                        methods::SESSION_STOP,
                        json!({"session_id": session.session_id}),
                    )],
                )
            }
            KeyCode::Char('a') if !ctrl && !alt => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                let archived = !session.archived;
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.status = Some(format!(
                        "{} {}...",
                        if archived { "archiving" } else { "unarchiving" },
                        short_id(&session.session_id)
                    ));
                }
                (
                    true,
                    vec![AppAction::ArchiveSession {
                        session_id: session.session_id,
                        archived,
                    }],
                )
            }
            KeyCode::Char('d') | KeyCode::Backspace | KeyCode::Delete if !ctrl && !alt => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.confirm_delete = Some(session.session_id);
                }
                overlay.footer = agent_center_footer(overlay);
                (true, Vec::new())
            }
            KeyCode::Char('h') if !ctrl && !alt => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                let hidden = !session.hidden;
                (
                    true,
                    vec![self.rpc_action(
                        RpcTag::AgentCenterAction {
                            label: if hidden {
                                "session hidden".to_owned()
                            } else {
                                "session shown".to_owned()
                            },
                        },
                        methods::SESSION_HIDE,
                        json!({"session_id": session.session_id, "hidden": hidden}),
                    )],
                )
            }
            KeyCode::Char('p') if !ctrl && !alt => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                let pinned = !session.pinned;
                (
                    true,
                    vec![self.rpc_action(
                        RpcTag::AgentCenterAction {
                            label: if pinned {
                                "session pinned".to_owned()
                            } else {
                                "session unpinned".to_owned()
                            },
                        },
                        methods::SESSION_PIN,
                        json!({"session_id": session.session_id, "pinned": pinned}),
                    )],
                )
            }
            KeyCode::Char('v') if !ctrl && !alt => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.include_hidden = !picker.include_hidden;
                    picker.status = Some(format!(
                        "hidden sessions {}",
                        if picker.include_hidden {
                            "shown"
                        } else {
                            "hidden"
                        }
                    ));
                }
                let workspace = self.snapshot.workspace.clone();
                let action = self.reload_session_picker(overlay, &workspace);
                (true, vec![action])
            }
            KeyCode::Char('?') => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.show_help = !picker.show_help;
                }
                refresh_session_overlay(overlay);
                (true, Vec::new())
            }
            KeyCode::Char(value) if !ctrl && !alt && !value.is_control() => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.focus = SessionPickerFocus::Search;
                    picker.show_help = false;
                }
                overlay.filter_cursor = 0;
                insert_at_cursor(&mut overlay.filter, &mut overlay.filter_cursor, value);
                overlay.selected = 0;
                refresh_session_overlay(overlay);
                (true, Vec::new())
            }
            _ => (true, Vec::new()),
        }
    }

    fn handle_agent_center_search_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> (bool, Vec<AppAction>) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let mut changed = false;
        match key.code {
            KeyCode::Esc => {
                if overlay.filter.is_empty() {
                    return (false, Vec::new());
                }
                overlay.filter.clear();
                overlay.filter_cursor = 0;
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.focus = SessionPickerFocus::List;
                }
                refresh_session_overlay(overlay);
                return (true, Vec::new());
            }
            KeyCode::Up => move_selection(overlay, -1),
            KeyCode::Down => move_selection(overlay, 1),
            KeyCode::PageUp => move_selection(overlay, -10),
            KeyCode::PageDown => move_selection(overlay, 10),
            KeyCode::Enter => {
                let Some(session) = selected_session(overlay) else {
                    return (true, Vec::new());
                };
                return (false, vec![AppAction::SwitchSession(session.session_id)]);
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let delta = if key.code == KeyCode::BackTab
                    || key.modifiers.contains(KeyModifiers::SHIFT)
                {
                    -1
                } else {
                    1
                };
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.sort = cycle_sort(picker.sort, delta);
                }
                refresh_session_overlay(overlay);
                return (true, Vec::new());
            }
            KeyCode::Char('g') if ctrl => {
                if let Some(picker) = overlay.picker.as_mut() {
                    picker.grouping = picker.grouping.cycle(1);
                }
                refresh_session_overlay(overlay);
                return (true, Vec::new());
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
        }
        (true, Vec::new())
    }
}

fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}
