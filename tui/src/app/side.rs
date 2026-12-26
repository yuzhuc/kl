use super::*;

const SIDE_RENAME_BLOCK_MESSAGE: &str = "Side conversations cannot be renamed.";
const SIDE_UNAVAILABLE_HINT: &str = "Use /side to return to the parent conversation first.";

impl AppState {
    fn is_side_conversation(&self) -> bool {
        self.snapshot.kind == SessionKind::Side
    }

    fn side_message(&mut self, message: impl Into<String>) {
        self.items.push(ChatItem {
            kind: ChatItemKind::Info(message.into()),
        });
    }

    fn side_error(&mut self, message: impl Into<String>) {
        self.items.push(ChatItem {
            kind: ChatItemKind::Error(message.into()),
        });
    }

    pub(super) fn handle_side_command(
        &mut self,
        command: &str,
        args: &str,
    ) -> Option<Vec<AppAction>> {
        if command == "/side" {
            return Some(self.command_side(args));
        }
        if command == "/btw" {
            return Some(self.command_btw(args));
        }
        if !self.is_side_conversation() {
            return None;
        }
        if command == "/rename" {
            self.side_error(SIDE_RENAME_BLOCK_MESSAGE);
            return Some(Vec::new());
        }
        if matches!(
            command,
            "/fork"
                | "/new"
                | "/new-context"
                | "/compact"
                | "/goal"
                | "/persistent"
                | "/plan"
                | "/subagent"
                | "/subagents"
                | "/worktree"
                | "/archive"
                | "/delete"
                | "/cd"
                | "/init"
                | "/clear"
                | "/permissions"
                | "/provider"
                | "/auth"
                | "/model"
                | "/effort"
                | "/attach"
                | "/memory"
                | "/skills"
                | "/plugins"
                | "/mcp"
        ) {
            self.side_error(format!(
                "'{command}' is unavailable in side conversations. {SIDE_UNAVAILABLE_HINT}"
            ));
            return Some(Vec::new());
        }
        None
    }

    pub(super) fn focus_main_composer(&mut self) -> Vec<AppAction> {
        if self.is_side_conversation() {
            self.overlay = None;
            self.popup = None;
            return self.toggle_side_conversation();
        }
        if self.backtrack.active {
            let actions = self.cancel_backtrack();
            self.overlay = None;
            self.popup = None;
            return actions;
        }
        self.overlay = None;
        self.popup = None;
        Vec::new()
    }

    pub(super) fn toggle_side_conversation(&mut self) -> Vec<AppAction> {
        if self.is_side_conversation() {
            if let Some(parent_session_id) = self.snapshot.parent_session_id.clone() {
                return vec![AppAction::SwitchSession(parent_session_id)];
            }
            self.side_error("side conversation has no parent session");
            return Vec::new();
        }
        if self.snapshot.kind == SessionKind::Subagent {
            self.side_error("side conversations require a main session");
            return Vec::new();
        }
        vec![AppAction::StartSide {
            parent_session_id: self.snapshot.session_id.clone(),
            prompt: None,
        }]
    }

    fn command_side(&mut self, args: &str) -> Vec<AppAction> {
        let args = args.trim();
        if self.is_side_conversation() {
            return match args {
                "" => self
                    .snapshot
                    .parent_session_id
                    .clone()
                    .map(|parent| vec![AppAction::SwitchSession(parent)])
                    .unwrap_or_else(|| {
                        self.side_error("side conversation has no parent session");
                        Vec::new()
                    }),
                "close" => self.confirm_close_side(),
                _ => {
                    self.side_message(
                        "A side conversation is already open. Use /side to return or /side close to discard it.",
                    );
                    Vec::new()
                }
            };
        }
        if self.snapshot.kind == SessionKind::Subagent {
            self.side_error("side conversations require a main session");
            return Vec::new();
        }
        if args == "close" {
            self.side_message("not in a side conversation");
            return Vec::new();
        }
        vec![AppAction::StartSide {
            parent_session_id: self.snapshot.session_id.clone(),
            prompt: (!args.is_empty()).then(|| args.to_owned()),
        }]
    }

    fn command_btw(&mut self, args: &str) -> Vec<AppAction> {
        if self.is_side_conversation() {
            self.side_error(format!(
                "'/btw' is unavailable in side conversations. {SIDE_UNAVAILABLE_HINT}"
            ));
            return Vec::new();
        }
        if self.snapshot.kind == SessionKind::Subagent {
            self.side_error("side conversations require a main session");
            return Vec::new();
        }
        let prompt = args.trim();
        if prompt.is_empty() {
            self.side_error("usage: /btw <question>");
            return Vec::new();
        }
        vec![AppAction::StartSide {
            parent_session_id: self.snapshot.session_id.clone(),
            prompt: Some(prompt.to_owned()),
        }]
    }

    fn confirm_close_side(&mut self) -> Vec<AppAction> {
        if self.active_turn.is_some() || self.turn_starting {
            self.side_message("stop or cancel the active side turn before closing it");
            return Vec::new();
        }
        let Some(parent_session_id) = self.snapshot.parent_session_id.clone() else {
            self.side_error("side conversation has no parent session");
            return Vec::new();
        };
        self.modals.push_back(Modal::Confirm(ConfirmModal {
            title: "Close side conversation".to_owned(),
            message: format!(
                "Close and discard side conversation {}? Its transcript and queued prompts will be deleted.",
                self.snapshot.session_id
            ),
            confirm_label: "Close".to_owned(),
            action: ConfirmAction::CloseSide {
                session_id: self.snapshot.session_id.clone(),
                parent_session_id,
            },
            selected: 0,
            dangerous: true,
        }));
        Vec::new()
    }
}
