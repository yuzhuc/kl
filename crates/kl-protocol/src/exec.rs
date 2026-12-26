//! Stable JSONL events and typed turn items for non-interactive `kl exec`.
//!
//! The top-level variants mirror Codex `ThreadEvent` names (`thread.started`,
//! `turn.started`, `item.*`, `turn.completed`). KL-specific approval,
//! user-input and final-result records are additive extensions.

use crate::{
    ApprovalDecision, CoreEvent, PermissionGrantScope, RequestPermissionProfile, SubagentActivity,
    UserInputAction, UserQuestion,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Control tool that updates the visible task checklist instead of producing
/// a generic tool-call item.
pub const UPDATE_PLAN_TOOL_NAME: &str = "update_plan";
pub const VIEW_IMAGE_TOOL_NAME: &str = "view_image";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum ItemEvent {
    #[serde(rename = "item.started")]
    Started { item: TurnItem },
    #[serde(rename = "item.updated")]
    Updated { item: TurnItem },
    #[serde(rename = "item.completed")]
    Completed { item: TurnItem },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum ExecEvent {
    #[serde(rename = "thread.started")]
    ThreadStarted { thread_id: String },
    #[serde(rename = "turn.started")]
    TurnStarted,
    #[serde(rename = "item.started")]
    ItemStarted { item: TurnItem },
    #[serde(rename = "item.updated")]
    ItemUpdated { item: TurnItem },
    #[serde(rename = "item.completed")]
    ItemCompleted { item: TurnItem },
    #[serde(rename = "turn.completed")]
    TurnCompleted { usage: ExecUsage },
    #[serde(rename = "turn.failed")]
    TurnFailed { error: ExecThreadError },
    #[serde(rename = "error")]
    Error { message: String },
    #[serde(rename = "approval.required")]
    ApprovalRequired {
        approval_id: String,
        name: String,
        action: String,
        resource: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        resources: Vec<String>,
        reason: String,
        #[serde(default, skip_serializing_if = "Value::is_null")]
        args: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposed_execpolicy_amendment: Option<Vec<String>>,
    },
    #[serde(rename = "approval.resolved")]
    ApprovalResolved {
        approval_id: String,
        decision: String,
    },
    #[serde(rename = "user_input.required")]
    UserInputRequired {
        request_id: String,
        title: String,
        questions: Vec<UserQuestion>,
    },
    #[serde(rename = "user_input.resolved")]
    UserInputResolved {
        request_id: String,
        action: UserInputAction,
    },
    #[serde(rename = "permissions.required")]
    PermissionsRequired {
        request_id: String,
        turn_id: String,
        call_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        environment_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        permissions: RequestPermissionProfile,
        cwd: String,
    },
    #[serde(rename = "permissions.resolved")]
    PermissionsResolved {
        request_id: String,
        turn_id: String,
        call_id: String,
        permissions: RequestPermissionProfile,
        scope: PermissionGrantScope,
    },
    #[serde(rename = "kl.result")]
    KlResult {
        session_id: String,
        status: String,
        text: String,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecUsage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub cached_input_tokens: u64,
    #[serde(default)]
    pub cache_write_input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub reasoning_output_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecThreadError {
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnItem {
    pub id: String,
    #[serde(flatten)]
    pub details: TurnItemDetails,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TurnItemDetails {
    UserMessage(UserMessageItem),
    AgentMessage(AgentMessageItem),
    HookPrompt(HookPromptItem),
    Reasoning(ReasoningItem),
    WebSearch(WebSearchItem),
    ImageView(ImageViewItem),
    McpToolCall(McpToolCallItem),
    CommandExecution(CommandExecutionItem),
    FileChange(FileChangeItem),
    ToolCall(ToolCallItem),
    Plan(ProposedPlanItem),
    PlanUpdate(UpdatePlanArgs),
    Error(ErrorItem),
    ContextCompaction(ContextCompactionItem),
    SubagentActivity(SubagentActivity),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserMessageItem {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::AttachmentRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentMessageItem {
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProposedPlanItem {
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HookPromptFragment {
    pub text: String,
    pub hook_run_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HookPromptItem {
    pub fragments: Vec<HookPromptFragment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImageViewItem {
    pub path: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum McpToolCallStatus {
    InProgress,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpToolCallError {
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpToolCallItem {
    pub server: String,
    pub tool: String,
    pub arguments: Value,
    pub status: McpToolCallStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<McpToolCallError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReasoningItem {
    pub text: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WebSearchStatus {
    #[default]
    InProgress,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WebSearchItem {
    pub query: String,
    pub status: WebSearchStatus,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CommandExecutionStatus {
    #[default]
    InProgress,
    Completed,
    Failed,
    Declined,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandExecutionItem {
    pub command: String,
    pub aggregated_output: String,
    pub exit_code: Option<i32>,
    pub status: CommandExecutionStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileChangeItem {
    pub changes: Vec<FileUpdateChange>,
    pub status: PatchApplyStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileUpdateChange {
    pub path: String,
    pub kind: PatchChangeKind,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PatchApplyStatus {
    InProgress,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PatchChangeKind {
    Add,
    Delete,
    Update,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallStatus {
    #[default]
    InProgress,
    Completed,
    Failed,
    Declined,
    WaitingApproval,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolCallItem {
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ToolCallStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PlanItemArg {
    pub step: String,
    pub status: StepStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UpdatePlanArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
    pub plan: Vec<PlanItemArg>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErrorItem {
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<ErrorSeverity>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextCompactionItem {
    pub trigger: String,
    pub omitted_messages: usize,
    pub estimated_tokens: u64,
    pub summary_used: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TurnItemProjector {
    next_id: u64,
    agent: Option<StreamingItem>,
    reasoning: Option<StreamingItem>,
    plan: Option<StreamingItem>,
    tools: HashMap<String, ToolState>,
    searches: HashMap<String, SearchState>,
}

#[derive(Debug, Clone)]
struct StreamingItem {
    id: String,
    text: String,
}

#[derive(Debug, Clone)]
struct ToolState {
    id: String,
    name: String,
    args: Value,
    command: Option<String>,
    output: String,
}

#[derive(Debug, Clone)]
struct SearchState {
    id: String,
    query: String,
    status: WebSearchStatus,
}

impl TurnItemProjector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn thread_started(&mut self, session_id: &str) -> ExecEvent {
        ExecEvent::ThreadStarted {
            thread_id: session_id.to_owned(),
        }
    }

    pub fn project(&mut self, event: &CoreEvent) -> Vec<ExecEvent> {
        match event {
            CoreEvent::TurnStarted { .. } => {
                self.agent = None;
                self.reasoning = None;
                self.plan = None;
                self.tools.clear();
                self.searches.clear();
                vec![ExecEvent::TurnStarted]
            }
            CoreEvent::TurnDelta { turn_id, text } => {
                self.stream_text(StreamKind::Agent, turn_id, text)
            }
            CoreEvent::TurnReasoning { turn_id, text } => {
                self.stream_text(StreamKind::Reasoning, turn_id, text)
            }
            CoreEvent::PlanDelta { turn_id, delta } => {
                self.stream_text(StreamKind::Plan, turn_id, delta)
            }
            CoreEvent::HookPrompt { fragments, .. } => {
                let item = hook_prompt_item(self.next_item_id(), fragments);
                vec![
                    ExecEvent::ItemStarted { item: item.clone() },
                    ExecEvent::ItemCompleted { item },
                ]
            }
            CoreEvent::WebSearch {
                call_id,
                status,
                query,
                ..
            } => {
                let existing = self.searches.contains_key(call_id);
                let state = self
                    .searches
                    .entry(call_id.clone())
                    .or_insert_with(|| SearchState {
                        id: format!("item_web_search_{}", item_token(call_id)),
                        query: String::new(),
                        status: WebSearchStatus::InProgress,
                    });
                if let Some(query) = query.as_deref().filter(|query| !query.trim().is_empty()) {
                    state.query = query.to_owned();
                }
                state.status = *status;
                let item = TurnItem {
                    id: state.id.clone(),
                    details: TurnItemDetails::WebSearch(WebSearchItem {
                        query: state.query.clone(),
                        status: state.status,
                    }),
                };
                match (*status, existing) {
                    (WebSearchStatus::InProgress, true) => {
                        vec![ExecEvent::ItemUpdated { item }]
                    }
                    (WebSearchStatus::InProgress, false) => {
                        vec![ExecEvent::ItemStarted { item }]
                    }
                    _ => {
                        self.searches.remove(call_id);
                        vec![ExecEvent::ItemCompleted { item }]
                    }
                }
            }
            CoreEvent::PlanUpdated {
                explanation, plan, ..
            } => vec![ExecEvent::ItemCompleted {
                item: TurnItem {
                    id: self.next_item_id(),
                    details: TurnItemDetails::PlanUpdate(UpdatePlanArgs {
                        explanation: explanation.clone(),
                        plan: plan.clone(),
                    }),
                },
            }],
            CoreEvent::ToolStarted {
                call_id,
                name,
                args,
                ..
            } => {
                if name == UPDATE_PLAN_TOOL_NAME {
                    return Vec::new();
                }
                let id = format!("item_tool_{}", item_token(call_id));
                let state = ToolState {
                    id,
                    name: name.clone(),
                    args: args.clone(),
                    command: is_command_tool(name).then(|| command_text(name, args)),
                    output: String::new(),
                };
                self.tools.insert(call_id.clone(), state.clone());
                let item = if state.name == VIEW_IMAGE_TOOL_NAME {
                    view_image_item(state.id, &state.args)
                } else if let Some(item) = mcp_tool_call_item(
                    state.id.clone(),
                    &state.name,
                    &state.args,
                    McpToolCallStatus::InProgress,
                    None,
                    None,
                ) {
                    item
                } else {
                    tool_started_item(&state)
                };
                vec![ExecEvent::ItemStarted { item }]
            }
            CoreEvent::ToolOutput { call_id, chunk, .. } => {
                let Some(state) = self.tools.get_mut(call_id) else {
                    return Vec::new();
                };
                state.output.push_str(chunk);
                if state.name == VIEW_IMAGE_TOOL_NAME || split_mcp_tool_name(&state.name).is_some()
                {
                    return Vec::new();
                }
                vec![ExecEvent::ItemUpdated {
                    item: tool_running_item(state),
                }]
            }
            CoreEvent::ToolCompleted {
                call_id,
                name,
                ok,
                summary,
                output,
                diff,
                ..
            } => {
                if name == UPDATE_PLAN_TOOL_NAME {
                    self.tools.remove(call_id);
                    return Vec::new();
                }
                let state = match self.tools.remove(call_id) {
                    Some(state) => state,
                    None => ToolState {
                        id: format!("item_tool_{}", item_token(call_id)),
                        name: name.clone(),
                        args: Value::Null,
                        command: is_command_tool(name).then(|| name.clone()),
                        output: String::new(),
                    },
                };
                let item = if state.name == VIEW_IMAGE_TOOL_NAME && *ok {
                    view_image_item(state.id, &state.args)
                } else if let Some(item) = mcp_tool_call_item(
                    state.id.clone(),
                    &state.name,
                    &state.args,
                    if *ok {
                        McpToolCallStatus::Completed
                    } else {
                        McpToolCallStatus::Failed
                    },
                    (*ok).then(|| {
                        mcp_result_text(
                            output
                                .as_deref()
                                .filter(|output| !output.is_empty())
                                .unwrap_or(&state.output),
                        )
                    }),
                    (!*ok).then(|| McpToolCallError {
                        message: summary.clone(),
                    }),
                ) {
                    item
                } else {
                    tool_completed_item(&state, *ok, summary, output.as_deref())
                };
                let mut events = vec![ExecEvent::ItemCompleted { item }];
                if state.name != VIEW_IMAGE_TOOL_NAME
                    && split_mcp_tool_name(&state.name).is_none()
                    && let Some(diff) = diff.as_deref().filter(|diff| !diff.trim().is_empty())
                {
                    let changes = parse_file_changes(diff);
                    if !changes.is_empty() {
                        events.push(ExecEvent::ItemCompleted {
                            item: TurnItem {
                                id: format!("item_file_change_{}", item_token(call_id)),
                                details: TurnItemDetails::FileChange(FileChangeItem {
                                    changes,
                                    status: if *ok {
                                        PatchApplyStatus::Completed
                                    } else {
                                        PatchApplyStatus::Failed
                                    },
                                    diff: Some(diff.to_owned()),
                                }),
                            },
                        });
                    }
                }
                events
            }
            CoreEvent::ToolApprovalRequested {
                approval_id,
                name,
                action,
                resource,
                resources,
                args,
                reason,
                proposed_execpolicy_amendment,
                ..
            } => vec![ExecEvent::ApprovalRequired {
                approval_id: approval_id.clone(),
                name: name.clone(),
                action: action.clone(),
                resource: resource.clone(),
                resources: resources.clone(),
                reason: reason.clone(),
                args: args.clone(),
                proposed_execpolicy_amendment: proposed_execpolicy_amendment.clone(),
            }],
            CoreEvent::ToolApprovalResolved {
                approval_id,
                decision,
                ..
            } => vec![ExecEvent::ApprovalResolved {
                approval_id: approval_id.clone(),
                decision: approval_decision_name(*decision).to_owned(),
            }],
            CoreEvent::UserInputRequested {
                request_id,
                title,
                questions,
                ..
            } => vec![ExecEvent::UserInputRequired {
                request_id: request_id.clone(),
                title: title.clone(),
                questions: questions.clone(),
            }],
            CoreEvent::UserInputResolved {
                request_id, action, ..
            } => vec![ExecEvent::UserInputResolved {
                request_id: request_id.clone(),
                action: *action,
            }],
            CoreEvent::PermissionsRequested {
                turn_id,
                call_id,
                request_id,
                environment_id,
                reason,
                permissions,
                cwd,
                ..
            } => vec![ExecEvent::PermissionsRequired {
                request_id: request_id.clone(),
                turn_id: turn_id.clone(),
                call_id: call_id.clone(),
                environment_id: environment_id.clone(),
                reason: reason.clone(),
                permissions: permissions.clone(),
                cwd: cwd.clone(),
            }],
            CoreEvent::PermissionsResolved {
                turn_id,
                call_id,
                request_id,
                permissions,
                scope,
            } => vec![ExecEvent::PermissionsResolved {
                request_id: request_id.clone(),
                turn_id: turn_id.clone(),
                call_id: call_id.clone(),
                permissions: permissions.clone(),
                scope: *scope,
            }],
            CoreEvent::SandboxViolation { message, .. } => {
                vec![ExecEvent::ItemCompleted {
                    item: TurnItem {
                        id: self.next_item_id(),
                        details: TurnItemDetails::Error(ErrorItem {
                            message: message.clone(),
                            severity: Some(ErrorSeverity::Error),
                        }),
                    },
                }]
            }
            CoreEvent::ContextCompacted {
                trigger,
                omitted_messages,
                estimated_tokens,
                summary_used,
                summary,
            } => vec![ExecEvent::ItemCompleted {
                item: TurnItem {
                    id: self.next_item_id(),
                    details: TurnItemDetails::ContextCompaction(ContextCompactionItem {
                        trigger: trigger.clone(),
                        omitted_messages: *omitted_messages,
                        estimated_tokens: *estimated_tokens,
                        summary_used: *summary_used,
                        summary: summary.clone(),
                    }),
                },
            }],
            CoreEvent::SubagentActivity(activity) => vec![ExecEvent::ItemCompleted {
                item: TurnItem {
                    id: format!("item_subagent_{}", activity.event_id),
                    details: TurnItemDetails::SubagentActivity(activity.clone()),
                },
            }],
            CoreEvent::TurnCompleted {
                turn_id,
                text,
                input_tokens,
                output_tokens,
                ..
            } => {
                let mut events = self.finish_streams(turn_id, text);
                events.extend(self.finish_open_searches(WebSearchStatus::Completed));
                events.extend(self.fail_open_tools("turn completed before tool finished"));
                events.push(ExecEvent::TurnCompleted {
                    usage: ExecUsage {
                        input_tokens: *input_tokens,
                        output_tokens: *output_tokens,
                        ..ExecUsage::default()
                    },
                });
                events
            }
            CoreEvent::TurnFailed {
                turn_id, message, ..
            } => {
                let mut events = self.finish_streams(turn_id, "");
                events.extend(self.finish_open_searches(WebSearchStatus::Failed));
                events.extend(self.fail_open_tools("turn failed before tool finished"));
                events.push(ExecEvent::TurnFailed {
                    error: ExecThreadError {
                        message: message.clone(),
                    },
                });
                events
            }
            CoreEvent::ConversationRewound { .. } => {
                self.agent = None;
                self.reasoning = None;
                self.plan = None;
                self.tools.clear();
                self.searches.clear();
                Vec::new()
            }
            CoreEvent::SessionCreated { .. }
            | CoreEvent::UserMessage { .. }
            | CoreEvent::ContextSources { .. }
            | CoreEvent::ContextWindowReset { .. }
            | CoreEvent::GoalUpdated { .. }
            | CoreEvent::AuditRecorded { .. } => Vec::new(),
        }
    }

    /// Projects only Codex-style item lifecycle events. User messages are
    /// emitted here even though `kl exec --json` keeps its existing output.
    pub fn project_item_events(&mut self, seq: u64, event: &CoreEvent) -> Vec<ItemEvent> {
        let mut items = self
            .project(event)
            .into_iter()
            .filter_map(item_event)
            .collect::<Vec<_>>();
        match event {
            CoreEvent::UserMessage {
                text, attachments, ..
            } => items.push(ItemEvent::Completed {
                item: TurnItem {
                    id: format!("item_{seq}_user_message"),
                    details: TurnItemDetails::UserMessage(UserMessageItem {
                        text: text.clone(),
                        attachments: attachments.clone(),
                    }),
                },
            }),
            CoreEvent::SandboxViolation { message, .. } => {
                for item in &mut items {
                    if let ItemEvent::Completed { item } = item
                        && matches!(item.details, TurnItemDetails::Error(_))
                    {
                        item.id = format!("item_{seq}_error");
                    }
                }
                if items.is_empty() {
                    items.push(ItemEvent::Completed {
                        item: TurnItem {
                            id: format!("item_{seq}_error"),
                            details: TurnItemDetails::Error(ErrorItem {
                                message: message.clone(),
                                severity: Some(ErrorSeverity::Error),
                            }),
                        },
                    });
                }
            }
            CoreEvent::ContextCompacted { .. } => {
                for item in &mut items {
                    if let ItemEvent::Completed { item } = item
                        && matches!(item.details, TurnItemDetails::ContextCompaction(_))
                    {
                        item.id = format!("item_{seq}_context_compaction");
                    }
                }
            }
            CoreEvent::PlanUpdated { .. } => {
                for item in &mut items {
                    if let ItemEvent::Completed { item } = item
                        && matches!(item.details, TurnItemDetails::PlanUpdate(_))
                    {
                        item.id = format!("item_{seq}_plan_update");
                    }
                }
            }
            CoreEvent::HookPrompt { .. } => {
                for event in &mut items {
                    let item = match event {
                        ItemEvent::Started { item }
                        | ItemEvent::Updated { item }
                        | ItemEvent::Completed { item } => item,
                    };
                    item.id = hook_prompt_item_id(seq);
                }
            }
            _ => {}
        }
        items
    }

    fn stream_text(&mut self, kind: StreamKind, turn_id: &str, text: &str) -> Vec<ExecEvent> {
        if text.is_empty() {
            return Vec::new();
        }
        let mut events = Vec::new();
        let exists = match kind {
            StreamKind::Agent => self.agent.is_some(),
            StreamKind::Reasoning => self.reasoning.is_some(),
            StreamKind::Plan => self.plan.is_some(),
        };
        if !exists {
            let id = match kind {
                StreamKind::Agent => {
                    format!("item_agent_message_{}", item_token(turn_id))
                }
                StreamKind::Reasoning => format!("item_reasoning_{}", item_token(turn_id)),
                StreamKind::Plan => plan_item_id(turn_id),
            };
            let item = StreamingItem {
                id: id.clone(),
                text: String::new(),
            };
            match kind {
                StreamKind::Agent => self.agent = Some(item),
                StreamKind::Reasoning => self.reasoning = Some(item),
                StreamKind::Plan => self.plan = Some(item),
            }
            events.push(ExecEvent::ItemStarted {
                item: streaming_item(id, kind, ""),
            });
        }
        let item = match kind {
            StreamKind::Agent => self.agent.as_mut().expect("agent exists"),
            StreamKind::Reasoning => self.reasoning.as_mut().expect("reasoning exists"),
            StreamKind::Plan => self.plan.as_mut().expect("plan exists"),
        };
        item.text.push_str(text);
        events.push(ExecEvent::ItemUpdated {
            item: streaming_item(item.id.clone(), kind, &item.text),
        });
        events
    }

    fn finish_streams(&mut self, turn_id: &str, final_agent_text: &str) -> Vec<ExecEvent> {
        let mut events = Vec::new();
        if let Some(mut item) = self.agent.take() {
            if !final_agent_text.is_empty() && item.text != final_agent_text {
                item.text = final_agent_text.to_owned();
            }
            events.push(ExecEvent::ItemCompleted {
                item: streaming_item(item.id, StreamKind::Agent, &item.text),
            });
        } else if !final_agent_text.is_empty() {
            let id = format!("item_agent_message_{}", item_token(turn_id));
            events.push(ExecEvent::ItemStarted {
                item: streaming_item(id.clone(), StreamKind::Agent, ""),
            });
            events.push(ExecEvent::ItemCompleted {
                item: streaming_item(id, StreamKind::Agent, final_agent_text),
            });
        }
        if let Some(item) = self.reasoning.take() {
            events.push(ExecEvent::ItemCompleted {
                item: streaming_item(item.id, StreamKind::Reasoning, &item.text),
            });
        }
        if let Some(item) = self.plan.take() {
            events.push(ExecEvent::ItemCompleted {
                item: streaming_item(item.id, StreamKind::Plan, &item.text),
            });
        }
        events
    }

    fn finish_open_searches(&mut self, status: WebSearchStatus) -> Vec<ExecEvent> {
        let mut states = self
            .searches
            .drain()
            .map(|(_, state)| state)
            .collect::<Vec<_>>();
        states.sort_by(|left, right| left.id.cmp(&right.id));
        states
            .into_iter()
            .map(|state| ExecEvent::ItemCompleted {
                item: TurnItem {
                    id: state.id,
                    details: TurnItemDetails::WebSearch(WebSearchItem {
                        query: state.query,
                        status,
                    }),
                },
            })
            .collect()
    }

    fn fail_open_tools(&mut self, summary: &str) -> Vec<ExecEvent> {
        let mut states = self
            .tools
            .drain()
            .map(|(_, state)| state)
            .collect::<Vec<_>>();
        states.sort_by(|left, right| left.id.cmp(&right.id));
        states
            .into_iter()
            .map(|state| ExecEvent::ItemCompleted {
                item: tool_completed_item(&state, false, summary, None),
            })
            .collect()
    }

    fn next_item_id(&mut self) -> String {
        let id = format!("item_{}", self.next_id);
        self.next_id += 1;
        id
    }
}

#[derive(Clone, Copy)]
enum StreamKind {
    Agent,
    Reasoning,
    Plan,
}

fn streaming_item(id: String, kind: StreamKind, text: &str) -> TurnItem {
    let details = match kind {
        StreamKind::Agent => TurnItemDetails::AgentMessage(AgentMessageItem {
            text: text.to_owned(),
        }),
        StreamKind::Reasoning => TurnItemDetails::Reasoning(ReasoningItem {
            text: text.to_owned(),
        }),
        StreamKind::Plan => TurnItemDetails::Plan(ProposedPlanItem {
            text: text.to_owned(),
        }),
    };
    TurnItem { id, details }
}

fn tool_started_item(state: &ToolState) -> TurnItem {
    if let Some(command) = &state.command {
        TurnItem {
            id: state.id.clone(),
            details: TurnItemDetails::CommandExecution(CommandExecutionItem {
                command: command.clone(),
                aggregated_output: String::new(),
                exit_code: None,
                status: CommandExecutionStatus::InProgress,
            }),
        }
    } else {
        TurnItem {
            id: state.id.clone(),
            details: TurnItemDetails::ToolCall(ToolCallItem {
                tool: state.name.clone(),
                arguments: Some(state.args.clone()),
                status: Some(ToolCallStatus::InProgress),
                output: None,
                summary: None,
            }),
        }
    }
}

fn mcp_tool_call_item(
    id: String,
    name: &str,
    arguments: &Value,
    status: McpToolCallStatus,
    result: Option<Value>,
    error: Option<McpToolCallError>,
) -> Option<TurnItem> {
    let (server, tool) = split_mcp_tool_name(name)?;
    Some(TurnItem {
        id,
        details: TurnItemDetails::McpToolCall(McpToolCallItem {
            server: server.to_owned(),
            tool: tool.to_owned(),
            arguments: arguments.clone(),
            status,
            result,
            error,
        }),
    })
}

fn mcp_result_text(output: &str) -> Value {
    if let Ok(value) = serde_json::from_str::<Value>(output)
        && value.get("content").is_some()
    {
        return value;
    }
    serde_json::json!({"content": [{"type": "text", "text": output}]})
}

/// shortcut: split sanitized `mcp__server__tool` names on the first `__`;
/// switch to registry metadata if server or tool IDs may contain `__`.
pub fn split_mcp_tool_name(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    (!server.is_empty() && !tool.is_empty()).then_some((server, tool))
}

fn view_image_item(id: String, args: &Value) -> TurnItem {
    TurnItem {
        id,
        details: TurnItemDetails::ImageView(ImageViewItem {
            path: args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        }),
    }
}

fn tool_running_item(state: &ToolState) -> TurnItem {
    if let Some(command) = &state.command {
        TurnItem {
            id: state.id.clone(),
            details: TurnItemDetails::CommandExecution(CommandExecutionItem {
                command: command.clone(),
                aggregated_output: state.output.clone(),
                exit_code: None,
                status: CommandExecutionStatus::InProgress,
            }),
        }
    } else {
        TurnItem {
            id: state.id.clone(),
            details: TurnItemDetails::ToolCall(ToolCallItem {
                tool: state.name.clone(),
                arguments: Some(state.args.clone()),
                status: Some(ToolCallStatus::InProgress),
                output: Some(state.output.clone()),
                summary: None,
            }),
        }
    }
}

fn tool_completed_item(
    state: &ToolState,
    ok: bool,
    summary: &str,
    output: Option<&str>,
) -> TurnItem {
    let combined_output = output
        .filter(|output| !output.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| state.output.clone());
    if let Some(command) = &state.command {
        let declined = summary.to_ascii_lowercase().contains("denied");
        TurnItem {
            id: state.id.clone(),
            details: TurnItemDetails::CommandExecution(CommandExecutionItem {
                command: command.clone(),
                aggregated_output: combined_output,
                exit_code: parse_exit_code(summary),
                status: if declined {
                    CommandExecutionStatus::Declined
                } else if ok {
                    CommandExecutionStatus::Completed
                } else {
                    CommandExecutionStatus::Failed
                },
            }),
        }
    } else {
        let declined = summary.to_ascii_lowercase().contains("denied");
        TurnItem {
            id: state.id.clone(),
            details: TurnItemDetails::ToolCall(ToolCallItem {
                tool: state.name.clone(),
                arguments: Some(state.args.clone()),
                status: Some(if declined {
                    ToolCallStatus::Declined
                } else if ok {
                    ToolCallStatus::Completed
                } else {
                    ToolCallStatus::Failed
                }),
                output: (!combined_output.is_empty()).then_some(combined_output),
                summary: (!summary.is_empty()).then(|| summary.to_owned()),
            }),
        }
    }
}

pub fn is_command_tool(name: &str) -> bool {
    matches!(name, "shell" | "git")
}

pub fn command_text(name: &str, args: &Value) -> String {
    if let Some(command) = args.get("command").and_then(Value::as_str) {
        return command.to_owned();
    }
    if name == "git" {
        let suffix = args
            .get("args")
            .and_then(Value::as_array)
            .map(|args| {
                args.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        return if suffix.is_empty() {
            "git".to_owned()
        } else {
            format!("git {suffix}")
        };
    }
    serde_json::to_string(args).unwrap_or_else(|_| name.to_owned())
}

pub fn parse_exit_code(summary: &str) -> Option<i32> {
    let rest = summary.strip_prefix("exit ")?.trim();
    rest.split_whitespace().next()?.parse().ok()
}

pub fn parse_file_changes(diff: &str) -> Vec<FileUpdateChange> {
    let mut changes = Vec::new();
    let mut old_path: Option<String> = None;
    let mut pending: Option<(String, PatchChangeKind)> = None;
    for line in diff.lines() {
        if let Some(path) = line.strip_prefix("--- ") {
            if let Some((path, kind)) = pending.take() {
                push_change(&mut changes, path, kind);
            }
            old_path = clean_diff_path(path);
            continue;
        }
        let Some(new_path) = line.strip_prefix("+++ ") else {
            if let Some(header) = line.strip_prefix("@@ ") {
                if let Some((_, kind)) = pending.as_mut() {
                    if hunk_is_empty(header, '-') {
                        *kind = PatchChangeKind::Add;
                    } else if hunk_is_empty(header, '+') {
                        *kind = PatchChangeKind::Delete;
                    }
                }
            }
            continue;
        };
        if new_path.trim() == "/dev/null" {
            if let Some(path) = old_path.take() {
                push_change(&mut changes, path, PatchChangeKind::Delete);
            }
            continue;
        }
        let Some(path) = clean_diff_path(new_path) else {
            continue;
        };
        let kind = if old_path.take().is_none() {
            PatchChangeKind::Add
        } else {
            PatchChangeKind::Update
        };
        pending = Some((path, kind));
    }
    if let Some((path, kind)) = pending {
        push_change(&mut changes, path, kind);
    }
    changes
}

fn hunk_is_empty(header: &str, marker: char) -> bool {
    header
        .split_whitespace()
        .find_map(|range| range.strip_prefix(marker))
        .is_some_and(|range| {
            let mut parts = range.split(',');
            parts.next() == Some("0") && parts.next().is_none_or(|count| count == "0")
        })
}

fn push_change(changes: &mut Vec<FileUpdateChange>, path: String, kind: PatchChangeKind) {
    if !changes.iter().any(|change| change.path == path) {
        changes.push(FileUpdateChange { path, kind });
    }
}

fn clean_diff_path(path: &str) -> Option<String> {
    let path = path.trim().split('\t').next().unwrap_or(path).trim();
    if path == "/dev/null" {
        return None;
    }
    Some(
        path.strip_prefix("a/")
            .or_else(|| path.strip_prefix("b/"))
            .unwrap_or(path)
            .to_owned(),
    )
}

fn item_event(event: ExecEvent) -> Option<ItemEvent> {
    match event {
        ExecEvent::ItemStarted { item } => Some(ItemEvent::Started { item }),
        ExecEvent::ItemUpdated { item } => Some(ItemEvent::Updated { item }),
        ExecEvent::ItemCompleted { item } => Some(ItemEvent::Completed { item }),
        _ => None,
    }
}

pub fn hook_prompt_item_id(seq: u64) -> String {
    format!("item_{seq}_hook_prompt")
}

pub fn hook_prompt_item(id: String, fragments: &[HookPromptFragment]) -> TurnItem {
    TurnItem {
        id,
        details: TurnItemDetails::HookPrompt(HookPromptItem {
            fragments: fragments.to_vec(),
        }),
    }
}

pub fn plan_item_id(turn_id: &str) -> String {
    format!("item_plan_{}", item_token(turn_id))
}

fn item_token(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut token = String::with_capacity(value.len() * 2);
    for byte in value.as_bytes() {
        token.push(HEX[(byte >> 4) as usize] as char);
        token.push(HEX[(byte & 0x0f) as usize] as char);
    }
    token
}

fn approval_decision_name(decision: ApprovalDecision) -> &'static str {
    match decision {
        ApprovalDecision::Allow => "allow",
        ApprovalDecision::AllowSession => "allow_session",
        ApprovalDecision::AllowPrefix => "allow_prefix",
        ApprovalDecision::Deny => "deny",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn turn_started(turn_id: &str) -> CoreEvent {
        CoreEvent::TurnStarted {
            turn_id: turn_id.to_owned(),
        }
    }

    #[test]
    fn projects_streamed_agent_and_reasoning_items() {
        let mut projector = TurnItemProjector::new();
        assert_eq!(
            projector.thread_started("session-1"),
            ExecEvent::ThreadStarted {
                thread_id: "session-1".to_owned()
            }
        );
        assert_eq!(
            projector.project(&turn_started("turn-1")),
            vec![ExecEvent::TurnStarted]
        );

        let reasoning = projector.project(&CoreEvent::TurnReasoning {
            turn_id: "turn-1".to_owned(),
            text: "checking".to_owned(),
        });
        assert!(matches!(
            reasoning.first(),
            Some(ExecEvent::ItemStarted { .. })
        ));
        assert!(matches!(
            reasoning.last(),
            Some(ExecEvent::ItemUpdated { .. })
        ));

        let delta = projector.project(&CoreEvent::TurnDelta {
            turn_id: "turn-1".to_owned(),
            text: "hello".to_owned(),
        });
        assert_eq!(delta.len(), 2);
        let agent_id = match &delta[0] {
            ExecEvent::ItemStarted { item } => item.id.clone(),
            other => panic!("expected item.started, got {other:?}"),
        };
        let completed = projector.project(&CoreEvent::TurnCompleted {
            turn_id: "turn-1".to_owned(),
            status: "completed".to_owned(),
            text: "hello".to_owned(),
            input_tokens: 12,
            output_tokens: 3,
            cost_usd: None,
        });
        assert!(completed.iter().any(|event| matches!(
            event,
            ExecEvent::ItemCompleted { item }
                if item.id == agent_id
                    && matches!(&item.details, TurnItemDetails::AgentMessage(message) if message.text == "hello")
        )));
        assert!(completed.iter().any(|event| matches!(
            event,
            ExecEvent::TurnCompleted { usage }
                if usage.input_tokens == 12 && usage.output_tokens == 3
        )));
    }

    #[test]
    fn projects_streamed_proposed_plan_item() {
        let event = CoreEvent::PlanDelta {
            turn_id: "turn-1".to_owned(),
            delta: "# Final plan\n".to_owned(),
        };
        let encoded = serde_json::to_value(&event).unwrap();
        assert_eq!(encoded["type"], "plan.delta");
        assert_eq!(serde_json::from_value::<CoreEvent>(encoded).unwrap(), event);

        let mut projector = TurnItemProjector::new();
        projector.project(&turn_started("turn-1"));
        let first = projector.project(&event);
        let id = plan_item_id("turn-1");
        assert!(matches!(
            first.as_slice(),
            [ExecEvent::ItemStarted { item }, ExecEvent::ItemUpdated { item: updated }]
                if item.id == id
                    && updated.id == id
                    && matches!(&item.details, TurnItemDetails::Plan(plan) if plan.text.is_empty())
                    && matches!(&updated.details, TurnItemDetails::Plan(plan) if plan.text == "# Final plan\n")
        ));

        let second = projector.project(&CoreEvent::PlanDelta {
            turn_id: "turn-1".to_owned(),
            delta: "- verify\n".to_owned(),
        });
        assert!(matches!(
            second.as_slice(),
            [ExecEvent::ItemUpdated { item }]
                if item.id == id
                    && matches!(&item.details, TurnItemDetails::Plan(plan) if plan.text == "# Final plan\n- verify\n")
        ));

        let completed = projector.project(&CoreEvent::TurnCompleted {
            turn_id: "turn-1".to_owned(),
            status: "completed".to_owned(),
            text: String::new(),
            input_tokens: 1,
            output_tokens: 1,
            cost_usd: None,
        });
        assert!(matches!(
            completed.first(),
            Some(ExecEvent::ItemCompleted { item })
                if item.id == id
                    && matches!(&item.details, TurnItemDetails::Plan(plan) if plan.text == "# Final plan\n- verify\n")
        ));

        projector.project(&CoreEvent::PlanDelta {
            turn_id: "turn-1".to_owned(),
            delta: "stale".to_owned(),
        });
        projector.project(&CoreEvent::ConversationRewound { from_seq: 1 });
        let restarted = projector.project(&CoreEvent::PlanDelta {
            turn_id: "turn-1".to_owned(),
            delta: "fresh".to_owned(),
        });
        assert!(matches!(
            restarted.first(),
            Some(ExecEvent::ItemStarted { item })
                if item.id == id
                    && matches!(&item.details, TurnItemDetails::Plan(plan) if plan.text.is_empty())
        ));
    }

    #[test]
    fn projects_hosted_web_search_lifecycle() {
        let mut projector = TurnItemProjector::new();
        let started = projector.project(&CoreEvent::WebSearch {
            turn_id: "turn-1".to_owned(),
            call_id: "ws-1".to_owned(),
            status: WebSearchStatus::InProgress,
            query: None,
        });
        let id = match started.as_slice() {
            [ExecEvent::ItemStarted { item }] => {
                assert!(matches!(
                    &item.details,
                    TurnItemDetails::WebSearch(search)
                        if search.query.is_empty() && search.status == WebSearchStatus::InProgress
                ));
                item.id.clone()
            }
            other => panic!("expected item.started, got {other:?}"),
        };

        let updated = projector.project(&CoreEvent::WebSearch {
            turn_id: "turn-1".to_owned(),
            call_id: "ws-1".to_owned(),
            status: WebSearchStatus::InProgress,
            query: Some("rust news".to_owned()),
        });
        assert!(matches!(
            updated.as_slice(),
            [ExecEvent::ItemUpdated { item }]
                if item.id == id
                    && matches!(&item.details, TurnItemDetails::WebSearch(search)
                        if search.query == "rust news"
                            && search.status == WebSearchStatus::InProgress)
        ));

        let completed = projector.project(&CoreEvent::WebSearch {
            turn_id: "turn-1".to_owned(),
            call_id: "ws-1".to_owned(),
            status: WebSearchStatus::Completed,
            query: None,
        });
        assert!(matches!(
            completed.as_slice(),
            [ExecEvent::ItemCompleted { item }]
                if item.id == id
                    && matches!(&item.details, TurnItemDetails::WebSearch(search)
                        if search.query == "rust news"
                            && search.status == WebSearchStatus::Completed)
        ));

        projector.project(&CoreEvent::WebSearch {
            turn_id: "turn-1".to_owned(),
            call_id: "ws-open".to_owned(),
            status: WebSearchStatus::InProgress,
            query: Some("still running".to_owned()),
        });
        let failed = projector.project(&CoreEvent::TurnFailed {
            turn_id: "turn-1".to_owned(),
            message: "failed".to_owned(),
        });
        assert!(failed.iter().any(|event| matches!(
            event,
            ExecEvent::ItemCompleted { item }
                if matches!(&item.details, TurnItemDetails::WebSearch(search)
                    if search.query == "still running" && search.status == WebSearchStatus::Failed)
        )));
    }

    #[test]
    fn projects_commands_output_and_file_changes() {
        let mut projector = TurnItemProjector::new();
        let started = projector.project(&CoreEvent::ToolStarted {
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            name: "shell".to_owned(),
            args: json!({"command": "echo hi"}),
        });
        assert!(matches!(
            started.as_slice(),
            [ExecEvent::ItemStarted { item }]
                if matches!(&item.details, TurnItemDetails::CommandExecution(command) if command.command == "echo hi")
        ));

        let updated = projector.project(&CoreEvent::ToolOutput {
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            stream: "stdout".to_owned(),
            chunk: "hi\n".to_owned(),
        });
        assert!(matches!(
            updated.as_slice(),
            [ExecEvent::ItemUpdated { item }]
                if matches!(&item.details, TurnItemDetails::CommandExecution(command) if command.aggregated_output == "hi\n")
        ));

        let diff = "--- a/updated.txt\n+++ b/updated.txt\n@@ -1 +1 @@\n-old\n+new\n--- a/new.txt\n+++ b/new.txt\n@@ -0,0 +1 @@\n+new\n--- a/removed.txt\n+++ b/removed.txt\n@@ -1 +0,0 @@\n-old\n";
        let completed = projector.project(&CoreEvent::ToolCompleted {
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            name: "shell".to_owned(),
            ok: true,
            summary: "exit 0 in 2 ms".to_owned(),
            output: Some("hi\n".to_owned()),
            diff: Some(diff.to_owned()),
        });
        assert!(matches!(
            &completed[0],
            ExecEvent::ItemCompleted { item }
                if matches!(&item.details, TurnItemDetails::CommandExecution(command)
                    if command.exit_code == Some(0)
                        && command.status == CommandExecutionStatus::Completed
                        && command.aggregated_output == "hi\n")
        ));
        assert!(matches!(
            &completed[1],
            ExecEvent::ItemCompleted { item }
                if matches!(&item.details, TurnItemDetails::FileChange(change)
                    if change.status == PatchApplyStatus::Completed
                        && change.changes.len() == 3
                        && change.changes.iter().any(|entry| entry.path == "new.txt" && entry.kind == PatchChangeKind::Add)
                        && change.changes.iter().any(|entry| entry.path == "removed.txt" && entry.kind == PatchChangeKind::Delete)
                        && change.changes.iter().any(|entry| entry.path == "updated.txt" && entry.kind == PatchChangeKind::Update))
        ));
    }

    #[test]
    fn projects_approval_user_input_errors_and_failed_turn() {
        let mut projector = TurnItemProjector::new();
        let approval = projector.project(&CoreEvent::ToolApprovalRequested {
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            approval_id: "approval-1".to_owned(),
            name: "shell".to_owned(),
            action: "shell".to_owned(),
            resource: "echo hi".to_owned(),
            resources: vec!["echo hi".to_owned(), "echo bye".to_owned()],
            args: json!({"command": "echo hi"}),
            reason: "requires approval".to_owned(),
            proposed_execpolicy_amendment: Some(vec!["echo".to_owned(), "hi".to_owned()]),
        });
        assert_eq!(
            serde_json::to_value(&approval[0]).unwrap(),
            json!({
                "type": "approval.required",
                "approval_id": "approval-1",
                "name": "shell",
                "action": "shell",
                "resource": "echo hi",
                "resources": ["echo hi", "echo bye"],
                "reason": "requires approval",
                "args": {"command": "echo hi"},
                "proposed_execpolicy_amendment": ["echo", "hi"]
            })
        );
        let legacy = serde_json::from_value::<ExecEvent>(json!({
            "type": "approval.required",
            "approval_id": "approval-1",
            "name": "shell",
            "action": "shell",
            "resource": "echo hi",
            "reason": "requires approval"
        }))
        .unwrap();
        assert!(matches!(
            legacy,
            ExecEvent::ApprovalRequired { resources, .. } if resources.is_empty()
        ));

        let resolved = projector.project(&CoreEvent::ToolApprovalResolved {
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            approval_id: "approval-1".to_owned(),
            decision: ApprovalDecision::AllowSession,
        });
        assert_eq!(
            resolved[0],
            ExecEvent::ApprovalResolved {
                approval_id: "approval-1".to_owned(),
                decision: "allow_session".to_owned(),
            }
        );

        let questions = vec![UserQuestion {
            id: "question-1".to_owned(),
            header: "Confirm".to_owned(),
            question: "Continue?".to_owned(),
            options: Vec::new(),
            multiple: false,
            allow_other: true,
        }];
        let input = projector.project(&CoreEvent::UserInputRequested {
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            request_id: "request-1".to_owned(),
            source: "ask_user".to_owned(),
            title: "Need input".to_owned(),
            questions,
        });
        assert!(matches!(
            &input[0],
            ExecEvent::UserInputRequired { request_id, title, questions }
                if request_id == "request-1" && title == "Need input" && questions.len() == 1
        ));

        let failed = projector.project(&CoreEvent::TurnFailed {
            turn_id: "turn-1".to_owned(),
            message: "provider failed".to_owned(),
        });
        assert!(failed.iter().any(|event| matches!(
            event,
            ExecEvent::TurnFailed { error } if error.message == "provider failed"
        )));
    }

    #[test]
    fn projects_and_serializes_subagent_activity() {
        let activity = SubagentActivity {
            event_id: "subagent-started-child-1".to_owned(),
            agent_session_id: "child-1".to_owned(),
            turn_id: Some("turn-1".to_owned()),
            kind: crate::SubagentActivityKind::Started,
            model: Some("scripted".to_owned()),
            reasoning_effort: Some("high".to_owned()),
            occurred_at_ms: 42,
        };
        let event = CoreEvent::SubagentActivity(activity.clone());
        let encoded = serde_json::to_value(&event).unwrap();
        assert_eq!(encoded["type"], "subagent.activity");
        assert_eq!(encoded["data"]["agent_session_id"], "child-1");

        let mut projector = TurnItemProjector::new();
        let projected = projector.project(&event);
        assert_eq!(projected.len(), 1);
        match &projected[0] {
            ExecEvent::ItemCompleted { item } => {
                assert_eq!(item.details, TurnItemDetails::SubagentActivity(activity));
            }
            other => panic!("expected item.completed, got {other:?}"),
        }
    }

    #[test]
    fn serializes_codex_item_shapes_exactly() {
        let event = ExecEvent::ItemCompleted {
            item: TurnItem {
                id: "item_0".to_owned(),
                details: TurnItemDetails::AgentMessage(AgentMessageItem {
                    text: "done".to_owned(),
                }),
            },
        };
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            json!({
                "type": "item.completed",
                "item": {"id": "item_0", "type": "agent_message", "text": "done"}
            })
        );
    }

    #[test]
    fn projects_view_image_as_typed_lifecycle() {
        let mut projector = TurnItemProjector::new();
        let started = projector.project(&CoreEvent::ToolStarted {
            turn_id: "turn-1".to_owned(),
            call_id: "call-image".to_owned(),
            name: VIEW_IMAGE_TOOL_NAME.to_owned(),
            args: json!({"path": "diagram.png"}),
        });
        assert_eq!(
            serde_json::to_value(&started[0]).unwrap(),
            json!({
                "type": "item.started",
                "item": {
                    "id": "item_tool_63616c6c2d696d616765",
                    "type": "image_view",
                    "path": "diagram.png"
                }
            })
        );
        assert!(
            projector
                .project(&CoreEvent::ToolOutput {
                    turn_id: "turn-1".to_owned(),
                    call_id: "call-image".to_owned(),
                    stream: "stdout".to_owned(),
                    chunk: "{}".to_owned(),
                })
                .is_empty()
        );
        let completed = projector.project(&CoreEvent::ToolCompleted {
            turn_id: "turn-1".to_owned(),
            call_id: "call-image".to_owned(),
            name: VIEW_IMAGE_TOOL_NAME.to_owned(),
            ok: true,
            summary: "viewed image".to_owned(),
            output: Some("{}".to_owned()),
            diff: None,
        });
        assert_eq!(
            serde_json::to_value(&completed[0]).unwrap(),
            json!({
                "type": "item.completed",
                "item": {
                    "id": "item_tool_63616c6c2d696d616765",
                    "type": "image_view",
                    "path": "diagram.png"
                }
            })
        );

        projector.project(&CoreEvent::ToolStarted {
            turn_id: "turn-1".to_owned(),
            call_id: "call-failed".to_owned(),
            name: VIEW_IMAGE_TOOL_NAME.to_owned(),
            args: json!({"path": "bad.png"}),
        });
        let failed = projector.project(&CoreEvent::ToolCompleted {
            turn_id: "turn-1".to_owned(),
            call_id: "call-failed".to_owned(),
            name: VIEW_IMAGE_TOOL_NAME.to_owned(),
            ok: false,
            summary: "invalid image".to_owned(),
            output: None,
            diff: None,
        });
        assert!(matches!(
            failed.as_slice(),
            [ExecEvent::ItemCompleted { item }]
                if matches!(
                    &item.details,
                    TurnItemDetails::ToolCall(call)
                        if call.tool == VIEW_IMAGE_TOOL_NAME
                            && call.status == Some(ToolCallStatus::Failed)
                )
        ));
    }

    #[test]
    fn projects_mcp_tool_calls_as_typed_items() {
        let mut projector = TurnItemProjector::new();
        let started = projector.project(&CoreEvent::ToolStarted {
            turn_id: "turn-1".to_owned(),
            call_id: "call-mcp".to_owned(),
            name: "mcp__github__create_issue".to_owned(),
            args: json!({"title": "bug"}),
        });
        assert_eq!(
            serde_json::to_value(&started[0]).unwrap(),
            json!({
                "type": "item.started",
                "item": {
                    "id": "item_tool_63616c6c2d6d6370",
                    "type": "mcp_tool_call",
                    "server": "github",
                    "tool": "create_issue",
                    "arguments": {"title": "bug"},
                    "status": "in_progress"
                }
            })
        );
        assert!(
            projector
                .project(&CoreEvent::ToolOutput {
                    turn_id: "turn-1".to_owned(),
                    call_id: "call-mcp".to_owned(),
                    stream: "stdout".to_owned(),
                    chunk: "partial".to_owned(),
                })
                .is_empty()
        );
        let completed = projector.project(&CoreEvent::ToolCompleted {
            turn_id: "turn-1".to_owned(),
            call_id: "call-mcp".to_owned(),
            name: "mcp__github__create_issue".to_owned(),
            ok: true,
            summary: "called mcp tool create_issue".to_owned(),
            output: Some(r##"{"content":[{"type":"text","text":"#1"}]}"##.to_owned()),
            diff: None,
        });
        assert_eq!(
            serde_json::to_value(&completed[0]).unwrap(),
            json!({
                "type": "item.completed",
                "item": {
                    "id": "item_tool_63616c6c2d6d6370",
                    "type": "mcp_tool_call",
                    "server": "github",
                    "tool": "create_issue",
                    "arguments": {"title": "bug"},
                    "status": "completed",
                    "result": {"content": [{"type": "text", "text": "#1"}]}
                }
            })
        );
        assert_eq!(
            split_mcp_tool_name("mcp__github__create_issue"),
            Some(("github", "create_issue"))
        );
        assert_eq!(split_mcp_tool_name("shell"), None);
    }

    #[test]
    fn projects_live_item_events_and_resets_on_rewind() {
        let mut projector = TurnItemProjector::new();
        let user = projector.project_item_events(
            1,
            &CoreEvent::UserMessage {
                turn_id: "turn-1".to_owned(),
                text: "hello".to_owned(),
                attachments: Vec::new(),
            },
        );
        assert!(matches!(
            user.as_slice(),
            [ItemEvent::Completed { item }]
                if item.id == "item_1_user_message"
                    && matches!(&item.details, TurnItemDetails::UserMessage(message) if message.text == "hello")
        ));

        assert!(
            projector
                .project_item_events(
                    2,
                    &CoreEvent::TurnStarted {
                        turn_id: "turn-1".to_owned(),
                    },
                )
                .is_empty()
        );
        let streamed = projector.project_item_events(
            3,
            &CoreEvent::TurnDelta {
                turn_id: "turn-1".to_owned(),
                text: "hel".to_owned(),
            },
        );
        assert_eq!(streamed.len(), 2);
        let agent_id = match &streamed[1] {
            ItemEvent::Updated { item } => item.id.clone(),
            other => panic!("expected item.updated, got {other:?}"),
        };
        assert_eq!(
            serde_json::to_value(&streamed[1]).unwrap()["type"],
            "item.updated"
        );
        let completed = projector.project_item_events(
            4,
            &CoreEvent::TurnCompleted {
                turn_id: "turn-1".to_owned(),
                status: "completed".to_owned(),
                text: "hello".to_owned(),
                input_tokens: 1,
                output_tokens: 1,
                cost_usd: None,
            },
        );
        assert!(completed.iter().any(|event| matches!(
            event,
            ItemEvent::Completed { item }
                if item.id == agent_id
                    && matches!(&item.details, TurnItemDetails::AgentMessage(message) if message.text == "hello")
        )));

        projector.project_item_events(5, &CoreEvent::ConversationRewound { from_seq: 1 });
        let restarted = projector.project_item_events(
            6,
            &CoreEvent::TurnDelta {
                turn_id: "turn-1".to_owned(),
                text: "again".to_owned(),
            },
        );
        assert!(matches!(
            restarted.first(),
            Some(ItemEvent::Started { item })
                if item.id == agent_id
                    && matches!(&item.details, TurnItemDetails::AgentMessage(message) if message.text.is_empty())
        ));
    }

    #[test]
    fn projects_permission_requests_and_resolutions() {
        let permissions: RequestPermissionProfile =
            serde_json::from_value(json!({"file_system": {"write": ["out"]}})).unwrap();
        let mut projector = TurnItemProjector::new();
        let required = projector.project(&CoreEvent::PermissionsRequested {
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            request_id: "permission-1".to_owned(),
            environment_id: Some("local".to_owned()),
            started_at_ms: 42,
            reason: Some("write output".to_owned()),
            permissions: permissions.clone(),
            cwd: "D:/workspace".to_owned(),
        });
        assert_eq!(
            serde_json::to_value(&required[0]).unwrap(),
            json!({
                "type": "permissions.required",
                "request_id": "permission-1",
                "turn_id": "turn-1",
                "call_id": "call-1",
                "environment_id": "local",
                "reason": "write output",
                "permissions": {"file_system": {"write": ["out"]}, "network": null},
                "cwd": "D:/workspace"
            })
        );
        let resolved = projector.project(&CoreEvent::PermissionsResolved {
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            request_id: "permission-1".to_owned(),
            permissions,
            scope: PermissionGrantScope::Session,
        });
        assert_eq!(
            serde_json::to_value(&resolved[0]).unwrap(),
            json!({
                "type": "permissions.resolved",
                "request_id": "permission-1",
                "turn_id": "turn-1",
                "call_id": "call-1",
                "permissions": {"file_system": {"write": ["out"]}, "network": null},
                "scope": "session"
            })
        );
    }

    #[test]
    fn projects_plan_updates_and_hides_control_tool_lifecycle() {
        let update = UpdatePlanArgs {
            explanation: Some("Migrate update_plan".to_owned()),
            plan: vec![
                PlanItemArg {
                    step: "wire protocol".to_owned(),
                    status: StepStatus::Completed,
                },
                PlanItemArg {
                    step: "render transcript".to_owned(),
                    status: StepStatus::InProgress,
                },
            ],
        };
        let event = CoreEvent::PlanUpdated {
            turn_id: "turn-1".to_owned(),
            explanation: update.explanation.clone(),
            plan: update.plan.clone(),
        };
        let encoded = serde_json::to_value(&event).unwrap();
        assert_eq!(encoded["type"], "plan.updated");
        assert_eq!(serde_json::from_value::<CoreEvent>(encoded).unwrap(), event);

        let mut projector = TurnItemProjector::new();
        assert!(
            projector
                .project_item_events(
                    1,
                    &CoreEvent::ToolStarted {
                        turn_id: "turn-1".to_owned(),
                        call_id: "call-plan".to_owned(),
                        name: UPDATE_PLAN_TOOL_NAME.to_owned(),
                        args: json!({"plan": []}),
                    },
                )
                .is_empty()
        );
        let items = projector.project_item_events(2, &event);
        assert!(matches!(
            items.as_slice(),
            [ItemEvent::Completed { item }]
                if item.id == "item_2_plan_update"
                    && item.details == TurnItemDetails::PlanUpdate(update.clone())
        ));
        assert!(
            projector
                .project_item_events(
                    3,
                    &CoreEvent::ToolCompleted {
                        turn_id: "turn-1".to_owned(),
                        call_id: "call-plan".to_owned(),
                        name: UPDATE_PLAN_TOOL_NAME.to_owned(),
                        ok: true,
                        summary: "Plan updated".to_owned(),
                        output: None,
                        diff: None,
                    },
                )
                .is_empty()
        );

        let projected = projector.project(&event);
        assert!(matches!(
            projected.as_slice(),
            [ExecEvent::ItemCompleted { item }]
                if item.details == TurnItemDetails::PlanUpdate(update)
        ));
    }

    #[test]
    fn hook_prompt_projects_started_and_completed_with_stable_id() {
        let fragments = vec![HookPromptFragment {
            text: "review generated files".to_owned(),
            hook_run_id: "pre_tool-1".to_owned(),
        }];
        let event = CoreEvent::HookPrompt {
            turn_id: Some("turn-1".to_owned()),
            fragments: fragments.clone(),
        };
        let mut projector = TurnItemProjector::new();
        let events = projector.project_item_events(8, &event);
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            ItemEvent::Started { item }
                if item.id == "item_8_hook_prompt"
                    && item.details
                        == TurnItemDetails::HookPrompt(HookPromptItem {
                            fragments: fragments.clone(),
                        })
        ));
        assert!(matches!(
            &events[1],
            ItemEvent::Completed { item }
                if item.id == "item_8_hook_prompt"
                    && item.details
                        == TurnItemDetails::HookPrompt(HookPromptItem { fragments })
        ));
    }
}
