use super::{
    AppAction, AppState, ConfirmAction, ConfirmModal, Modal, Overlay, OverlayItem, OverlayKind,
    PromptKind, PromptModal, RpcTag,
};
use crate::protocol::{SubagentListResult, methods};
use crossterm::event::{KeyCode, KeyEvent};
use serde_json::{Value, json};

const SUBAGENTS_FOOTER: &str =
    "↑↓ choose · enter switch · m message · x interrupt · c close · r refresh · esc close";

impl AppState {
    pub(super) fn open_subagents_overlay(&mut self) -> Vec<AppAction> {
        let mut overlay = Overlay::loading(OverlayKind::Subagents);
        overlay.footer = SUBAGENTS_FOOTER.to_owned();
        let parent_session_id = self.snapshot.session_id.clone();
        let action = self.rpc_action(
            RpcTag::Overlay(OverlayKind::Subagents),
            methods::SUBAGENT_LIST,
            json!({"parent_session_id": parent_session_id}),
        );
        self.overlay = Some(overlay);
        vec![action]
    }

    pub(super) fn handle_subagents_key(
        &mut self,
        overlay: &mut Overlay,
        key: KeyEvent,
    ) -> Option<(bool, Vec<AppAction>)> {
        let selected = || {
            overlay
                .items
                .get(overlay.selected)
                .and_then(|item| item.data.get("session_id"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        match key.code {
            KeyCode::Char('r') => Some((false, self.open_subagents_overlay())),
            KeyCode::Char('m') => {
                let Some(session_id) = selected() else {
                    return Some((true, Vec::new()));
                };
                self.modals.push_back(Modal::Prompt(PromptModal {
                    kind: PromptKind::SubagentMessage(session_id.clone()),
                    title: format!("Message subagent {}", short_id(&session_id)),
                    input: String::new(),
                    cursor: 0,
                    mask: false,
                    error: None,
                }));
                Some((true, Vec::new()))
            }
            KeyCode::Char('x') => {
                let Some(session_id) = selected() else {
                    return Some((true, Vec::new()));
                };
                Some((
                    true,
                    vec![self.rpc_action(
                        RpcTag::SubagentAction {
                            label: "subagent interrupted".to_owned(),
                            open_overlay: false,
                        },
                        methods::SUBAGENT_INTERRUPT,
                        json!({"session_id": session_id}),
                    )],
                ))
            }
            KeyCode::Char('c') => {
                let Some(session_id) = selected() else {
                    return Some((true, Vec::new()));
                };
                self.modals.push_back(Modal::Confirm(ConfirmModal {
                    title: "Close subagent".to_owned(),
                    message: format!(
                        "Close subagent {}? Its running turn will be interrupted.",
                        short_id(&session_id)
                    ),
                    confirm_label: "Close".to_owned(),
                    action: ConfirmAction::CloseSubagent { session_id },
                    selected: 0,
                    dangerous: true,
                }));
                Some((true, Vec::new()))
            }
            _ => None,
        }
    }

    pub(super) fn populate_subagents_overlay(&mut self, overlay: &mut Overlay, result: Value) {
        let list = match serde_json::from_value::<SubagentListResult>(result) {
            Ok(list) => list,
            Err(error) => {
                overlay.footer = SUBAGENTS_FOOTER.to_owned();
                overlay.detail = Some(format!("invalid subagent list response: {error}"));
                return;
            }
        };
        overlay.footer = SUBAGENTS_FOOTER.to_owned();
        overlay.items = list
            .subagents
            .into_iter()
            .map(|subagent| {
                let title = subagent
                    .name
                    .clone()
                    .or_else(|| subagent.task.clone())
                    .unwrap_or_else(|| short_id(&subagent.session_id).to_owned());
                let mut detail = format!(
                    "id: {}\nparent: {}\nstatus: {}\nmessages: {}\ncreated: {}\nupdated: {}",
                    subagent.session_id,
                    subagent.parent_session_id,
                    subagent.status.as_str(),
                    subagent.message_count,
                    subagent.created_at,
                    subagent.updated_at
                );
                if let Some(turn_id) = subagent.active_turn_id.as_deref() {
                    detail.push_str(&format!("\nactive turn: {turn_id}"));
                }
                if let Some(message) = subagent.last_message.as_deref() {
                    detail.push_str(&format!("\nlast message: {message}"));
                }
                OverlayItem {
                    label: format!(
                        "{title} · {} · {} msgs · {}",
                        subagent.status.as_str(),
                        subagent.message_count,
                        subagent.session_id
                    ),
                    detail,
                    data: serde_json::to_value(&subagent).unwrap_or(Value::Null),
                }
            })
            .collect();
        if overlay.items.is_empty() {
            overlay.detail = Some(
                "No subagents for this session. Start one with /subagent <prompt>.".to_owned(),
            );
        }
    }
}

fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}
