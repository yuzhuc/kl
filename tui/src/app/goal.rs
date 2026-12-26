//! Session goal commands, overlay state and summaries.

use super::*;

pub(super) const GOAL_USAGE: &str = "Usage: /goal [<objective>|clear|edit|pause|resume|complete]";
const MAX_GOAL_OBJECTIVE_BYTES: usize = 700;

fn goal_status_label(status: GoalStatus) -> &'static str {
    match status {
        GoalStatus::Active => "active",
        GoalStatus::Paused => "paused",
        GoalStatus::Blocked => "stalled",
        GoalStatus::UsageLimited => "usage limited",
        GoalStatus::BudgetLimited => "limited by budget",
        GoalStatus::Complete => "complete",
    }
}

fn goal_status_bar_label(status: GoalStatus) -> &'static str {
    match status {
        GoalStatus::Active => "active",
        GoalStatus::Paused => "paused",
        GoalStatus::Blocked => "stalled",
        GoalStatus::UsageLimited => "usage limited",
        GoalStatus::BudgetLimited => "budget limited",
        GoalStatus::Complete => "complete",
    }
}

fn format_goal_elapsed_seconds(seconds: u64) -> String {
    if seconds < 60 {
        return format!("{seconds}s");
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m");
    }
    let hours = minutes / 60;
    let remaining_minutes = minutes % 60;
    if hours >= 24 {
        return format!("{}d {}h {remaining_minutes}m", hours / 24, hours % 24);
    }
    if remaining_minutes == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h {remaining_minutes}m")
    }
}

fn format_goal_tokens(tokens: u64) -> String {
    if tokens < 1_000 {
        return tokens.to_string();
    }
    if tokens < 1_000_000 {
        return format_compact_goal_amount(tokens as f64 / 1_000.0, "K");
    }
    format_compact_goal_amount(tokens as f64 / 1_000_000.0, "M")
}

fn format_compact_goal_amount(value: f64, suffix: &str) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < f64::EPSILON {
        format!("{rounded:.0}{suffix}")
    } else {
        format!("{rounded:.1}{suffix}")
    }
}

fn goal_commands_hint(status: GoalStatus) -> &'static str {
    match status {
        GoalStatus::Active => "Commands: /goal edit, /goal pause, /goal clear",
        GoalStatus::Paused | GoalStatus::Blocked | GoalStatus::UsageLimited => {
            "Commands: /goal edit, /goal resume, /goal clear"
        }
        GoalStatus::BudgetLimited | GoalStatus::Complete => "Commands: /goal edit, /goal clear",
    }
}

fn goal_summary_text(goal: Option<&SessionGoal>) -> String {
    let Some(goal) = goal else {
        return format!(
            "No goal is currently set.\n\n{GOAL_USAGE}\nExample: /goal improve benchmark coverage"
        );
    };
    let mut lines = vec![
        format!("Status: {}", goal_status_label(goal.status)),
        format!("Objective: {}", goal.objective),
        format!(
            "Time used: {}",
            format_goal_elapsed_seconds(goal.time_used_seconds)
        ),
        format!("Tokens used: {}", format_goal_tokens(goal.tokens_used)),
    ];
    if let Some(token_budget) = goal.token_budget {
        lines.push(format!(
            "Token budget: {}",
            format_goal_tokens(token_budget)
        ));
    }
    lines.push(String::new());
    lines.push(goal_commands_hint(goal.status).to_owned());
    lines.join("\n")
}

fn goal_usage_summary(goal: &SessionGoal) -> String {
    let mut parts = vec![format!("Objective: {}", goal.objective)];
    if goal.time_used_seconds > 0 {
        parts.push(format!(
            "Time: {}.",
            format_goal_elapsed_seconds(goal.time_used_seconds)
        ));
    }
    if let Some(token_budget) = goal.token_budget {
        parts.push(format!(
            "Tokens: {}/{}.",
            format_goal_tokens(goal.tokens_used),
            format_goal_tokens(token_budget)
        ));
    }
    parts.join(" ")
}

fn edited_goal_status(status: GoalStatus) -> GoalStatus {
    match status {
        GoalStatus::BudgetLimited | GoalStatus::Complete => GoalStatus::Active,
        other => other,
    }
}

fn validate_goal_objective(objective: &str) -> Result<&str, String> {
    let objective = objective.trim();
    if objective.is_empty() {
        return Err(GOAL_USAGE.to_owned());
    }
    if objective.len() > MAX_GOAL_OBJECTIVE_BYTES {
        return Err(format!(
            "goal objective must be at most {MAX_GOAL_OBJECTIVE_BYTES} bytes"
        ));
    }
    Ok(objective)
}

impl AppState {
    pub(super) fn command_goal(&mut self, args: &str) -> Vec<AppAction> {
        let trimmed = args.trim();
        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
            "" if self.persistent_supported() => {
                if self.reasoning_effort.eq_ignore_ascii_case("persistent") {
                    Vec::new()
                } else {
                    self.command_persistent("")
                }
            }
            "" => self.open_overlay(OverlayKind::Goal),
            "clear" => vec![self.goal_clear_action()],
            "pause" => self.goal_status_action(GoalStatus::Paused),
            "resume" => self.goal_status_action(GoalStatus::Active),
            "complete" => self.goal_status_action(GoalStatus::Complete),
            "edit" => self.open_goal_editor(),
            _ if lower.starts_with("edit ") => self.submit_goal_edit(trimmed[5..].trim()),
            _ => self.submit_goal_objective(trimmed),
        }
    }

    pub(super) fn submit_goal_objective(&mut self, objective: &str) -> Vec<AppAction> {
        let objective = match validate_goal_objective(objective) {
            Ok(objective) => objective,
            Err(error) => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(error),
                });
                return Vec::new();
            }
        };
        if let Some(current) = self
            .goal
            .as_ref()
            .filter(|goal| goal.status != GoalStatus::Complete)
        {
            self.modals.push_back(Modal::Confirm(ConfirmModal {
                title: "Replace goal".to_owned(),
                message: format!(
                    "Replace the current goal?\n\nCurrent: {}\nNew: {objective}",
                    current.objective
                ),
                confirm_label: "Replace".to_owned(),
                action: ConfirmAction::ReplaceGoal {
                    objective: objective.to_owned(),
                },
                selected: 0,
                dangerous: true,
            }));
            return Vec::new();
        }
        self.goal_set_action(objective.to_owned(), GoalStatus::Active)
    }

    pub(super) fn open_goal_editor(&mut self) -> Vec<AppAction> {
        let Some(goal) = self.goal.as_ref() else {
            return self.open_overlay(OverlayKind::Goal);
        };
        self.modals.push_back(Modal::Prompt(PromptModal {
            kind: PromptKind::GoalEdit,
            title: "Edit goal objective".to_owned(),
            input: goal.objective.clone(),
            cursor: goal.objective.len(),
            mask: false,
            error: None,
        }));
        Vec::new()
    }

    pub(super) fn submit_goal_edit(&mut self, objective: &str) -> Vec<AppAction> {
        let objective = match validate_goal_objective(objective) {
            Ok(objective) => objective,
            Err(error) => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(error),
                });
                return Vec::new();
            }
        };
        let status = self
            .goal
            .as_ref()
            .map(|goal| edited_goal_status(goal.status))
            .unwrap_or(GoalStatus::Active);
        self.goal_set_action(objective.to_owned(), status)
    }

    pub(super) fn goal_set_action(&self, objective: String, status: GoalStatus) -> Vec<AppAction> {
        vec![self.rpc_action(
            RpcTag::GoalSet,
            methods::SESSION_GOAL_SET,
            json!({
                "session_id": self.snapshot.session_id,
                "objective": objective,
                "status": status,
            }),
        )]
    }

    fn goal_status_action(&mut self, status: GoalStatus) -> Vec<AppAction> {
        if self.goal.is_none() {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info(format!(
                    "No goal is set. Use `/goal <objective>` to create one.\n{GOAL_USAGE}"
                )),
            });
            return Vec::new();
        }
        vec![self.rpc_action(
            RpcTag::GoalSet,
            methods::SESSION_GOAL_SET,
            json!({
                "session_id": self.snapshot.session_id,
                "status": status,
            }),
        )]
    }

    fn goal_clear_action(&self) -> AppAction {
        self.rpc_action(
            RpcTag::GoalClear,
            methods::SESSION_GOAL_CLEAR,
            json!({"session_id": self.snapshot.session_id}),
        )
    }

    pub(super) fn apply_goal_status(&mut self, result: &Value) {
        self.goal = result
            .get("goal")
            .and_then(|goal| serde_json::from_value::<Option<SessionGoal>>(goal.clone()).ok())
            .flatten();
    }

    pub(super) fn handle_goal_updated(&mut self, data: &Value) {
        self.goal = data
            .get("goal")
            .and_then(|goal| serde_json::from_value::<Option<SessionGoal>>(goal.clone()).ok())
            .flatten();
        self.sync_goal_overlay();
    }

    pub(super) fn populate_goal_overlay(&mut self, overlay: &mut Overlay, result: Value) {
        match serde_json::from_value::<SessionGoalGetResult>(result) {
            Ok(response) => {
                self.goal = response.goal;
                overlay.loading = false;
                self.refresh_goal_overlay(overlay);
            }
            Err(error) => {
                overlay.loading = false;
                overlay.detail = Some(format!("invalid goal response: {error}"));
            }
        }
    }

    fn refresh_goal_overlay(&self, overlay: &mut Overlay) {
        overlay.title = OverlayKind::Goal.title().to_owned();
        overlay.loading = false;
        overlay.detail = Some(goal_summary_text(self.goal.as_ref()));
        overlay.items = self.goal_overlay_items();
        overlay.footer = "↑↓ choose · Enter run · r refresh · Esc close".to_owned();
        overlay.selected = overlay.selected.min(overlay.items.len().saturating_sub(1));
    }

    fn goal_overlay_items(&self) -> Vec<OverlayItem> {
        let Some(goal) = self.goal.as_ref() else {
            return vec![OverlayItem {
                label: "set goal…".to_owned(),
                detail: "Type an objective to create a goal".to_owned(),
                data: json!({"goal_action": "edit"}),
            }];
        };
        let edit_label = if goal.status == GoalStatus::Complete {
            "reopen goal"
        } else {
            "edit goal"
        };
        let mut items = vec![OverlayItem {
            label: edit_label.to_owned(),
            detail: goal.objective.clone(),
            data: json!({"goal_action": "edit"}),
        }];
        match goal.status {
            GoalStatus::Active => items.push(OverlayItem {
                label: "pause goal".to_owned(),
                detail: "Stop automatic continuation and keep the goal".to_owned(),
                data: json!({"goal_action": "pause"}),
            }),
            GoalStatus::Paused | GoalStatus::Blocked | GoalStatus::UsageLimited => {
                items.push(OverlayItem {
                    label: "resume goal".to_owned(),
                    detail: "Mark active and continue when idle".to_owned(),
                    data: json!({"goal_action": "resume"}),
                })
            }
            GoalStatus::BudgetLimited | GoalStatus::Complete => {}
        }
        items.push(OverlayItem {
            label: "clear goal".to_owned(),
            detail: "Remove the persisted goal".to_owned(),
            data: json!({"goal_action": "clear"}),
        });
        items
    }

    pub(super) fn activate_goal_overlay(
        &mut self,
        overlay: Overlay,
        item: &OverlayItem,
    ) -> Vec<AppAction> {
        let action = item.data["goal_action"].as_str().unwrap_or_default();
        self.overlay = Some(overlay);
        match action {
            "edit" => self.open_goal_editor(),
            "pause" => self.goal_status_action(GoalStatus::Paused),
            "resume" => self.goal_status_action(GoalStatus::Active),
            "clear" => vec![self.goal_clear_action()],
            _ => Vec::new(),
        }
    }

    fn sync_goal_overlay(&mut self) {
        if self
            .overlay
            .as_ref()
            .is_some_and(|overlay| overlay.kind == OverlayKind::Goal)
        {
            let mut overlay = self.overlay.take().expect("goal overlay was checked");
            self.refresh_goal_overlay(&mut overlay);
            self.overlay = Some(overlay);
        }
    }

    pub(super) fn apply_goal_set_result(&mut self, result: Result<Value, String>) {
        match result {
            Ok(value) => match serde_json::from_value::<SessionGoalSetResult>(value) {
                Ok(response) => {
                    let title = format!("Goal {}", goal_status_label(response.goal.status));
                    let summary = goal_usage_summary(&response.goal);
                    self.goal = Some(response.goal);
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info(format!("{title}\n{summary}")),
                    });
                    self.sync_goal_overlay();
                }
                Err(error) => self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!("invalid goal response: {error}")),
                }),
            },
            Err(error) => self.items.push(ChatItem {
                kind: ChatItemKind::Error(format!("goal update failed: {error}")),
            }),
        }
    }

    pub(super) fn apply_goal_clear_result(&mut self, result: Result<Value, String>) {
        match result {
            Ok(value) => match serde_json::from_value::<SessionGoalClearResult>(value) {
                Ok(response) => {
                    self.goal = None;
                    self.items.push(ChatItem {
                        kind: ChatItemKind::Info(if response.cleared {
                            "Goal cleared".to_owned()
                        } else {
                            "No goal to clear".to_owned()
                        }),
                    });
                    self.sync_goal_overlay();
                }
                Err(error) => self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!("invalid goal response: {error}")),
                }),
            },
            Err(error) => self.items.push(ChatItem {
                kind: ChatItemKind::Error(format!("goal clear failed: {error}")),
            }),
        }
    }

    pub(super) fn goal_status_summary(&self) -> Option<String> {
        self.goal
            .as_ref()
            .map(|goal| format!("goal {}", goal_status_bar_label(goal.status)))
    }

    pub(super) fn goal_status_text(&self) -> String {
        match &self.goal {
            Some(goal) => format!(
                "goal: {}\ntokens: {} / {}\ngoal time: {}",
                goal_status_label(goal.status),
                format_goal_tokens(goal.tokens_used),
                goal.token_budget
                    .map(format_goal_tokens)
                    .unwrap_or_else(|| "unlimited".to_owned()),
                format_goal_elapsed_seconds(goal.time_used_seconds)
            ),
            None => "goal: none".to_owned(),
        }
    }
}
