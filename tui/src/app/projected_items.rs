use super::*;
use crate::protocol::exec::{
    CommandExecutionStatus, ItemEvent, McpToolCallStatus, PatchApplyStatus, PatchChangeKind,
    ToolCallStatus, TurnItem, TurnItemDetails, WebSearchStatus,
};

impl AppState {
    pub(super) fn apply_projected_items(
        &mut self,
        events: Vec<ItemEvent>,
        seq: Option<u64>,
    ) -> Vec<AppAction> {
        let mut actions = Vec::new();
        for event in events {
            let (item, completed) = match event {
                ItemEvent::Started { item } | ItemEvent::Updated { item } => (item, false),
                ItemEvent::Completed { item } => (item, true),
            };
            actions.extend(self.apply_projected_item(item, seq, completed));
        }
        actions
    }

    fn apply_projected_item(
        &mut self,
        item: TurnItem,
        seq: Option<u64>,
        completed: bool,
    ) -> Vec<AppAction> {
        let id = item.id.clone();
        let (mut chat, follow, clear_streams, refresh_subagents) = match &item.details {
            TurnItemDetails::UserMessage(payload) => (
                ChatItem {
                    kind: ChatItemKind::User {
                        seq,
                        text: payload.text.clone(),
                        attachments: payload.attachments.clone(),
                    },
                },
                true,
                true,
                false,
            ),
            TurnItemDetails::AgentMessage(payload) => (
                ChatItem {
                    kind: ChatItemKind::Assistant(payload.text.clone()),
                },
                true,
                false,
                false,
            ),
            TurnItemDetails::HookPrompt(payload) => (
                ChatItem {
                    kind: ChatItemKind::Info(backtrack::hook_prompt_text(&payload.fragments)),
                },
                true,
                false,
                false,
            ),
            TurnItemDetails::Reasoning(payload) => (
                ChatItem {
                    kind: ChatItemKind::Reasoning(payload.text.clone()),
                },
                false,
                false,
                false,
            ),
            TurnItemDetails::WebSearch(payload) => {
                let (status, summary) = match payload.status {
                    WebSearchStatus::InProgress => (ToolStatus::Running, "searching web"),
                    WebSearchStatus::Completed => (ToolStatus::Ok, "search completed"),
                    WebSearchStatus::Failed => (ToolStatus::Failed, "search failed"),
                };
                (
                    ChatItem {
                        kind: ChatItemKind::Tool(ToolCell {
                            call_id: id.clone(),
                            name: "web_search".to_owned(),
                            args: payload.query.clone(),
                            summary: summary.to_owned(),
                            output: String::new(),
                            diff: None,
                            status,
                            expanded: false,
                        }),
                    },
                    true,
                    false,
                    false,
                )
            }
            TurnItemDetails::ImageView(payload) => (
                ChatItem {
                    kind: ChatItemKind::Tool(ToolCell {
                        call_id: id.clone(),
                        name: "view_image".to_owned(),
                        args: serde_json::json!({"path": payload.path}).to_string(),
                        summary: if completed {
                            "viewed image"
                        } else {
                            "viewing image"
                        }
                        .to_owned(),
                        output: String::new(),
                        diff: None,
                        status: if completed {
                            ToolStatus::Ok
                        } else {
                            ToolStatus::Running
                        },
                        expanded: false,
                    }),
                },
                true,
                false,
                false,
            ),
            TurnItemDetails::CommandExecution(payload) => {
                let status = match payload.status {
                    CommandExecutionStatus::InProgress => ToolStatus::Running,
                    CommandExecutionStatus::Completed => ToolStatus::Ok,
                    CommandExecutionStatus::Failed | CommandExecutionStatus::Declined => {
                        ToolStatus::Failed
                    }
                };
                let summary = match payload.status {
                    CommandExecutionStatus::InProgress => "running".to_owned(),
                    CommandExecutionStatus::Declined => "declined".to_owned(),
                    CommandExecutionStatus::Completed => payload
                        .exit_code
                        .map(|code| format!("exit {code}"))
                        .unwrap_or_else(|| "completed".to_owned()),
                    CommandExecutionStatus::Failed => payload
                        .exit_code
                        .map(|code| format!("exit {code}"))
                        .unwrap_or_else(|| "failed".to_owned()),
                };
                (
                    ChatItem {
                        kind: ChatItemKind::Tool(ToolCell {
                            call_id: id.clone(),
                            name: "shell".to_owned(),
                            args: payload.command.clone(),
                            summary,
                            output: payload.aggregated_output.clone(),
                            diff: None,
                            status,
                            expanded: false,
                        }),
                    },
                    false,
                    false,
                    false,
                )
            }
            TurnItemDetails::McpToolCall(payload) => {
                let (status, summary) = match payload.status {
                    McpToolCallStatus::InProgress => (
                        ToolStatus::Running,
                        format!("calling {}/{}", payload.server, payload.tool),
                    ),
                    McpToolCallStatus::Completed => {
                        (ToolStatus::Ok, format!("called mcp tool {}", payload.tool))
                    }
                    McpToolCallStatus::Failed => (
                        ToolStatus::Failed,
                        format!("mcp tool {} failed", payload.tool),
                    ),
                };
                (
                    ChatItem {
                        kind: ChatItemKind::Tool(ToolCell {
                            call_id: id.clone(),
                            name: format!("mcp__{}__{}", payload.server, payload.tool),
                            args: pretty_json(&payload.arguments),
                            summary,
                            output: backtrack::mcp_tool_output(payload),
                            diff: None,
                            status,
                            expanded: false,
                        }),
                    },
                    true,
                    false,
                    false,
                )
            }
            TurnItemDetails::ToolCall(payload) => {
                let status = match payload.status.unwrap_or(ToolCallStatus::InProgress) {
                    ToolCallStatus::InProgress | ToolCallStatus::WaitingApproval => {
                        ToolStatus::Running
                    }
                    ToolCallStatus::Completed => ToolStatus::Ok,
                    ToolCallStatus::Failed | ToolCallStatus::Declined => ToolStatus::Failed,
                };
                let summary = payload.summary.clone().unwrap_or_else(|| match status {
                    ToolStatus::Running => "running".to_owned(),
                    ToolStatus::Ok => "completed".to_owned(),
                    ToolStatus::Failed => "failed".to_owned(),
                });
                (
                    ChatItem {
                        kind: ChatItemKind::Tool(ToolCell {
                            call_id: id.clone(),
                            name: payload.tool.clone(),
                            args: payload
                                .arguments
                                .as_ref()
                                .map(Value::to_string)
                                .unwrap_or_default(),
                            summary,
                            output: payload.output.clone().unwrap_or_default(),
                            diff: None,
                            status,
                            expanded: false,
                        }),
                    },
                    false,
                    false,
                    false,
                )
            }
            TurnItemDetails::FileChange(payload) => {
                let status = match payload.status {
                    PatchApplyStatus::InProgress => ToolStatus::Running,
                    PatchApplyStatus::Completed => ToolStatus::Ok,
                    PatchApplyStatus::Failed => ToolStatus::Failed,
                };
                let output = payload
                    .changes
                    .iter()
                    .map(|change| {
                        let kind = match change.kind {
                            PatchChangeKind::Add => "add",
                            PatchChangeKind::Delete => "delete",
                            PatchChangeKind::Update => "update",
                        };
                        format!("{kind} {}", change.path)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                (
                    ChatItem {
                        kind: ChatItemKind::Tool(ToolCell {
                            call_id: id.clone(),
                            name: "file_change".to_owned(),
                            args: String::new(),
                            summary: format!("{} file(s)", payload.changes.len()),
                            output,
                            diff: payload.diff.clone(),
                            status,
                            expanded: payload.diff.is_some(),
                        }),
                    },
                    false,
                    false,
                    false,
                )
            }
            TurnItemDetails::Error(payload) => (
                ChatItem {
                    kind: ChatItemKind::Error(payload.message.clone()),
                },
                false,
                false,
                false,
            ),
            TurnItemDetails::ContextCompaction(payload) => (
                ChatItem {
                    kind: ChatItemKind::System(format!(
                        "context compacted · {} omitted messages · {} estimated tokens{}",
                        payload.omitted_messages,
                        payload.estimated_tokens,
                        if payload.summary_used {
                            " · summary used"
                        } else {
                            ""
                        }
                    )),
                },
                false,
                false,
                false,
            ),
            TurnItemDetails::Plan(payload) => (
                ChatItem {
                    kind: ChatItemKind::ProposedPlan(payload.text.clone()),
                },
                true,
                false,
                false,
            ),
            TurnItemDetails::PlanUpdate(update) => (
                ChatItem {
                    kind: ChatItemKind::Plan(update.clone()),
                },
                true,
                false,
                false,
            ),
            TurnItemDetails::SubagentActivity(activity) => (
                ChatItem {
                    kind: ChatItemKind::Info(backtrack::subagent_activity_text(activity)),
                },
                true,
                false,
                true,
            ),
        };

        if follow {
            self.follow = true;
            self.scroll = 0;
        }
        if clear_streams {
            self.streaming_assistant = None;
            self.streaming_reasoning = None;
        }
        let index = if let Some(index) = self.projected_item_indices.get(&id).copied() {
            if let (ChatItemKind::Tool(existing), ChatItemKind::Tool(replacement)) =
                (&self.items[index].kind, &mut chat.kind)
            {
                replacement.expanded = existing.expanded;
            }
            self.items[index] = chat;
            index
        } else {
            let index = self.items.len();
            self.items.push(chat);
            self.projected_item_indices.insert(id, index);
            index
        };
        match &self.items[index].kind {
            ChatItemKind::Assistant(_) => {
                self.streaming_assistant = Some(index);
                self.streaming_reasoning = None;
                self.streaming_plan = None;
            }
            ChatItemKind::Reasoning(_) => {
                self.streaming_reasoning = Some(index);
                self.streaming_assistant = None;
                self.streaming_plan = None;
            }
            ChatItemKind::ProposedPlan(_) => {
                self.streaming_plan = Some(index);
                self.streaming_assistant = None;
                self.streaming_reasoning = None;
            }
            _ => {}
        }
        if refresh_subagents
            && self
                .overlay
                .as_ref()
                .is_some_and(|overlay| overlay.kind == OverlayKind::Subagents)
        {
            return self.open_subagents_overlay();
        }
        Vec::new()
    }
}
