//! Session history: pairing stored events with snapshot messages and
//! validating rewind targets.

use crate::rpc_error;
use kl_protocol::{
    CoreEvent, RpcError, SessionHistoryEntry, SessionHistoryToolSummary, SessionItem,
    SessionItemStatus, error_codes,
    exec::{
        AgentMessageItem, CommandExecutionItem, CommandExecutionStatus, ContextCompactionItem,
        ErrorItem, ErrorSeverity, FileChangeItem, HookPromptItem, ImageViewItem, McpToolCallError,
        McpToolCallItem, McpToolCallStatus, PatchApplyStatus, ProposedPlanItem, ReasoningItem,
        ToolCallItem, ToolCallStatus, TurnItemDetails, UPDATE_PLAN_TOOL_NAME, UpdatePlanArgs,
        UserMessageItem, VIEW_IMAGE_TOOL_NAME, WebSearchItem, WebSearchStatus, command_text,
        hook_prompt_item_id, is_command_tool, parse_exit_code, parse_file_changes, plan_item_id,
        split_mcp_tool_name,
    },
};
use kl_provider::{ChatMessage, Role};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, serde::Deserialize)]
pub(crate) struct StoredSessionEvent {
    pub(crate) seq: u64,
    pub(crate) at: String,
    pub(crate) event: CoreEvent,
}

/// A validated rewind: the target user event plus all live user events.
pub(crate) struct RewindPlan {
    pub(crate) from_seq: u64,
    pub(crate) user_events: Vec<u64>,
}

impl RewindPlan {
    /// Drops the target user message and everything after it; leading system
    /// messages (compaction summary) stay.
    pub(crate) fn truncate(
        &self,
        messages: &[ChatMessage],
    ) -> Result<(Vec<ChatMessage>, usize), RpcError> {
        let user_count = messages
            .iter()
            .filter(|message| message.role == Role::User)
            .count();
        // Live user events align to the trailing user rows: compaction drops
        // leading rows, imports (fork) add rows without events.
        let dropped = self.user_events.len().saturating_sub(user_count);
        let imported = user_count.saturating_sub(self.user_events.len());
        let target = self
            .user_events
            .iter()
            .position(|seq| *seq == self.from_seq)
            .ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    "rewind_from_seq must be a live user.message event",
                )
            })?;
        if target < dropped {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "rewind target was removed by compaction and cannot be restored",
            ));
        }
        let mut remaining = imported + target - dropped;
        let mut cut = None;
        for (index, message) in messages.iter().enumerate() {
            if message.role == Role::User {
                if remaining == 0 {
                    cut = Some(index);
                    break;
                }
                remaining -= 1;
            }
        }
        let cut = cut.ok_or_else(|| {
            rpc_error(
                error_codes::INTERNAL_ERROR,
                "rewind target is missing from the session messages",
            )
        })?;
        Ok((messages[..cut].to_vec(), cut))
    }
}

/// Rewind markers `(from_seq, marker_seq)`; events inside a dead interval are
/// hidden from history and attach replay without deleting anything on disk.
pub(crate) fn rewind_intervals(events: &[StoredSessionEvent]) -> Vec<(u64, u64)> {
    events
        .iter()
        .filter_map(|stored| match &stored.event {
            CoreEvent::ConversationRewound { from_seq } => Some((*from_seq, stored.seq)),
            _ => None,
        })
        .collect()
}

pub(crate) fn live_events(events: Vec<StoredSessionEvent>) -> Vec<StoredSessionEvent> {
    let intervals = rewind_intervals(&events);
    if intervals.is_empty() {
        return events;
    }
    events
        .into_iter()
        .filter(|stored| {
            !intervals
                .iter()
                .any(|(from, marker)| stored.seq >= *from && stored.seq < *marker)
        })
        .collect()
}

fn is_internal_message(message: &Value) -> bool {
    message.get("internal").and_then(Value::as_bool) == Some(true)
}

pub(crate) fn build_session_history(
    messages: &[Value],
    events: &[StoredSessionEvent],
) -> Vec<SessionHistoryEntry> {
    let mut entries = Vec::new();
    let mut turn_id = None;
    // Compaction drops whole rounds from the front but keeps their events; pair
    // the retained user messages with the newest user.message events and start
    // assistant/tool matching at the first retained turn so seqs stay correct.
    let user_event_indices: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, stored)| matches!(stored.event, CoreEvent::UserMessage { .. }))
        .map(|(index, _)| index)
        .collect();
    let user_message_count = messages
        .iter()
        .filter(|message| {
            !is_internal_message(message)
                && message.get("role").and_then(Value::as_str) == Some("user")
        })
        .count();
    let first_user_event = user_event_indices.len().saturating_sub(user_message_count);
    let event_offset = user_event_indices.len() as isize - user_message_count as isize;
    let mut cursor = user_event_indices
        .get(first_user_event)
        .copied()
        .unwrap_or(events.len());
    let mut user_index = 0;
    for message in messages {
        if is_internal_message(message) {
            continue;
        }
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match role {
            "user" => {
                // Only the trailing rows have events; a negative slot is an
                // imported row (fork/merge) and must keep seq None.
                let slot = user_index as isize + event_offset;
                user_index += 1;
                let event = if slot >= 0 {
                    user_event_indices
                        .get(slot as usize)
                        .and_then(|index| events.get(*index))
                } else {
                    None
                };
                if event.is_none() {
                    turn_id = None;
                }
                let text = event
                    .and_then(|event| match &event.event {
                        CoreEvent::UserMessage { turn_id, text, .. } => {
                            Some((turn_id.clone(), text.clone()))
                        }
                        _ => None,
                    })
                    .map(|(id, text)| {
                        turn_id = Some(id);
                        text
                    })
                    .unwrap_or_else(|| history_message_text(message));
                if text.trim().is_empty() {
                    continue;
                }
                entries.push(history_entry("user", text, event, None, None));
            }
            "assistant" => {
                let text = history_message_text(message);
                if text.trim().is_empty() {
                    continue;
                }
                let imported = turn_id.is_none();
                let event = if imported {
                    None
                } else {
                    next_assistant_event(events, &mut cursor)
                };
                let reasoning = if imported {
                    None
                } else {
                    turn_id
                        .as_deref()
                        .and_then(|id| history_reasoning(events, id))
                };
                entries.push(history_entry("assistant", text, event, None, reasoning));
            }
            "tool" => {
                if turn_id.is_none() {
                    // Imported rows carry no events, so there is no tool summary.
                    continue;
                }
                let event = next_history_event(events, &mut cursor, |event| {
                    matches!(event, CoreEvent::ToolCompleted { .. })
                });
                if let Some(event) = event {
                    if let CoreEvent::ToolCompleted {
                        name,
                        ok,
                        summary,
                        output,
                        diff,
                        ..
                    } = &event.event
                    {
                        if name == UPDATE_PLAN_TOOL_NAME {
                            continue;
                        }
                        entries.push(history_entry(
                            "tool",
                            String::new(),
                            Some(event),
                            Some(SessionHistoryToolSummary {
                                name: name.clone(),
                                ok: *ok,
                                summary: summary.clone(),
                                output: output.clone(),
                                diff: diff.clone(),
                            }),
                            None,
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    entries
}

pub(crate) fn build_session_items(
    session_id: &str,
    messages: &[Value],
    events: &[StoredSessionEvent],
) -> Vec<SessionItem> {
    let history = build_session_history(messages, events);
    let event_by_seq: HashMap<u64, &StoredSessionEvent> =
        events.iter().map(|stored| (stored.seq, stored)).collect();
    let mut turns: HashMap<String, TurnTrace> = HashMap::new();
    let mut tool_traces: HashMap<String, ToolTrace> = HashMap::new();
    let mut search_traces: HashMap<String, WebSearchTrace> = HashMap::new();
    let mut plan_traces: HashMap<String, PlanTrace> = HashMap::new();
    for stored in events {
        match &stored.event {
            CoreEvent::TurnStarted { turn_id } => {
                let trace = turns.entry(turn_id.clone()).or_default();
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
            }
            CoreEvent::TurnDelta { turn_id, .. } => {
                let trace = turns.entry(turn_id.clone()).or_default();
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                trace.agent_first_seq.get_or_insert(stored.seq);
                trace.agent_revision += 1;
            }
            CoreEvent::TurnReasoning { turn_id, .. } => {
                let trace = turns.entry(turn_id.clone()).or_default();
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                touch(
                    &stored.at,
                    &mut trace.reasoning_first_at,
                    &mut trace.reasoning_updated_at,
                );
                trace.reasoning_first_seq.get_or_insert(stored.seq);
                trace.reasoning_revision += 1;
            }
            CoreEvent::TurnCompleted {
                turn_id, status, ..
            } => {
                let trace = turns.entry(turn_id.clone()).or_default();
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                trace.status = completed_status(status);
                trace.agent_first_seq.get_or_insert(stored.seq);
                trace.agent_revision += 1;
            }
            CoreEvent::TurnFailed { turn_id, .. } => {
                let trace = turns.entry(turn_id.clone()).or_default();
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                trace.status = SessionItemStatus::Failed;
            }
            CoreEvent::PlanDelta { turn_id, delta } => {
                let trace = plan_traces.entry(turn_id.clone()).or_default();
                trace.first_seq.get_or_insert(stored.seq);
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                trace.text.push_str(delta);
                trace.revision += 1;
            }
            CoreEvent::WebSearch {
                turn_id,
                call_id,
                status,
                query,
            } => {
                let trace = search_traces.entry(call_id.clone()).or_default();
                trace.turn_id = Some(turn_id.clone());
                trace.status = *status;
                if let Some(query) = query.as_deref().filter(|query| !query.trim().is_empty()) {
                    trace.query = query.to_owned();
                }
                trace.first_seq.get_or_insert(stored.seq);
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                trace.revision += 1;
            }
            CoreEvent::ToolStarted { name, .. } if name == UPDATE_PLAN_TOOL_NAME => {}
            CoreEvent::ToolStarted {
                turn_id,
                call_id,
                name,
                args,
            } => {
                let trace = tool_traces.entry(call_id.clone()).or_default();
                trace.turn_id = Some(turn_id.clone());
                trace.name = name.clone();
                trace.args = Some(args.clone());
                trace.first_seq.get_or_insert(stored.seq);
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                trace.revision += 1;
            }
            CoreEvent::ToolOutput {
                turn_id,
                call_id,
                chunk,
                ..
            } => {
                let trace = tool_traces.entry(call_id.clone()).or_default();
                trace.turn_id.get_or_insert_with(|| turn_id.clone());
                trace.output.push_str(chunk);
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                trace.revision += 1;
            }
            CoreEvent::ToolCompleted { name, .. } if name == UPDATE_PLAN_TOOL_NAME => {}
            CoreEvent::ToolCompleted {
                turn_id,
                call_id,
                name,
                ..
            } => {
                let trace = tool_traces.entry(call_id.clone()).or_default();
                trace.turn_id.get_or_insert_with(|| turn_id.clone());
                if trace.name.is_empty() {
                    trace.name = name.clone();
                }
                touch(&stored.at, &mut trace.first_at, &mut trace.updated_at);
                trace.revision += 1;
            }
            _ => {}
        }
    }

    let mut items = Vec::new();
    for (index, entry) in history.iter().enumerate() {
        let stored = entry.seq.and_then(|seq| event_by_seq.get(&seq).copied());
        let turn_id = stored
            .and_then(|stored| event_turn_id(&stored.event))
            .map(str::to_owned);
        match entry.role.as_str() {
            "user" => items.push(SessionItem {
                item_id: entry
                    .seq
                    .map(|seq| format!("item_{seq}_user_message"))
                    .unwrap_or_else(|| format!("item_import_{index}_user_message")),
                session_id: session_id.to_owned(),
                turn_id,
                seq: entry.seq,
                status: SessionItemStatus::Completed,
                created_at: entry.timestamp.clone(),
                updated_at: entry.timestamp.clone(),
                revision: 1,
                payload: TurnItemDetails::UserMessage(UserMessageItem {
                    text: entry.text.clone(),
                    attachments: entry.attachments.clone(),
                }),
            }),
            "assistant" => {
                let trace = turn_id.as_deref().and_then(|id| turns.get(id));
                let status = trace.map_or(SessionItemStatus::Completed, |trace| trace.status);
                let created_at = trace
                    .and_then(|trace| trace.first_at.clone())
                    .or_else(|| entry.timestamp.clone());
                let updated_at = trace
                    .and_then(|trace| trace.updated_at.clone())
                    .or_else(|| entry.timestamp.clone());
                if let Some(text) = entry.reasoning.as_deref().filter(|text| !text.is_empty()) {
                    items.push(SessionItem {
                        item_id: turn_id
                            .as_deref()
                            .map(|id| format!("item_reasoning_{}", item_token(id)))
                            .unwrap_or_else(|| format!("item_import_{index}_reasoning")),
                        session_id: session_id.to_owned(),
                        turn_id: turn_id.clone(),
                        seq: trace
                            .and_then(|trace| trace.reasoning_first_seq)
                            .or(entry.seq),
                        status,
                        created_at: trace
                            .and_then(|trace| trace.reasoning_first_at.clone())
                            .or_else(|| created_at.clone()),
                        updated_at: trace
                            .and_then(|trace| trace.reasoning_updated_at.clone())
                            .or_else(|| updated_at.clone()),
                        revision: trace.map_or(1, |trace| trace.reasoning_revision.max(1)),
                        payload: TurnItemDetails::Reasoning(ReasoningItem {
                            text: text.to_owned(),
                        }),
                    });
                }
                if !entry.text.is_empty() {
                    items.push(SessionItem {
                        item_id: turn_id
                            .as_deref()
                            .map(|id| format!("item_agent_message_{}", item_token(id)))
                            .unwrap_or_else(|| format!("item_import_{index}_agent_message")),
                        session_id: session_id.to_owned(),
                        turn_id: turn_id.clone(),
                        seq: trace.and_then(|trace| trace.agent_first_seq).or(entry.seq),
                        status,
                        created_at,
                        updated_at,
                        revision: trace.map_or(1, |trace| trace.agent_revision.max(1)),
                        payload: TurnItemDetails::AgentMessage(AgentMessageItem {
                            text: entry.text.clone(),
                        }),
                    });
                }
            }
            "tool" => {
                let Some(stored) = stored else {
                    continue;
                };
                let CoreEvent::ToolCompleted {
                    call_id,
                    name,
                    ok,
                    summary,
                    output,
                    diff,
                    ..
                } = &stored.event
                else {
                    continue;
                };
                if name == UPDATE_PLAN_TOOL_NAME {
                    continue;
                }
                let trace = tool_traces.get(call_id);
                let args = trace.and_then(|trace| trace.args.as_ref());
                let (payload, status) = completed_tool_payload(
                    name,
                    args,
                    trace.map_or("", |trace| trace.output.as_str()),
                    *ok,
                    summary,
                    output.as_deref(),
                );
                let created_at = trace
                    .and_then(|trace| trace.first_at.clone())
                    .or_else(|| Some(stored.at.clone()));
                let updated_at = trace
                    .and_then(|trace| trace.updated_at.clone())
                    .or_else(|| Some(stored.at.clone()));
                let tool_id = format!("item_tool_{}", item_token(call_id));
                items.push(SessionItem {
                    item_id: tool_id,
                    session_id: session_id.to_owned(),
                    turn_id: turn_id.clone(),
                    seq: trace.and_then(|trace| trace.first_seq).or(Some(stored.seq)),
                    status,
                    created_at,
                    updated_at: updated_at.clone(),
                    revision: trace.map_or(1, |trace| trace.revision.max(1)),
                    payload,
                });
                if let Some(diff) = diff.as_deref().filter(|diff| !diff.trim().is_empty()) {
                    let changes = parse_file_changes(diff);
                    if !changes.is_empty() {
                        items.push(SessionItem {
                            item_id: format!("item_file_change_{}", item_token(call_id)),
                            session_id: session_id.to_owned(),
                            turn_id: turn_id.clone(),
                            seq: Some(stored.seq),
                            status: if *ok {
                                SessionItemStatus::Completed
                            } else {
                                SessionItemStatus::Failed
                            },
                            created_at: Some(stored.at.clone()),
                            updated_at,
                            revision: 1,
                            payload: TurnItemDetails::FileChange(FileChangeItem {
                                changes,
                                status: if *ok {
                                    PatchApplyStatus::Completed
                                } else {
                                    PatchApplyStatus::Failed
                                },
                                diff: Some(diff.to_owned()),
                            }),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    let assistant_turns: HashSet<String> = items
        .iter()
        .filter(|item| matches!(item.payload, TurnItemDetails::AgentMessage(_)))
        .filter_map(|item| item.turn_id.clone())
        .collect();
    let mut tail_after = history
        .iter()
        .filter_map(|entry| entry.seq)
        .chain(items.iter().filter_map(|item| item.seq))
        .max()
        .unwrap_or(0);
    for stored in events {
        let represented = match &stored.event {
            CoreEvent::TurnDelta { turn_id, .. }
            | CoreEvent::TurnReasoning { turn_id, .. }
            | CoreEvent::TurnCompleted { turn_id, .. }
            | CoreEvent::TurnFailed { turn_id, .. } => assistant_turns.contains(turn_id),
            CoreEvent::ContextCompacted { .. }
            | CoreEvent::ContextWindowReset { .. }
            | CoreEvent::HookPrompt { .. } => true,
            _ => false,
        };
        if represented {
            tail_after = tail_after.max(stored.seq);
        }
    }

    let mut tail_items = Vec::new();
    let mut tail_turns: HashMap<String, TailTurn> = HashMap::new();
    let mut tail_tools: HashMap<String, TailTool> = HashMap::new();
    for stored in events.iter().filter(|stored| stored.seq > tail_after) {
        let at = stored.at.clone();
        match &stored.event {
            CoreEvent::UserMessage {
                turn_id,
                text,
                attachments,
            } => tail_items.push(SessionItem {
                item_id: format!("item_{}_user_message", stored.seq),
                session_id: session_id.to_owned(),
                turn_id: Some(turn_id.clone()),
                seq: Some(stored.seq),
                status: SessionItemStatus::Completed,
                created_at: Some(at.clone()),
                updated_at: Some(at),
                revision: 1,
                payload: TurnItemDetails::UserMessage(UserMessageItem {
                    text: text.clone(),
                    attachments: attachments.clone(),
                }),
            }),
            CoreEvent::TurnDelta { turn_id, text } => {
                let turn = tail_turns.entry(turn_id.clone()).or_default();
                if let Some(index) = turn.agent {
                    let item = &mut tail_items[index];
                    if let TurnItemDetails::AgentMessage(payload) = &mut item.payload {
                        payload.text.push_str(text);
                    }
                    item.status = SessionItemStatus::InProgress;
                    item.updated_at = Some(at.clone());
                    item.revision += 1;
                } else {
                    let index = tail_items.len();
                    tail_items.push(SessionItem {
                        item_id: format!("item_agent_message_{}", item_token(turn_id)),
                        session_id: session_id.to_owned(),
                        turn_id: Some(turn_id.clone()),
                        seq: Some(stored.seq),
                        status: SessionItemStatus::InProgress,
                        created_at: Some(at.clone()),
                        updated_at: Some(at),
                        revision: 1,
                        payload: TurnItemDetails::AgentMessage(AgentMessageItem {
                            text: text.clone(),
                        }),
                    });
                    turn.agent = Some(index);
                }
            }
            CoreEvent::TurnReasoning { turn_id, text } => {
                let turn = tail_turns.entry(turn_id.clone()).or_default();
                if let Some(index) = turn.reasoning {
                    let item = &mut tail_items[index];
                    if let TurnItemDetails::Reasoning(payload) = &mut item.payload {
                        payload.text.push_str(text);
                    }
                    item.status = SessionItemStatus::InProgress;
                    item.updated_at = Some(at);
                    item.revision += 1;
                } else {
                    let index = tail_items.len();
                    tail_items.push(SessionItem {
                        item_id: format!("item_reasoning_{}", item_token(turn_id)),
                        session_id: session_id.to_owned(),
                        turn_id: Some(turn_id.clone()),
                        seq: Some(stored.seq),
                        status: SessionItemStatus::InProgress,
                        created_at: Some(at.clone()),
                        updated_at: Some(at),
                        revision: 1,
                        payload: TurnItemDetails::Reasoning(ReasoningItem { text: text.clone() }),
                    });
                    turn.reasoning = Some(index);
                }
            }
            CoreEvent::TurnCompleted {
                turn_id,
                status,
                text,
                ..
            } => {
                let status = completed_status(status);
                let turn = tail_turns.entry(turn_id.clone()).or_default();
                if let Some(index) = turn.agent {
                    let item = &mut tail_items[index];
                    if !text.is_empty() {
                        if let TurnItemDetails::AgentMessage(payload) = &mut item.payload {
                            payload.text = text.clone();
                        }
                    }
                    item.status = status;
                    item.updated_at = Some(at.clone());
                    item.revision += 1;
                } else if !text.is_empty() {
                    let index = tail_items.len();
                    tail_items.push(SessionItem {
                        item_id: format!("item_agent_message_{}", item_token(turn_id)),
                        session_id: session_id.to_owned(),
                        turn_id: Some(turn_id.clone()),
                        seq: Some(stored.seq),
                        status,
                        created_at: Some(at.clone()),
                        updated_at: Some(at.clone()),
                        revision: 1,
                        payload: TurnItemDetails::AgentMessage(AgentMessageItem {
                            text: text.clone(),
                        }),
                    });
                    turn.agent = Some(index);
                }
                if let Some(index) = turn.reasoning {
                    let item = &mut tail_items[index];
                    item.status = status;
                    item.updated_at = Some(at.clone());
                    item.revision += 1;
                }
            }
            CoreEvent::TurnFailed { turn_id, .. } => {
                if let Some(turn) = tail_turns.get(turn_id) {
                    for index in [turn.agent, turn.reasoning].into_iter().flatten() {
                        let item = &mut tail_items[index];
                        item.status = SessionItemStatus::Failed;
                        item.updated_at = Some(at.clone());
                        item.revision += 1;
                    }
                }
                for tool in tail_tools.values() {
                    if tool.turn_id != *turn_id {
                        continue;
                    }
                    let item = &mut tail_items[tool.index];
                    item.status = SessionItemStatus::Failed;
                    item.updated_at = Some(at.clone());
                    item.revision += 1;
                    match &mut item.payload {
                        TurnItemDetails::CommandExecution(command) => {
                            command.status = CommandExecutionStatus::Failed;
                        }
                        TurnItemDetails::ToolCall(call) => {
                            call.status = Some(ToolCallStatus::Failed);
                        }
                        _ => {}
                    }
                }
            }
            CoreEvent::ToolStarted { name, .. } if name == UPDATE_PLAN_TOOL_NAME => {}
            CoreEvent::ToolStarted {
                turn_id,
                call_id,
                name,
                args,
            } => {
                if let Some(tool) = tail_tools.get_mut(call_id) {
                    let index = tool.index;
                    tool.args = Some(args.clone());
                    let item = &mut tail_items[index];
                    item.payload = started_tool_payload(name, args);
                    item.updated_at = Some(at);
                    item.revision += 1;
                } else {
                    let index = tail_items.len();
                    tail_items.push(SessionItem {
                        item_id: format!("item_tool_{}", item_token(call_id)),
                        session_id: session_id.to_owned(),
                        turn_id: Some(turn_id.clone()),
                        seq: Some(stored.seq),
                        status: SessionItemStatus::InProgress,
                        created_at: Some(at.clone()),
                        updated_at: Some(at),
                        revision: 1,
                        payload: started_tool_payload(name, args),
                    });
                    tail_tools.insert(
                        call_id.clone(),
                        TailTool {
                            index,
                            turn_id: turn_id.clone(),
                            args: Some(args.clone()),
                            output: String::new(),
                        },
                    );
                }
            }
            CoreEvent::ToolOutput { call_id, chunk, .. } => {
                if let Some(tool) = tail_tools.get_mut(call_id) {
                    tool.output.push_str(chunk);
                    let index = tool.index;
                    let item = &mut tail_items[index];
                    match &mut item.payload {
                        TurnItemDetails::CommandExecution(command) => {
                            command.aggregated_output.push_str(chunk);
                        }
                        TurnItemDetails::ToolCall(call) => match &mut call.output {
                            Some(output) => output.push_str(chunk),
                            None => call.output = Some(chunk.clone()),
                        },
                        _ => {}
                    }
                    item.updated_at = Some(at);
                    item.revision += 1;
                }
            }
            CoreEvent::ToolCompleted { name, .. } if name == UPDATE_PLAN_TOOL_NAME => {}
            CoreEvent::ToolCompleted {
                turn_id,
                call_id,
                name,
                ok,
                summary,
                output,
                diff,
                ..
            } => {
                let existing = tail_tools.remove(call_id);
                let (index, args, accumulated) = match existing {
                    Some(tool) => (Some(tool.index), tool.args, tool.output),
                    None => (None, None, String::new()),
                };
                let (payload, status) = completed_tool_payload(
                    name,
                    args.as_ref(),
                    &accumulated,
                    *ok,
                    summary,
                    output.as_deref(),
                );
                if let Some(index) = index {
                    let item = &mut tail_items[index];
                    item.status = status;
                    item.updated_at = Some(at.clone());
                    item.revision += 1;
                    item.payload = payload;
                } else {
                    tail_items.push(SessionItem {
                        item_id: format!("item_tool_{}", item_token(call_id)),
                        session_id: session_id.to_owned(),
                        turn_id: Some(turn_id.clone()),
                        seq: Some(stored.seq),
                        status,
                        created_at: Some(at.clone()),
                        updated_at: Some(at.clone()),
                        revision: 1,
                        payload,
                    });
                }
                if let Some(diff) = diff.as_deref().filter(|diff| !diff.trim().is_empty()) {
                    let changes = parse_file_changes(diff);
                    if !changes.is_empty() {
                        tail_items.push(SessionItem {
                            item_id: format!("item_file_change_{}", item_token(call_id)),
                            session_id: session_id.to_owned(),
                            turn_id: Some(turn_id.clone()),
                            seq: Some(stored.seq),
                            status: if *ok {
                                SessionItemStatus::Completed
                            } else {
                                SessionItemStatus::Failed
                            },
                            created_at: Some(at.clone()),
                            updated_at: Some(at),
                            revision: 1,
                            payload: TurnItemDetails::FileChange(FileChangeItem {
                                changes,
                                status: if *ok {
                                    PatchApplyStatus::Completed
                                } else {
                                    PatchApplyStatus::Failed
                                },
                                diff: Some(diff.to_owned()),
                            }),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    let mut extras = Vec::new();
    for stored in events {
        let at = stored.at.clone();
        match &stored.event {
            CoreEvent::HookPrompt { turn_id, fragments } => extras.push(SessionItem {
                item_id: hook_prompt_item_id(stored.seq),
                session_id: session_id.to_owned(),
                turn_id: turn_id.clone(),
                seq: Some(stored.seq),
                status: SessionItemStatus::Completed,
                created_at: Some(at.clone()),
                updated_at: Some(at),
                revision: 1,
                payload: TurnItemDetails::HookPrompt(HookPromptItem {
                    fragments: fragments.clone(),
                }),
            }),
            CoreEvent::ContextCompacted {
                trigger,
                omitted_messages,
                estimated_tokens,
                summary_used,
                summary,
            } => extras.push(SessionItem {
                item_id: format!("item_{}_context_compaction", stored.seq),
                session_id: session_id.to_owned(),
                turn_id: None,
                seq: Some(stored.seq),
                status: SessionItemStatus::Completed,
                created_at: Some(at.clone()),
                updated_at: Some(at),
                revision: 1,
                payload: TurnItemDetails::ContextCompaction(ContextCompactionItem {
                    trigger: trigger.clone(),
                    omitted_messages: *omitted_messages,
                    estimated_tokens: *estimated_tokens,
                    summary_used: *summary_used,
                    summary: summary.clone(),
                }),
            }),
            CoreEvent::PlanUpdated {
                turn_id,
                explanation,
                plan,
            } => extras.push(SessionItem {
                item_id: format!("item_{}_plan_update", stored.seq),
                session_id: session_id.to_owned(),
                turn_id: Some(turn_id.clone()),
                seq: Some(stored.seq),
                status: SessionItemStatus::Completed,
                created_at: Some(at.clone()),
                updated_at: Some(at),
                revision: 1,
                payload: TurnItemDetails::PlanUpdate(UpdatePlanArgs {
                    explanation: explanation.clone(),
                    plan: plan.clone(),
                }),
            }),
            CoreEvent::SubagentActivity(activity) => extras.push(SessionItem {
                item_id: format!("item_subagent_{}", activity.event_id),
                session_id: session_id.to_owned(),
                turn_id: None,
                seq: Some(stored.seq),
                status: SessionItemStatus::Completed,
                created_at: Some(at.clone()),
                updated_at: Some(at),
                revision: 1,
                payload: TurnItemDetails::SubagentActivity(activity.clone()),
            }),
            CoreEvent::SandboxViolation {
                turn_id, message, ..
            } => extras.push(SessionItem {
                item_id: format!("item_{}_error", stored.seq),
                session_id: session_id.to_owned(),
                turn_id: Some(turn_id.clone()),
                seq: Some(stored.seq),
                status: SessionItemStatus::Failed,
                created_at: Some(at.clone()),
                updated_at: Some(at),
                revision: 1,
                payload: TurnItemDetails::Error(ErrorItem {
                    message: message.clone(),
                    severity: Some(ErrorSeverity::Error),
                }),
            }),
            CoreEvent::TurnFailed { turn_id, message } => extras.push(SessionItem {
                item_id: format!("item_{}_error", stored.seq),
                session_id: session_id.to_owned(),
                turn_id: Some(turn_id.clone()),
                seq: Some(stored.seq),
                status: SessionItemStatus::Failed,
                created_at: Some(at.clone()),
                updated_at: Some(at),
                revision: 1,
                payload: TurnItemDetails::Error(ErrorItem {
                    message: message.clone(),
                    severity: Some(ErrorSeverity::Error),
                }),
            }),
            _ => {}
        }
    }
    for (turn_id, trace) in plan_traces {
        let status = turns
            .get(&turn_id)
            .map_or(SessionItemStatus::InProgress, |turn| turn.status);
        extras.push(SessionItem {
            item_id: plan_item_id(&turn_id),
            session_id: session_id.to_owned(),
            turn_id: Some(turn_id),
            seq: trace.first_seq,
            status,
            created_at: trace.first_at,
            updated_at: trace.updated_at,
            revision: trace.revision.max(1),
            payload: TurnItemDetails::Plan(ProposedPlanItem { text: trace.text }),
        });
    }
    items.extend(extras);
    items.extend(
        search_traces
            .into_iter()
            .map(|(call_id, trace)| SessionItem {
                item_id: format!("item_web_search_{}", item_token(&call_id)),
                session_id: session_id.to_owned(),
                turn_id: trace.turn_id,
                seq: trace.first_seq,
                status: web_search_session_status(trace.status),
                created_at: trace.first_at,
                updated_at: trace.updated_at,
                revision: trace.revision.max(1),
                payload: TurnItemDetails::WebSearch(WebSearchItem {
                    query: trace.query,
                    status: trace.status,
                }),
            }),
    );
    items.extend(tail_items);
    items.sort_by_key(|item| item.seq.unwrap_or(0));
    items
}

#[derive(Default)]
struct TurnTrace {
    status: SessionItemStatus,
    first_at: Option<String>,
    updated_at: Option<String>,
    agent_first_seq: Option<u64>,
    reasoning_first_seq: Option<u64>,
    reasoning_first_at: Option<String>,
    reasoning_updated_at: Option<String>,
    agent_revision: u64,
    reasoning_revision: u64,
}

#[derive(Default)]
struct PlanTrace {
    text: String,
    first_seq: Option<u64>,
    first_at: Option<String>,
    updated_at: Option<String>,
    revision: u64,
}

#[derive(Default)]
struct WebSearchTrace {
    turn_id: Option<String>,
    query: String,
    status: WebSearchStatus,
    first_seq: Option<u64>,
    first_at: Option<String>,
    updated_at: Option<String>,
    revision: u64,
}

#[derive(Default)]
struct ToolTrace {
    turn_id: Option<String>,
    name: String,
    args: Option<Value>,
    first_seq: Option<u64>,
    first_at: Option<String>,
    updated_at: Option<String>,
    output: String,
    revision: u64,
}

#[derive(Default)]
struct TailTurn {
    agent: Option<usize>,
    reasoning: Option<usize>,
}

struct TailTool {
    index: usize,
    turn_id: String,
    args: Option<Value>,
    output: String,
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

fn event_turn_id(event: &CoreEvent) -> Option<&str> {
    match event {
        CoreEvent::UserMessage { turn_id, .. }
        | CoreEvent::TurnStarted { turn_id }
        | CoreEvent::TurnDelta { turn_id, .. }
        | CoreEvent::TurnReasoning { turn_id, .. }
        | CoreEvent::PlanDelta { turn_id, .. }
        | CoreEvent::WebSearch { turn_id, .. }
        | CoreEvent::PlanUpdated { turn_id, .. }
        | CoreEvent::ToolStarted { turn_id, .. }
        | CoreEvent::ToolOutput { turn_id, .. }
        | CoreEvent::ToolApprovalRequested { turn_id, .. }
        | CoreEvent::ToolApprovalResolved { turn_id, .. }
        | CoreEvent::UserInputRequested { turn_id, .. }
        | CoreEvent::UserInputResolved { turn_id, .. }
        | CoreEvent::PermissionsRequested { turn_id, .. }
        | CoreEvent::PermissionsResolved { turn_id, .. }
        | CoreEvent::ToolCompleted { turn_id, .. }
        | CoreEvent::SandboxViolation { turn_id, .. }
        | CoreEvent::ContextSources { turn_id, .. }
        | CoreEvent::TurnCompleted { turn_id, .. }
        | CoreEvent::TurnFailed { turn_id, .. } => Some(turn_id),
        _ => None,
    }
}

fn web_search_session_status(status: WebSearchStatus) -> SessionItemStatus {
    match status {
        WebSearchStatus::InProgress => SessionItemStatus::InProgress,
        WebSearchStatus::Completed => SessionItemStatus::Completed,
        WebSearchStatus::Failed => SessionItemStatus::Failed,
    }
}

fn completed_status(status: &str) -> SessionItemStatus {
    match status {
        "cancelled" => SessionItemStatus::Cancelled,
        "failed" => SessionItemStatus::Failed,
        _ => SessionItemStatus::Completed,
    }
}

fn touch(at: &str, first: &mut Option<String>, updated: &mut Option<String>) {
    if first.is_none() {
        *first = Some(at.to_owned());
    }
    *updated = Some(at.to_owned());
}

fn started_tool_payload(name: &str, args: &Value) -> TurnItemDetails {
    if let Some((server, tool)) = split_mcp_tool_name(name) {
        TurnItemDetails::McpToolCall(McpToolCallItem {
            server: server.to_owned(),
            tool: tool.to_owned(),
            arguments: args.clone(),
            status: McpToolCallStatus::InProgress,
            result: None,
            error: None,
        })
    } else if name == VIEW_IMAGE_TOOL_NAME {
        TurnItemDetails::ImageView(ImageViewItem {
            path: args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        })
    } else if is_command_tool(name) {
        TurnItemDetails::CommandExecution(CommandExecutionItem {
            command: command_text(name, args),
            aggregated_output: String::new(),
            exit_code: None,
            status: CommandExecutionStatus::InProgress,
        })
    } else {
        TurnItemDetails::ToolCall(ToolCallItem {
            tool: name.to_owned(),
            arguments: Some(args.clone()),
            status: Some(ToolCallStatus::InProgress),
            output: None,
            summary: None,
        })
    }
}

fn completed_tool_payload(
    name: &str,
    args: Option<&Value>,
    accumulated_output: &str,
    ok: bool,
    summary: &str,
    output: Option<&str>,
) -> (TurnItemDetails, SessionItemStatus) {
    let combined = output
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| accumulated_output.to_owned());
    let declined = summary.to_ascii_lowercase().contains("denied");
    let status = if declined {
        SessionItemStatus::Declined
    } else if ok {
        SessionItemStatus::Completed
    } else {
        SessionItemStatus::Failed
    };
    if let Some((server, tool)) = split_mcp_tool_name(name) {
        return (
            TurnItemDetails::McpToolCall(McpToolCallItem {
                server: server.to_owned(),
                tool: tool.to_owned(),
                arguments: args.cloned().unwrap_or(Value::Null),
                status: if ok {
                    McpToolCallStatus::Completed
                } else {
                    McpToolCallStatus::Failed
                },
                result: ok.then(|| mcp_result_value(&combined)),
                error: (!ok).then(|| McpToolCallError {
                    message: summary.to_owned(),
                }),
            }),
            status,
        );
    }
    if name == VIEW_IMAGE_TOOL_NAME && ok {
        return (
            TurnItemDetails::ImageView(ImageViewItem {
                path: args
                    .and_then(|value| value.get("path"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            }),
            status,
        );
    }
    if is_command_tool(name) {
        let command = args
            .filter(|value| !value.is_null())
            .map(|value| command_text(name, value))
            .unwrap_or_else(|| name.to_owned());
        (
            TurnItemDetails::CommandExecution(CommandExecutionItem {
                command,
                aggregated_output: combined,
                exit_code: parse_exit_code(summary),
                status: match status {
                    SessionItemStatus::Declined => CommandExecutionStatus::Declined,
                    SessionItemStatus::Completed => CommandExecutionStatus::Completed,
                    _ => CommandExecutionStatus::Failed,
                },
            }),
            status,
        )
    } else {
        (
            TurnItemDetails::ToolCall(ToolCallItem {
                tool: name.to_owned(),
                arguments: args.filter(|value| !value.is_null()).cloned(),
                status: Some(match status {
                    SessionItemStatus::Declined => ToolCallStatus::Declined,
                    SessionItemStatus::Completed => ToolCallStatus::Completed,
                    _ => ToolCallStatus::Failed,
                }),
                output: (!combined.is_empty()).then_some(combined),
                summary: (!summary.is_empty()).then(|| summary.to_owned()),
            }),
            status,
        )
    }
}

fn mcp_result_value(output: &str) -> Value {
    if let Ok(value) = serde_json::from_str::<Value>(output)
        && value.get("content").is_some()
    {
        return value;
    }
    serde_json::json!({"content": [{"type": "text", "text": output}]})
}

pub(crate) fn history_reasoning(events: &[StoredSessionEvent], turn_id: &str) -> Option<String> {
    let text = events
        .iter()
        .filter_map(|stored| match &stored.event {
            CoreEvent::TurnReasoning {
                turn_id: event_turn,
                text,
            } if event_turn == turn_id => Some(text.as_str()),
            _ => None,
        })
        .collect::<String>();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

pub(crate) fn next_assistant_event<'a>(
    events: &'a [StoredSessionEvent],
    cursor: &mut usize,
) -> Option<&'a StoredSessionEvent> {
    while *cursor < events.len() {
        match &events[*cursor].event {
            CoreEvent::TurnDelta { turn_id, .. } => {
                let mut anchor = &events[*cursor];
                *cursor += 1;
                while *cursor < events.len() {
                    match &events[*cursor].event {
                        CoreEvent::TurnDelta {
                            turn_id: next_turn, ..
                        } if next_turn == turn_id => {
                            anchor = &events[*cursor];
                            *cursor += 1;
                        }
                        CoreEvent::TurnReasoning {
                            turn_id: next_turn, ..
                        } if next_turn == turn_id => {
                            *cursor += 1;
                        }
                        CoreEvent::TurnCompleted {
                            turn_id: next_turn, ..
                        }
                        | CoreEvent::TurnFailed {
                            turn_id: next_turn, ..
                        } if next_turn == turn_id => {
                            *cursor += 1;
                            break;
                        }
                        _ => break,
                    }
                }
                return Some(anchor);
            }
            CoreEvent::TurnCompleted { .. } => {
                let anchor = &events[*cursor];
                *cursor += 1;
                return Some(anchor);
            }
            _ => *cursor += 1,
        }
    }
    None
}

pub(crate) fn next_history_event<'a>(
    events: &'a [StoredSessionEvent],
    cursor: &mut usize,
    is_match: impl Fn(&CoreEvent) -> bool,
) -> Option<&'a StoredSessionEvent> {
    while *cursor < events.len() {
        let index = *cursor;
        *cursor += 1;
        if is_match(&events[index].event) {
            return Some(&events[index]);
        }
    }
    None
}

pub(crate) fn history_entry(
    role: &str,
    text: String,
    event: Option<&StoredSessionEvent>,
    tool: Option<SessionHistoryToolSummary>,
    reasoning: Option<String>,
) -> SessionHistoryEntry {
    let attachments = event
        .and_then(|event| match &event.event {
            CoreEvent::UserMessage { attachments, .. } => Some(attachments.clone()),
            _ => None,
        })
        .unwrap_or_default();
    SessionHistoryEntry {
        role: role.to_owned(),
        text,
        timestamp: event.map(|event| event.at.clone()),
        seq: event.map(|event| event.seq),
        tool,
        reasoning,
        attachments,
    }
}

pub(crate) fn history_message_text(value: &Value) -> String {
    if let Some(text) = value.get("content").and_then(Value::as_str) {
        return text.to_owned();
    }
    value
        .get("content")
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|part| part.get("data").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}
