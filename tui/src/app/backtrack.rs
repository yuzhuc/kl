//! Transcript browsing and prompt rewind state.

use super::*;
use crate::protocol::exec::{
    CommandExecutionStatus, HookPromptFragment, McpToolCallStatus, ToolCallStatus, TurnItemDetails,
    WebSearchStatus,
};
use std::collections::HashMap;

pub(super) fn subagent_activity_text(activity: &SubagentActivity) -> String {
    let action = match activity.kind {
        SubagentActivityKind::Started => "started",
        SubagentActivityKind::Interacted => "contacted",
        SubagentActivityKind::Interrupted => "interrupted",
        SubagentActivityKind::Completed => "completed",
    };
    let id = activity
        .agent_session_id
        .get(..8)
        .unwrap_or(&activity.agent_session_id);
    format!("subagent {action}: {id}")
}

pub(super) fn hook_prompt_text(fragments: &[HookPromptFragment]) -> String {
    fragments
        .iter()
        .map(|fragment| format!("hook prompt: {}", fragment.text.trim()))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn mcp_tool_output(item: &crate::protocol::exec::McpToolCallItem) -> String {
    if let Some(error) = &item.error {
        return error.message.clone();
    }
    let Some(result) = &item.result else {
        return String::new();
    };
    if let Some(content) = result.get("content").and_then(Value::as_array) {
        let text = content
            .iter()
            .map(|entry| {
                entry
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let kind = entry
                            .get("type")
                            .and_then(Value::as_str)
                            .unwrap_or("content");
                        format!("[{kind} content]")
                    })
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !text.is_empty() {
            return text;
        }
    }
    result.to_string()
}

fn item_tool_status(status: SessionItemStatus) -> ToolStatus {
    match status {
        SessionItemStatus::InProgress => ToolStatus::Running,
        SessionItemStatus::Completed => ToolStatus::Ok,
        SessionItemStatus::Failed | SessionItemStatus::Declined | SessionItemStatus::Cancelled => {
            ToolStatus::Failed
        }
    }
}

pub(super) fn history_items(history: &SessionItemListResult) -> Vec<ChatItem> {
    history_items_with_indices(history).0
}

pub(super) fn history_items_with_indices(
    history: &SessionItemListResult,
) -> (Vec<ChatItem>, HashMap<String, usize>) {
    let mut items = Vec::new();
    let mut indices = HashMap::new();
    for item in &history.items {
        let index = items.len();
        match &item.payload {
            TurnItemDetails::UserMessage(payload) => items.push(ChatItem {
                kind: ChatItemKind::User {
                    seq: item.seq,
                    text: payload.text.clone(),
                    attachments: payload.attachments.clone(),
                },
            }),
            TurnItemDetails::AgentMessage(payload) if !payload.text.is_empty() => {
                items.push(ChatItem {
                    kind: ChatItemKind::Assistant(payload.text.clone()),
                });
            }
            TurnItemDetails::HookPrompt(payload) if !payload.fragments.is_empty() => {
                items.push(ChatItem {
                    kind: ChatItemKind::Info(hook_prompt_text(&payload.fragments)),
                });
            }
            TurnItemDetails::Reasoning(payload) if !payload.text.is_empty() => {
                items.push(ChatItem {
                    kind: ChatItemKind::Reasoning(payload.text.clone()),
                });
            }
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
                items.push(ChatItem {
                    kind: ChatItemKind::Tool(ToolCell {
                        call_id: item.item_id.clone(),
                        name: "shell".to_owned(),
                        args: payload.command.clone(),
                        summary,
                        output: payload.aggregated_output.clone(),
                        diff: None,
                        status,
                        expanded: false,
                    }),
                });
            }
            TurnItemDetails::ToolCall(payload) => {
                let status = match payload.status {
                    Some(ToolCallStatus::InProgress | ToolCallStatus::WaitingApproval) | None => {
                        item_tool_status(item.status)
                    }
                    Some(ToolCallStatus::Completed) => ToolStatus::Ok,
                    Some(ToolCallStatus::Failed | ToolCallStatus::Declined) => ToolStatus::Failed,
                };
                let summary = payload.summary.clone().unwrap_or_else(|| match status {
                    ToolStatus::Running => "running".to_owned(),
                    ToolStatus::Ok => "completed".to_owned(),
                    ToolStatus::Failed => "failed".to_owned(),
                });
                items.push(ChatItem {
                    kind: ChatItemKind::Tool(ToolCell {
                        call_id: item.item_id.clone(),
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
                });
            }
            TurnItemDetails::WebSearch(payload) => {
                let (status, summary) = match payload.status {
                    WebSearchStatus::InProgress => (ToolStatus::Running, "searching web"),
                    WebSearchStatus::Completed => (ToolStatus::Ok, "search completed"),
                    WebSearchStatus::Failed => (ToolStatus::Failed, "search failed"),
                };
                items.push(ChatItem {
                    kind: ChatItemKind::Tool(ToolCell {
                        call_id: item.item_id.clone(),
                        name: "web_search".to_owned(),
                        args: payload.query.clone(),
                        summary: summary.to_owned(),
                        output: String::new(),
                        diff: None,
                        status,
                        expanded: false,
                    }),
                });
            }
            TurnItemDetails::ImageView(payload) => {
                let status = item_tool_status(item.status);
                items.push(ChatItem {
                    kind: ChatItemKind::Tool(ToolCell {
                        call_id: item.item_id.clone(),
                        name: "view_image".to_owned(),
                        args: serde_json::json!({"path": payload.path}).to_string(),
                        summary: match status {
                            ToolStatus::Running => "viewing image",
                            ToolStatus::Ok => "viewed image",
                            ToolStatus::Failed => "image view failed",
                        }
                        .to_owned(),
                        output: String::new(),
                        diff: None,
                        status,
                        expanded: false,
                    }),
                });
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
                items.push(ChatItem {
                    kind: ChatItemKind::Tool(ToolCell {
                        call_id: item.item_id.clone(),
                        name: format!("mcp__{}__{}", payload.server, payload.tool),
                        args: pretty_json(&payload.arguments),
                        summary,
                        output: mcp_tool_output(payload),
                        diff: None,
                        status,
                        expanded: false,
                    }),
                });
            }
            TurnItemDetails::FileChange(payload) => {
                let status = match payload.status {
                    crate::protocol::exec::PatchApplyStatus::InProgress => ToolStatus::Running,
                    crate::protocol::exec::PatchApplyStatus::Completed => ToolStatus::Ok,
                    crate::protocol::exec::PatchApplyStatus::Failed => ToolStatus::Failed,
                };
                let output = payload
                    .changes
                    .iter()
                    .map(|change| {
                        let kind = match change.kind {
                            crate::protocol::exec::PatchChangeKind::Add => "add",
                            crate::protocol::exec::PatchChangeKind::Delete => "delete",
                            crate::protocol::exec::PatchChangeKind::Update => "update",
                        };
                        format!("{kind} {}", change.path)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                items.push(ChatItem {
                    kind: ChatItemKind::Tool(ToolCell {
                        call_id: item.item_id.clone(),
                        name: "file_change".to_owned(),
                        args: String::new(),
                        summary: format!("{} file(s)", payload.changes.len()),
                        output,
                        diff: payload.diff.clone(),
                        status,
                        expanded: false,
                    }),
                });
            }
            TurnItemDetails::Error(payload) => {
                items.push(ChatItem {
                    kind: ChatItemKind::Error(payload.message.clone()),
                });
            }
            TurnItemDetails::ContextCompaction(payload) => {
                items.push(ChatItem {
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
                });
            }
            TurnItemDetails::Plan(payload) if !payload.text.is_empty() => {
                items.push(ChatItem {
                    kind: ChatItemKind::ProposedPlan(payload.text.clone()),
                });
            }
            TurnItemDetails::PlanUpdate(update) => {
                items.push(ChatItem {
                    kind: ChatItemKind::Plan(update.clone()),
                });
            }
            TurnItemDetails::SubagentActivity(activity) => {
                items.push(ChatItem {
                    kind: ChatItemKind::Info(subagent_activity_text(activity)),
                });
            }
            TurnItemDetails::AgentMessage(_)
            | TurnItemDetails::HookPrompt(_)
            | TurnItemDetails::Reasoning(_)
            | TurnItemDetails::Plan(_) => {}
        }
        if items.len() > index {
            indices.insert(item.item_id.clone(), index);
        }
    }
    (items, indices)
}

pub(super) fn plain_transcript_lines(
    items: &[ChatItem],
    detailed: bool,
) -> (Vec<String>, Vec<(usize, u64)>, Vec<TranscriptCopyBlock>) {
    let mut lines = Vec::new();
    let mut prompt_lines = Vec::new();
    let mut blocks = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if index > 0 && !lines.last().is_some_and(String::is_empty) {
            lines.push(String::new());
        }
        let start_line = lines.len();
        match &item.kind {
            ChatItemKind::User {
                seq,
                text,
                attachments,
            } => {
                if let Some(seq) = seq {
                    prompt_lines.push((lines.len(), *seq));
                }
                lines.push(format!("You: {text}"));
                for attachment in attachments {
                    let kind = match attachment.kind {
                        AttachmentKind::Image => "image",
                        AttachmentKind::Text => "file",
                    };
                    lines.push(format!(
                        "  [{kind}] {} · {} · {} bytes",
                        attachment.name, attachment.media_type, attachment.byte_len
                    ));
                }
            }
            ChatItemKind::Assistant(text) => {
                let mut parts = text.lines();
                if let Some(first) = parts.next() {
                    lines.push(format!("KL: {first}"));
                }
                for line in parts {
                    lines.push(format!("    {line}"));
                }
                if text.is_empty() {
                    lines.push("KL:".to_owned());
                }
            }
            ChatItemKind::Reasoning(text) => {
                if detailed {
                    for (index, line) in text.lines().enumerate() {
                        lines.push(format!(
                            "{} {line}",
                            if index == 0 { "Thinking:" } else { "        " }
                        ));
                    }
                } else {
                    let first = text.lines().next().unwrap_or_default();
                    lines.push(format!(
                        "Thinking: {first}{}",
                        if text.lines().count() > 1 { " …" } else { "" }
                    ));
                }
            }
            ChatItemKind::Tool(tool) => {
                let status = match tool.status {
                    ToolStatus::Running => "…",
                    ToolStatus::Ok => "✓",
                    ToolStatus::Failed => "✗",
                };
                let summary = if tool.summary.is_empty() {
                    tool.name.clone()
                } else {
                    format!("{} · {}", tool.name, tool.summary)
                };
                lines.push(format!("[{status}] {summary}"));
                if detailed {
                    for (label, value) in [
                        ("args", tool.args.as_str()),
                        ("output", tool.output.as_str()),
                        ("diff", tool.diff.as_deref().unwrap_or_default()),
                    ] {
                        if value.trim().is_empty() {
                            continue;
                        }
                        for line in value.lines() {
                            lines.push(format!("    {label}: {line}"));
                        }
                    }
                } else if !tool.output.is_empty() {
                    lines.push(format!(
                        "    {} line(s) of output hidden (Ctrl+T for details)",
                        tool.output.lines().count()
                    ));
                }
            }
            ChatItemKind::Plan(update) => {
                for (index, line) in plan_update_text(update).lines().enumerate() {
                    lines.push(if index == 0 {
                        format!("Plan: {line}")
                    } else {
                        format!("  {line}")
                    });
                }
            }
            ChatItemKind::ProposedPlan(text) => {
                lines.push("Proposed Plan:".to_owned());
                for line in text.lines() {
                    lines.push(format!("  {line}"));
                }
            }
            ChatItemKind::System(text) => lines.push(format!("System: {text}")),
            ChatItemKind::Info(text) => lines.push(format!("Info: {text}")),
            ChatItemKind::Error(text) => lines.push(format!("Error: {text}")),
        }
        let end_line = lines.len().saturating_sub(1).max(start_line);
        match &item.kind {
            ChatItemKind::User { text, .. } => blocks.push(TranscriptCopyBlock {
                start_line,
                end_line,
                label: "User message".to_owned(),
                text: text.clone(),
            }),
            ChatItemKind::Assistant(text) => {
                blocks.push(TranscriptCopyBlock {
                    start_line,
                    end_line,
                    label: "Assistant message".to_owned(),
                    text: text.clone(),
                });
                blocks.extend(markdown_subblocks(text, start_line, end_line));
            }
            ChatItemKind::Reasoning(text) => blocks.push(TranscriptCopyBlock {
                start_line,
                end_line,
                label: "Reasoning".to_owned(),
                text: text.clone(),
            }),
            ChatItemKind::Tool(tool) => blocks.push(TranscriptCopyBlock {
                start_line,
                end_line,
                label: format!("Tool {}", tool.name),
                text: tool_copy_text(tool),
            }),
            ChatItemKind::Plan(update) => blocks.push(TranscriptCopyBlock {
                start_line,
                end_line,
                label: "Plan update".to_owned(),
                text: plan_update_text(update),
            }),
            ChatItemKind::ProposedPlan(text) => blocks.push(TranscriptCopyBlock {
                start_line,
                end_line,
                label: "Proposed plan".to_owned(),
                text: text.clone(),
            }),
            ChatItemKind::System(text) => blocks.push(TranscriptCopyBlock {
                start_line,
                end_line,
                label: "System".to_owned(),
                text: text.clone(),
            }),
            ChatItemKind::Info(text) => blocks.push(TranscriptCopyBlock {
                start_line,
                end_line,
                label: "Info".to_owned(),
                text: text.clone(),
            }),
            ChatItemKind::Error(text) => blocks.push(TranscriptCopyBlock {
                start_line,
                end_line,
                label: "Error".to_owned(),
                text: text.clone(),
            }),
        }
    }
    (lines, prompt_lines, blocks)
}

pub(super) fn markdown_subblocks(
    text: &str,
    start_line: usize,
    end_line: usize,
) -> Vec<TranscriptCopyBlock> {
    let source = text.lines().collect::<Vec<_>>();
    if source.is_empty() {
        return Vec::new();
    }
    let mut blocks = Vec::new();
    let mut fenced = vec![false; source.len()];
    let mut index = 0;
    while index < source.len() {
        let Some((fence_char, fence_len, language)) = fence_open(source[index]) else {
            index += 1;
            continue;
        };
        let block_start = start_line.saturating_add(index);
        let mut content = Vec::new();
        let mut cursor = index + 1;
        while cursor < source.len() && !fence_close(source[cursor], fence_char, fence_len) {
            content.push(source[cursor]);
            cursor += 1;
        }
        let fence_end = cursor.min(source.len().saturating_sub(1));
        for line in &mut fenced[index..=fence_end] {
            *line = true;
        }
        let block_end = start_line.saturating_add(fence_end).min(end_line);
        let label = language
            .filter(|value| !value.is_empty())
            .map(|value| format!("{value} code"))
            .unwrap_or_else(|| "Code block".to_owned());
        blocks.push(TranscriptCopyBlock {
            start_line: block_start,
            end_line: block_end.max(block_start),
            label,
            text: content.join("\n"),
        });
        index = if cursor < source.len() {
            cursor + 1
        } else {
            source.len()
        };
    }
    index = 0;
    while index < source.len() {
        if fenced[index] || !source[index].trim_start().starts_with('>') {
            index += 1;
            continue;
        }
        let block_start = start_line.saturating_add(index);
        let mut content = Vec::new();
        while index < source.len() && source[index].trim_start().starts_with('>') {
            let line = source[index]
                .trim_start()
                .strip_prefix('>')
                .unwrap_or_default();
            content.push(line.strip_prefix(' ').unwrap_or(line));
            index += 1;
        }
        let block_end = start_line
            .saturating_add(index.saturating_sub(1))
            .min(end_line);
        let text = content.join("\n");
        if !text.trim().is_empty() {
            blocks.push(TranscriptCopyBlock {
                start_line: block_start,
                end_line: block_end.max(block_start),
                label: "Blockquote".to_owned(),
                text,
            });
        }
    }
    blocks
}

fn fence_open(line: &str) -> Option<(char, usize, Option<String>)> {
    let trimmed = line.trim_start();
    let fence_char = trimmed.chars().next()?;
    if fence_char != '`' && fence_char != '~' {
        return None;
    }
    let fence_len = trimmed.chars().take_while(|ch| *ch == fence_char).count();
    if fence_len < 3 {
        return None;
    }
    let rest = trimmed[fence_len..].trim();
    if fence_char == '`' && rest.contains('`') {
        return None;
    }
    let language = rest
        .split_whitespace()
        .next()
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    Some((fence_char, fence_len, language))
}

fn fence_close(line: &str, fence_char: char, fence_len: usize) -> bool {
    let trimmed = line.trim_start();
    let count = trimmed.chars().take_while(|ch| *ch == fence_char).count();
    count >= fence_len && trimmed[count..].trim().is_empty()
}

fn tool_copy_text(tool: &ToolCell) -> String {
    let status = match tool.status {
        ToolStatus::Running => "running",
        ToolStatus::Ok => "ok",
        ToolStatus::Failed => "failed",
    };
    let mut out = format!("[{}] ({status})", tool.name);
    if !tool.summary.trim().is_empty() {
        out.push_str("\n");
        out.push_str(tool.summary.trim_end());
    }
    if !tool.args.trim().is_empty() {
        out.push_str("\n\nArguments:\n");
        out.push_str(tool.args.trim_end());
    }
    if let Some(diff) = tool
        .diff
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        out.push_str("\n\nDiff:\n");
        out.push_str(diff.trim_end());
    }
    if !tool.output.trim().is_empty() {
        out.push_str("\n\nOutput:\n");
        out.push_str(tool.output.trim_end());
    }
    out
}

pub(super) fn copy_targets_for_markdown(text: &str) -> Vec<(String, String)> {
    let mut targets = vec![("Whole response".to_owned(), text.to_owned())];
    let end_line = text.lines().count().saturating_sub(1);
    for block in markdown_subblocks(text, 0, end_line) {
        if block.label == "Code block"
            || block.label.ends_with(" code")
            || block.label == "Blockquote"
        {
            targets.push((block.label, block.text));
        }
    }
    targets
}

pub(super) fn build_transcript_overlay(
    title: String,
    session_id: String,
    items: &[ChatItem],
    allow_rewind: bool,
    detailed: bool,
    initial_seq: Option<u64>,
) -> Overlay {
    let (lines, prompt_lines, blocks) = plain_transcript_lines(items, detailed);
    let cursor = initial_seq
        .and_then(|seq| {
            prompt_lines
                .iter()
                .find(|(_, candidate)| *candidate == seq)
                .map(|(line, _)| *line)
        })
        .unwrap_or_else(|| lines.len().saturating_sub(1));
    let scroll = cursor.saturating_sub(25);
    let footer = if allow_rewind {
        "↑↓ scroll · ←→/hl prompts · enter rewind · ctrl+t details · / find · m table/markdown · v select · y copy · esc close"
    } else {
        "↑↓ scroll · / find · m table/markdown · v select · y copy · esc close"
    };
    Overlay {
        kind: OverlayKind::Transcript,
        title,
        items: Vec::new(),
        selected: 0,
        scroll,
        detail: None,
        loading: false,
        footer: footer.to_owned(),
        filter: String::new(),
        filter_cursor: 0,
        transcript: Some(TranscriptSelection {
            lines,
            scroll,
            cursor,
            cursor_column: 0,
            preferred_column: None,
            anchor: None,
            selection_unit: TranscriptSelectionUnit::Character,
            last_click: None,
            find_input: false,
            find_query: String::new(),
            matches: Vec::new(),
            match_index: 0,
            prompt_lines,
            blocks,
            marked_block: None,
            session_id,
            allow_rewind,
            detailed,
        }),
        picker: None,
        next_cursor: None,
        loading_more: false,
        terminal: None,
        search: None,
    }
}

impl AppState {
    pub(super) fn user_prompt_seqs(&self) -> Vec<u64> {
        self.items
            .iter()
            .filter_map(|item| match &item.kind {
                ChatItemKind::User { seq: Some(seq), .. } => Some(*seq),
                _ => None,
            })
            .collect()
    }

    pub(super) fn begin_backtrack(&mut self) -> Vec<AppAction> {
        if self.active_turn.is_some() || self.turn_starting {
            return self.cancel_active_turn();
        }
        if !self.modals.is_empty() || self.overlay.is_some() || self.popup.is_some() {
            return Vec::new();
        }
        let prompts = self.user_prompt_seqs();
        let Some(selected_seq) = prompts.last().copied() else {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info("No previous message to edit.".to_owned()),
            });
            return Vec::new();
        };
        self.backtrack = BacktrackState {
            active: true,
            primed: false,
            selected_seq: Some(selected_seq),
            pending: false,
            loading_older: false,
            saved_composer: self.composer.clone(),
            saved_attachments: self.pending_attachments.clone(),
            saved_scroll: self.scroll,
            saved_follow: self.follow,
            saved_history_recall_index: self.history_recall_index,
            saved_history_recall_draft: self.history_recall_draft.clone(),
        };
        self.reset_history_recall();
        self.follow = false;
        Vec::new()
    }

    pub(super) fn cancel_backtrack(&mut self) -> Vec<AppAction> {
        if !self.backtrack.active {
            return Vec::new();
        }
        let saved = std::mem::take(&mut self.backtrack);
        self.composer = saved.saved_composer;
        self.pending_attachments = saved.saved_attachments;
        self.scroll = saved.saved_scroll;
        self.follow = saved.saved_follow;
        self.history_recall_index = saved.saved_history_recall_index;
        self.history_recall_draft = saved.saved_history_recall_draft;
        self.popup = None;
        Vec::new()
    }

    pub(super) fn move_backtrack(&mut self, delta: isize) -> Vec<AppAction> {
        if !self.backtrack.active {
            return Vec::new();
        }
        let prompts = self.user_prompt_seqs();
        if prompts.is_empty() {
            return self.cancel_backtrack();
        }
        let current = self
            .backtrack
            .selected_seq
            .and_then(|seq| prompts.iter().position(|candidate| *candidate == seq))
            .unwrap_or_else(|| prompts.len().saturating_sub(1));
        let next = if delta < 0 {
            current.saturating_sub(delta.unsigned_abs())
        } else {
            (current + delta as usize).min(prompts.len() - 1)
        };
        self.backtrack.selected_seq = Some(prompts[next]);
        self.follow = false;
        let mut actions = Vec::new();
        if next == 0 && delta < 0 && !self.backtrack.loading_older {
            if let Some(cursor) = self.history_next_cursor.clone() {
                self.backtrack.loading_older = true;
                actions.push(self.rpc_action(
                    RpcTag::HistoryOlder,
                    methods::SESSION_ITEM_LIST,
                    json!({
                        "session_id": self.snapshot.session_id,
                        "limit": 100,
                        "cursor": cursor
                    }),
                ));
            }
        }
        actions
    }

    pub(super) fn request_rewind(&mut self, from_seq: u64) -> Vec<AppAction> {
        if self.active_turn.is_some() || self.turn_starting {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info("cannot rewind while a turn is running".to_owned()),
            });
            return Vec::new();
        }
        if !self.user_prompt_seqs().contains(&from_seq) {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info("No previous message to edit.".to_owned()),
            });
            return Vec::new();
        }
        self.backtrack.pending = true;
        vec![self.rpc_action(
            RpcTag::Rewind,
            methods::SESSION_REWIND,
            json!({"session_id": self.snapshot.session_id, "from_seq": from_seq}),
        )]
    }

    pub(super) fn open_transcript(&mut self) -> Vec<AppAction> {
        let title = format!(
            "KL  /  Transcript{}",
            if self.detailed_transcript {
                " (details)"
            } else {
                ""
            }
        );
        let allow_rewind = self.active_turn.is_none() && !self.turn_starting;
        let initial_seq = self.backtrack.selected_seq;
        let overlay = build_transcript_overlay(
            title,
            self.snapshot.session_id.clone(),
            &self.items,
            allow_rewind,
            self.detailed_transcript || self.verbose,
            initial_seq,
        );
        self.overlay = Some(overlay);
        Vec::new()
    }

    pub(super) fn open_backtrack_preview(&mut self) -> Vec<AppAction> {
        self.backtrack.primed = false;
        if self.active_turn.is_some()
            || self.turn_starting
            || !self.modals.is_empty()
            || self.overlay.is_some()
            || self.popup.is_some()
        {
            return Vec::new();
        }
        let mut actions = self.begin_backtrack();
        if self.backtrack.active {
            actions.extend(self.open_transcript());
        }
        actions
    }

    pub(super) fn open_transcript_search(&mut self) -> Vec<AppAction> {
        if self.overlay.is_none() {
            let actions = self.open_transcript();
            if let Some(transcript) = self
                .overlay
                .as_mut()
                .and_then(|overlay| overlay.transcript.as_mut())
            {
                transcript.find_input = true;
            }
            return actions;
        }
        if let Some(transcript) = self
            .overlay
            .as_mut()
            .filter(|overlay| overlay.kind == OverlayKind::Transcript)
            .and_then(|overlay| overlay.transcript.as_mut())
        {
            transcript.find_input = true;
        }
        Vec::new()
    }

    pub(super) fn start_transcript_selection(&mut self) -> Vec<AppAction> {
        let actions = if self.overlay.is_none() {
            self.open_transcript()
        } else {
            Vec::new()
        };
        let Some(overlay) = self
            .overlay
            .as_mut()
            .filter(|overlay| overlay.kind == OverlayKind::Transcript)
        else {
            return Vec::new();
        };
        if let Some(transcript) = overlay.transcript.as_mut() {
            transcript.find_input = false;
            transcript.marked_block = None;
            transcript.selection_unit = super::TranscriptSelectionUnit::Character;
            transcript.anchor = Some(super::transcript_cursor_point(transcript));
            transcript.last_click = None;
        }
        actions
    }

    pub(super) fn clear_activity_focus(&mut self) {
        self.focused_activity = None;
        self.focused_activity_expanded = false;
    }

    pub(super) fn focus_activity(&mut self) -> Vec<AppAction> {
        if self
            .overlay
            .as_ref()
            .is_some_and(|overlay| overlay.kind != OverlayKind::Transcript)
        {
            return Vec::new();
        }
        if self.overlay.is_none() && self.focused_activity.is_some() {
            self.clear_activity_focus();
            return Vec::new();
        }
        let latest = self
            .items
            .iter()
            .enumerate()
            .rposition(|(_, item)| super::is_activity_item(item));
        if self.overlay.is_none() && latest.is_none() {
            return Vec::new();
        }
        if let Some(index) = latest {
            self.focused_activity = Some(index);
            self.focused_activity_expanded = false;
        }

        let actions = if self.overlay.is_none() {
            self.detailed_transcript = true;
            self.open_transcript()
        } else {
            Vec::new()
        };
        let Some(transcript) = self
            .overlay
            .as_mut()
            .and_then(|overlay| overlay.transcript.as_mut())
        else {
            return actions;
        };
        let Some(index) = transcript.blocks.iter().rposition(|block| {
            block.label.starts_with("Tool ")
                || block.label == "Reasoning"
                || block.text.starts_with("subagent ")
        }) else {
            return actions;
        };
        let block = &transcript.blocks[index];
        transcript.cursor = block.start_line;
        transcript.cursor_column = 0;
        transcript.preferred_column = None;
        transcript.scroll = transcript.cursor.saturating_sub(10);
        transcript.marked_block = Some(index);
        transcript.anchor = None;
        transcript.last_click = None;
        actions
    }

    pub(super) fn handle_inline_activity_key(&mut self, key: KeyEvent) -> Option<Vec<AppAction>> {
        if self.overlay.is_some() || !self.modals.is_empty() || self.focused_activity.is_none() {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc if !ctrl && !alt => {
                self.clear_activity_focus();
                Some(Vec::new())
            }
            KeyCode::Enter | KeyCode::Char(' ') if !ctrl && !alt => {
                self.focused_activity_expanded = !self.focused_activity_expanded;
                Some(Vec::new())
            }
            KeyCode::Left | KeyCode::Char('h') if !ctrl && !alt => {
                self.focused_activity_expanded = false;
                Some(Vec::new())
            }
            KeyCode::Right | KeyCode::Char('l') if !ctrl && !alt => {
                self.focused_activity_expanded = true;
                Some(Vec::new())
            }
            KeyCode::Up | KeyCode::Char('k') if !ctrl && !alt => {
                self.move_inline_activity(-1);
                Some(Vec::new())
            }
            KeyCode::Down | KeyCode::Char('j') if !ctrl && !alt => {
                self.move_inline_activity(1);
                Some(Vec::new())
            }
            KeyCode::PageUp if !ctrl && !alt => {
                self.move_inline_activity(-5);
                Some(Vec::new())
            }
            KeyCode::PageDown if !ctrl && !alt => {
                self.move_inline_activity(5);
                Some(Vec::new())
            }
            KeyCode::Home if !ctrl && !alt => {
                self.jump_inline_activity(false);
                Some(Vec::new())
            }
            KeyCode::End if !ctrl && !alt => {
                self.jump_inline_activity(true);
                Some(Vec::new())
            }
            _ => None,
        }
    }

    fn jump_inline_activity(&mut self, last: bool) {
        let index = if last {
            self.items
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, item)| super::is_activity_item(item).then_some(index))
        } else {
            self.items
                .iter()
                .enumerate()
                .find_map(|(index, item)| super::is_activity_item(item).then_some(index))
        };
        self.focused_activity = index;
        self.focused_activity_expanded = false;
    }

    fn move_inline_activity(&mut self, delta: isize) {
        let indices = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| super::is_activity_item(item).then_some(index))
            .collect::<Vec<_>>();
        if indices.is_empty() {
            self.focused_activity = None;
            self.focused_activity_expanded = false;
            return;
        }
        let current = self.focused_activity.unwrap_or(indices[0]);
        let position = indices
            .iter()
            .position(|index| *index == current)
            .unwrap_or(0);
        let next = if delta < 0 {
            position.saturating_sub(delta.unsigned_abs())
        } else {
            position
                .saturating_add(delta as usize)
                .min(indices.len() - 1)
        };
        self.focused_activity = Some(indices[next]);
        self.focused_activity_expanded = false;
    }

    pub(super) fn open_approval_thread(&mut self) -> Vec<AppAction> {
        if self.overlay.is_some() {
            return Vec::new();
        }
        let Some(Modal::Approval(approval)) = self.modals.front() else {
            return Vec::new();
        };
        let call_id = approval.call_id.clone();
        let Some(tool_text) = self.items.iter().find_map(|item| match &item.kind {
            ChatItemKind::Tool(tool) if tool.call_id == call_id => Some(tool_copy_text(tool)),
            _ => None,
        }) else {
            return Vec::new();
        };

        let pending_modals = std::mem::take(&mut self.modals);
        self.detailed_transcript = true;
        let actions = self.open_transcript();
        let Some(transcript) = self
            .overlay
            .as_mut()
            .and_then(|overlay| overlay.transcript.as_mut())
        else {
            self.modals = pending_modals;
            return actions;
        };
        let Some(index) = transcript
            .blocks
            .iter()
            .rposition(|block| block.label.starts_with("Tool ") && block.text == tool_text)
        else {
            self.overlay = None;
            self.modals = pending_modals;
            return Vec::new();
        };
        let block = &transcript.blocks[index];
        transcript.cursor = block.start_line;
        transcript.scroll = transcript.cursor.saturating_sub(10);
        self.pending_modals = Some(pending_modals);
        actions
    }

    pub(super) fn open_copy_picker(&mut self) -> Vec<AppAction> {
        let Some(text) = self.items.iter().rev().find_map(|item| match &item.kind {
            ChatItemKind::Assistant(text) if !text.trim().is_empty() => Some(text.clone()),
            _ => None,
        }) else {
            self.items.push(ChatItem {
                kind: ChatItemKind::Info("no assistant response to copy".to_owned()),
            });
            return Vec::new();
        };
        let items = copy_targets_for_markdown(&text)
            .into_iter()
            .map(|(label, text)| {
                let detail = text
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .map(|line| truncate_chars(line.trim(), 72))
                    .unwrap_or_default();
                OverlayItem {
                    label,
                    detail,
                    data: json!({"text": text}),
                }
            })
            .collect();
        let mut overlay = Overlay::loading(OverlayKind::Copy);
        overlay.loading = false;
        overlay.items = items;
        overlay.footer = "↑↓ choose · enter copy · esc close".to_owned();
        self.overlay = Some(overlay);
        Vec::new()
    }

    pub(super) fn load_older_transcript_history(&mut self) -> Vec<AppAction> {
        if self.backtrack.loading_older {
            return Vec::new();
        }
        let Some(cursor) = self.history_next_cursor.clone() else {
            return Vec::new();
        };
        self.backtrack.loading_older = true;
        vec![self.rpc_action(
            RpcTag::HistoryOlder,
            methods::SESSION_ITEM_LIST,
            json!({
                "session_id": self.snapshot.session_id,
                "limit": 100,
                "cursor": cursor
            }),
        )]
    }

    pub(super) fn refresh_transcript_overlay(&mut self) {
        let Some(overlay) = self.overlay.take() else {
            return;
        };
        if overlay.kind != OverlayKind::Transcript {
            self.overlay = Some(overlay);
            return;
        }
        let Some(transcript) = overlay.transcript.as_ref() else {
            self.overlay = Some(overlay);
            return;
        };
        let session_id = transcript.session_id.clone();
        let allow_rewind = transcript.allow_rewind;
        let detailed = self.detailed_transcript || self.verbose;
        let old_cursor = transcript.cursor;
        let old_cursor_column = transcript.cursor_column;
        let old_preferred_column = transcript.preferred_column;
        let old_scroll = transcript.scroll;
        let old_anchor = transcript.anchor;
        let old_selection_unit = transcript.selection_unit;
        let old_find_input = transcript.find_input;
        let old_find_query = transcript.find_query.clone();
        let old_match_index = transcript.match_index;
        let current_seq = transcript
            .prompt_lines
            .iter()
            .find_map(|(line, seq)| (*line == transcript.cursor).then_some(*seq));
        let old_marked = transcript
            .marked_block
            .and_then(|index| transcript.blocks.get(index))
            .map(|block| (block.label.clone(), block.text.clone()));
        let title = overlay.title.clone();
        let mut refreshed = build_transcript_overlay(
            title,
            session_id,
            &self.items,
            allow_rewind,
            detailed,
            current_seq,
        );
        if let Some(transcript) = refreshed.transcript.as_mut() {
            let max = transcript.lines.len().saturating_sub(1);
            transcript.cursor = current_seq
                .and_then(|seq| {
                    transcript
                        .prompt_lines
                        .iter()
                        .find_map(|(line, candidate)| (*candidate == seq).then_some(*line))
                })
                .unwrap_or_else(|| old_cursor.min(max));
            transcript.cursor_column = super::transcript_byte_boundary(
                transcript
                    .lines
                    .get(transcript.cursor)
                    .map(String::as_str)
                    .unwrap_or_default(),
                old_cursor_column,
            );
            transcript.preferred_column = old_preferred_column;
            transcript.scroll = old_scroll.min(max);
            transcript.anchor = old_anchor.map(|anchor| {
                super::transcript_point(&transcript.lines, anchor.line.min(max), anchor.column)
            });
            transcript.selection_unit = old_selection_unit;
            transcript.find_input = old_find_input;
            transcript.find_query = old_find_query.clone();
            transcript.matches = if old_find_query.is_empty() {
                Vec::new()
            } else {
                super::find_lines(&transcript.lines, &old_find_query)
            };
            transcript.match_index = if transcript.matches.is_empty() {
                0
            } else {
                old_match_index.min(transcript.matches.len() - 1)
            };
            transcript.marked_block = old_marked.and_then(|(label, text)| {
                transcript
                    .blocks
                    .iter()
                    .rposition(|block| block.label == label && block.text == text)
            });
        }
        self.overlay = Some(refreshed);
    }

    pub(super) fn export_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "# KL Session `{}`\n\n- Workspace: `{}`\n- Provider: `{}`\n- Model: `{}`\n\n",
            self.snapshot.session_id,
            self.snapshot.workspace,
            self.snapshot.provider,
            self.snapshot.model
        ));
        for item in &self.items {
            match &item.kind {
                ChatItemKind::User {
                    text, attachments, ..
                } => {
                    out.push_str("## User\n\n");
                    out.push_str(text.trim_end());
                    out.push_str("\n\n");
                    for attachment in attachments {
                        let kind = match attachment.kind {
                            AttachmentKind::Image => "image",
                            AttachmentKind::Text => "file",
                        };
                        out.push_str(&format!(
                            "- attachment: `{}` ({}, {} bytes, {kind})\n",
                            attachment.name, attachment.media_type, attachment.byte_len
                        ));
                    }
                    if !attachments.is_empty() {
                        out.push('\n');
                    }
                }
                ChatItemKind::Assistant(text) => {
                    out.push_str("## Assistant\n\n");
                    out.push_str(text.trim_end());
                    out.push_str("\n\n");
                }
                ChatItemKind::Reasoning(text) => {
                    out.push_str("<details>\n<summary>Reasoning</summary>\n\n");
                    out.push_str(text.trim_end());
                    out.push_str("\n\n</details>\n\n");
                }
                ChatItemKind::Tool(tool) => {
                    let status = match tool.status {
                        ToolStatus::Running => "running",
                        ToolStatus::Ok => "ok",
                        ToolStatus::Failed => "failed",
                    };
                    out.push_str(&format!("### Tool `{}` ({status})\n\n", tool.name));
                    if !tool.summary.trim().is_empty() {
                        out.push_str(tool.summary.trim());
                        out.push_str("\n\n");
                    }
                    if !tool.args.trim().is_empty() {
                        out.push_str("Arguments:\n\n````text\n");
                        out.push_str(tool.args.trim_end());
                        out.push_str("\n````\n\n");
                    }
                    if let Some(diff) = tool
                        .diff
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                    {
                        out.push_str("Diff:\n\n````diff\n");
                        out.push_str(diff.trim_end());
                        out.push_str("\n````\n\n");
                    }
                    if !tool.output.trim().is_empty() {
                        out.push_str("Output:\n\n````text\n");
                        out.push_str(tool.output.trim_end());
                        out.push_str("\n````\n\n");
                    }
                }
                ChatItemKind::Plan(update) => {
                    out.push_str("## Updated Plan\n\n");
                    out.push_str(&plan_update_text(update));
                    out.push_str("\n\n");
                }
                ChatItemKind::ProposedPlan(text) => {
                    out.push_str("## Proposed Plan\n\n");
                    out.push_str(text.trim_end());
                    out.push_str("\n\n");
                }
                ChatItemKind::System(text) => {
                    out.push_str(&format!("> System: {}\n\n", text.trim()))
                }
                ChatItemKind::Info(text) => out.push_str(&format!("> Info: {}\n\n", text.trim())),
                ChatItemKind::Error(text) => out.push_str(&format!("> Error: {}\n\n", text.trim())),
            }
        }
        out
    }

    pub(super) fn apply_rewind_result(&mut self, result: Result<Value, String>) -> Vec<AppAction> {
        self.backtrack.pending = false;
        let result = match result.map_err(|error| error.to_string()).and_then(|value| {
            serde_json::from_value::<SessionRewindResult>(value)
                .map_err(|error| format!("invalid rewind response: {error}"))
        }) {
            Ok(result) => result,
            Err(error) => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!("rewind failed: {error}")),
                });
                return Vec::new();
            }
        };
        if let Some(index) = self.items.iter().position(|item| {
            matches!(
                &item.kind,
                ChatItemKind::User {
                    seq: Some(seq),
                    ..
                } if *seq == result.from_seq
            )
        }) {
            self.items.truncate(index);
        }
        self.clear_activity_focus();
        self.active_turn = None;
        self.turn_starting = false;
        self.streaming_assistant = None;
        self.streaming_reasoning = None;
        self.tool_indices.clear();
        self.snapshot.turn_state = "idle".to_owned();
        self.overlay = None;
        self.overlay_return = None;
        self.popup = None;
        self.backtrack = BacktrackState::default();
        self.history_search = None;
        self.follow = true;
        self.scroll = 0;
        self.composer.set_text(result.prompt);
        self.reset_history_recall();
        self.reset_queue_edit();
        self.pending_attachments.clear();
        for attachment in result.attachments {
            let temp_id = self.next_temp_id;
            self.next_temp_id += 1;
            self.pending_attachments.push(PendingAttachment {
                temp_id,
                name: attachment.name,
                media_type: attachment.media_type,
                kind: attachment.kind,
                byte_len: attachment.byte_len,
                attachment_id: Some(attachment.attachment_id),
                uploading: false,
                preview: None,
            });
        }
        vec![self.rpc_action(
            RpcTag::Status,
            methods::SESSION_STATUS,
            json!({"session_id": self.snapshot.session_id}),
        )]
    }

    pub(super) fn apply_history_older(&mut self, result: Result<Value, String>) -> Vec<AppAction> {
        self.backtrack.loading_older = false;
        let history = match result.map_err(|error| error.to_string()).and_then(|value| {
            serde_json::from_value::<SessionItemListResult>(value)
                .map_err(|error| format!("invalid history response: {error}"))
        }) {
            Ok(history) => history,
            Err(error) => {
                self.items.push(ChatItem {
                    kind: ChatItemKind::Error(format!("older history failed: {error}")),
                });
                return Vec::new();
            }
        };
        if history.session_id != self.snapshot.session_id {
            return Vec::new();
        }
        let previous = self
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.transcript.as_ref())
            .map(|transcript| {
                (
                    transcript.lines.len(),
                    transcript.cursor,
                    transcript.scroll,
                    transcript.anchor,
                    transcript.find_input,
                    transcript.find_query.clone(),
                    transcript.match_index,
                    transcript
                        .prompt_lines
                        .iter()
                        .find_map(|(line, seq)| (*line == transcript.cursor).then_some(*seq)),
                )
            });
        let existing_seqs = self.user_prompt_seqs();
        let mut older = history_items(&history);
        older.retain(|item| match &item.kind {
            ChatItemKind::User { seq: Some(seq), .. } => !existing_seqs.contains(seq),
            _ => true,
        });
        if !older.is_empty() {
            older.append(&mut self.items);
            self.items = older;
            self.clear_activity_focus();
            self.refresh_transcript_overlay();
            if let Some((
                old_lines,
                old_cursor,
                old_scroll,
                old_anchor,
                find_input,
                find_query,
                old_match_index,
                prompt_seq,
            )) = previous
            {
                if let Some(transcript) = self
                    .overlay
                    .as_mut()
                    .and_then(|overlay| overlay.transcript.as_mut())
                {
                    let max = transcript.lines.len().saturating_sub(1);
                    let delta = transcript.lines.len().saturating_sub(old_lines);
                    transcript.cursor = prompt_seq
                        .and_then(|seq| {
                            transcript
                                .prompt_lines
                                .iter()
                                .find(|(_, candidate)| *candidate == seq)
                                .map(|(line, _)| *line)
                        })
                        .unwrap_or_else(|| old_cursor.saturating_add(delta).min(max));
                    transcript.cursor_column = super::transcript_byte_boundary(
                        transcript
                            .lines
                            .get(transcript.cursor)
                            .map(String::as_str)
                            .unwrap_or_default(),
                        transcript.cursor_column,
                    );
                    transcript.scroll = old_scroll.saturating_add(delta).min(max);
                    transcript.anchor = old_anchor.map(|anchor| {
                        super::transcript_point(
                            &transcript.lines,
                            anchor.line.saturating_add(delta).min(max),
                            anchor.column,
                        )
                    });
                    transcript.find_input = find_input;
                    transcript.find_query = find_query;
                    transcript.matches = find_lines(&transcript.lines, &transcript.find_query);
                    transcript.match_index =
                        old_match_index.min(transcript.matches.len().saturating_sub(1));
                }
            }
        }
        self.history_next_cursor = history.next_cursor;
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_targets_extract_whole_response_code_and_blockquotes() {
        let source = "Intro **bold**\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n\n> first\n> second\n";
        let targets = copy_targets_for_markdown(source);
        assert_eq!(targets[0], ("Whole response".to_owned(), source.to_owned()));
        assert!(targets.contains(&(
            "rust code".to_owned(),
            "fn main() {\n    println!(\"hi\");\n}".to_owned()
        )));
        assert!(targets.contains(&("Blockquote".to_owned(), "first\nsecond".to_owned())));
    }

    #[test]
    fn transcript_copy_blocks_map_back_to_display_lines() {
        let items = vec![ChatItem {
            kind: ChatItemKind::Assistant("Intro\n\n```sh\necho hi\n```\n\n> quoted".to_owned()),
        }];
        let (lines, _, blocks) = plain_transcript_lines(&items, false);
        let code = blocks
            .iter()
            .find(|block| block.label == "sh code")
            .expect("code block");
        assert!(lines[code.start_line].contains("```sh"));
        assert!(lines[code.end_line].contains("```"));
        assert_eq!(code.text, "echo hi");
        let whole = blocks
            .iter()
            .find(|block| block.label == "Assistant message")
            .unwrap();
        assert_eq!(whole.start_line, 0);
        assert_eq!(whole.end_line, lines.len() - 1);
    }

    #[test]
    fn plan_updates_render_as_copyable_checklist_text() {
        use crate::protocol::exec::{PlanItemArg, StepStatus, UpdatePlanArgs};

        let items = vec![ChatItem {
            kind: ChatItemKind::Plan(UpdatePlanArgs {
                explanation: Some("Track the migration".to_owned()),
                plan: vec![
                    PlanItemArg {
                        step: "protocol".to_owned(),
                        status: StepStatus::Completed,
                    },
                    PlanItemArg {
                        step: "tui".to_owned(),
                        status: StepStatus::InProgress,
                    },
                ],
            }),
        }];
        let (lines, _, blocks) = plain_transcript_lines(&items, false);
        assert!(lines[0].contains("Plan: Updated Plan (1/2 complete)"));
        let block = blocks
            .iter()
            .find(|block| block.label == "Plan update")
            .expect("plan copy block");
        assert!(block.text.contains("Track the migration"));
        assert!(block.text.contains("[x] protocol"));
        assert!(block.text.contains("[~] tui"));
    }

    #[test]
    fn typed_history_projects_mcp_tool_call_as_tool_cell() {
        use crate::protocol::exec::{McpToolCallItem, McpToolCallStatus};

        let history = SessionItemListResult {
            session_id: "session-1".to_owned(),
            items: vec![SessionItem {
                item_id: "item_tool_63616c6c2d6d6370".to_owned(),
                session_id: "session-1".to_owned(),
                turn_id: Some("turn-1".to_owned()),
                seq: Some(2),
                status: SessionItemStatus::Completed,
                created_at: None,
                updated_at: None,
                revision: 3,
                payload: TurnItemDetails::McpToolCall(McpToolCallItem {
                    server: "github".to_owned(),
                    tool: "create_issue".to_owned(),
                    arguments: serde_json::json!({"title": "bug"}),
                    status: McpToolCallStatus::Completed,
                    result: Some(serde_json::json!({
                        "content": [{"type": "text", "text": "#1"}]
                    })),
                    error: None,
                }),
            }],
            next_cursor: None,
        };
        let mapped = history_items(&history);
        assert!(matches!(
            mapped.as_slice(),
            [ChatItem {
                kind: ChatItemKind::Tool(tool)
            }] if tool.name == "mcp__github__create_issue"
                && tool.status == ToolStatus::Ok
                && tool.summary == "called mcp tool create_issue"
                && tool.output == "#1"
        ));
    }

    #[test]
    fn typed_history_projects_hook_prompt_as_info() {
        use crate::protocol::exec::{HookPromptFragment, HookPromptItem};

        let history = SessionItemListResult {
            session_id: "session-1".to_owned(),
            items: vec![SessionItem {
                item_id: "item_7_hook_prompt".to_owned(),
                session_id: "session-1".to_owned(),
                turn_id: Some("turn-1".to_owned()),
                seq: Some(7),
                status: SessionItemStatus::Completed,
                created_at: None,
                updated_at: None,
                revision: 1,
                payload: TurnItemDetails::HookPrompt(HookPromptItem {
                    fragments: vec![
                        HookPromptFragment {
                            text: "check generated files".to_owned(),
                            hook_run_id: "post_tool-7".to_owned(),
                        },
                        HookPromptFragment {
                            text: "run focused tests".to_owned(),
                            hook_run_id: "post_tool-8".to_owned(),
                        },
                    ],
                }),
            }],
            next_cursor: None,
        };
        let mapped = history_items(&history);
        assert!(matches!(
            mapped.as_slice(),
            [ChatItem { kind: ChatItemKind::Info(text) }]
                if text == "hook prompt: check generated files\nhook prompt: run focused tests"
        ));
    }

    #[test]
    fn typed_history_projects_view_image_as_tool_cell() {
        use crate::protocol::exec::ImageViewItem;

        let history = SessionItemListResult {
            session_id: "session-1".to_owned(),
            items: vec![SessionItem {
                item_id: "item_tool_63616c6c2d696d616765".to_owned(),
                session_id: "session-1".to_owned(),
                turn_id: Some("turn-1".to_owned()),
                seq: Some(2),
                status: SessionItemStatus::Completed,
                created_at: None,
                updated_at: None,
                revision: 3,
                payload: TurnItemDetails::ImageView(ImageViewItem {
                    path: "diagram.png".to_owned(),
                }),
            }],
            next_cursor: None,
        };
        let mapped = history_items(&history);
        assert!(matches!(
            mapped.as_slice(),
            [ChatItem {
                kind: ChatItemKind::Tool(tool)
            }] if tool.name == "view_image"
                && tool.status == ToolStatus::Ok
                && tool.summary == "viewed image"
                && tool.args == r#"{"path":"diagram.png"}"#
        ));
    }

    #[test]
    fn proposed_plan_renders_as_copyable_block() {
        let items = vec![ChatItem {
            kind: ChatItemKind::ProposedPlan("# Final plan\n- first\n".to_owned()),
        }];
        let (lines, _, blocks) = plain_transcript_lines(&items, false);
        assert_eq!(lines[0], "Proposed Plan:");
        assert_eq!(lines[1], "  # Final plan");
        assert_eq!(lines[2], "  - first");
        let block = blocks
            .iter()
            .find(|block| block.label == "Proposed plan")
            .expect("proposed plan copy block");
        assert_eq!(block.text, "# Final plan\n- first\n");
    }

    #[test]
    fn typed_history_projects_hosted_web_search_as_tool_cell() {
        use crate::protocol::exec::{WebSearchItem, WebSearchStatus};

        let history = SessionItemListResult {
            session_id: "session-1".to_owned(),
            items: vec![SessionItem {
                item_id: "item_web_search_77732d31".to_owned(),
                session_id: "session-1".to_owned(),
                turn_id: Some("turn-1".to_owned()),
                seq: Some(2),
                status: SessionItemStatus::Completed,
                created_at: None,
                updated_at: None,
                revision: 2,
                payload: TurnItemDetails::WebSearch(WebSearchItem {
                    query: "rust news".to_owned(),
                    status: WebSearchStatus::Completed,
                }),
            }],
            next_cursor: None,
        };
        let mapped = history_items(&history);
        assert!(matches!(
            mapped.as_slice(),
            [ChatItem {
                kind: ChatItemKind::Tool(tool)
            }] if tool.name == "web_search"
                && tool.args == "rust news"
                && tool.summary == "search completed"
                && tool.status == ToolStatus::Ok
        ));
    }

    #[test]
    fn typed_history_items_preserve_payload_details() {
        use crate::protocol::exec::{
            CommandExecutionItem, ContextCompactionItem, ErrorItem, FileChangeItem,
            FileUpdateChange, PatchApplyStatus, PatchChangeKind, PlanItemArg, ProposedPlanItem,
            StepStatus, ToolCallItem, UpdatePlanArgs, UserMessageItem,
        };

        let make = |item_id: &str, payload: TurnItemDetails| SessionItem {
            item_id: item_id.to_owned(),
            session_id: "session-1".to_owned(),
            turn_id: Some("turn-1".to_owned()),
            seq: Some(1),
            status: SessionItemStatus::Completed,
            created_at: None,
            updated_at: None,
            revision: 1,
            payload,
        };
        let history = SessionItemListResult {
            session_id: "session-1".to_owned(),
            items: vec![
                make(
                    "user",
                    TurnItemDetails::UserMessage(UserMessageItem {
                        text: "fix".to_owned(),
                        attachments: Vec::new(),
                    }),
                ),
                make(
                    "command",
                    TurnItemDetails::CommandExecution(CommandExecutionItem {
                        command: "echo hi".to_owned(),
                        aggregated_output: "hi\n".to_owned(),
                        exit_code: Some(0),
                        status: CommandExecutionStatus::Completed,
                    }),
                ),
                make(
                    "change",
                    TurnItemDetails::FileChange(FileChangeItem {
                        changes: vec![FileUpdateChange {
                            path: "a.txt".to_owned(),
                            kind: PatchChangeKind::Update,
                        }],
                        status: PatchApplyStatus::Completed,
                        diff: Some("--- a/a.txt\n+++ b/a.txt\n".to_owned()),
                    }),
                ),
                make(
                    "tool",
                    TurnItemDetails::ToolCall(ToolCallItem {
                        tool: "read_file".to_owned(),
                        arguments: None,
                        status: Some(ToolCallStatus::Completed),
                        output: Some("body".to_owned()),
                        summary: Some("read file".to_owned()),
                    }),
                ),
                make(
                    "error",
                    TurnItemDetails::Error(ErrorItem {
                        message: "failed".to_owned(),
                        severity: None,
                    }),
                ),
                make(
                    "compact",
                    TurnItemDetails::ContextCompaction(ContextCompactionItem {
                        trigger: "session.compact".to_owned(),
                        omitted_messages: 3,
                        estimated_tokens: 90,
                        summary_used: true,
                        summary: None,
                    }),
                ),
                make(
                    "plan",
                    TurnItemDetails::PlanUpdate(UpdatePlanArgs {
                        explanation: Some("Track work".to_owned()),
                        plan: vec![PlanItemArg {
                            step: "migrate".to_owned(),
                            status: StepStatus::InProgress,
                        }],
                    }),
                ),
                make(
                    "proposed-plan",
                    TurnItemDetails::Plan(ProposedPlanItem {
                        text: "# Final plan".to_owned(),
                    }),
                ),
            ],
            next_cursor: None,
        };

        let mapped = history_items(&history);
        assert_eq!(mapped.len(), 8);
        assert!(matches!(
            &mapped[1].kind,
            ChatItemKind::Tool(tool)
                if tool.name == "shell"
                    && tool.output == "hi\n"
                    && tool.summary == "exit 0"
                    && tool.status == ToolStatus::Ok
        ));
        assert!(matches!(
            &mapped[2].kind,
            ChatItemKind::Tool(tool)
                if tool.name == "file_change"
                    && tool.diff.as_deref() == Some("--- a/a.txt\n+++ b/a.txt\n")
                    && tool.output == "update a.txt"
        ));
        assert!(matches!(
            &mapped[3].kind,
            ChatItemKind::Tool(tool)
                if tool.name == "read_file" && tool.summary == "read file"
        ));
        assert!(matches!(&mapped[4].kind, ChatItemKind::Error(text) if text == "failed"));
        assert!(matches!(
            &mapped[5].kind,
            ChatItemKind::System(text) if text.contains("3 omitted") && text.contains("summary used")
        ));
        assert!(matches!(
            &mapped[6].kind,
            ChatItemKind::Plan(update)
                if update.explanation.as_deref() == Some("Track work")
                    && update.plan.len() == 1
                    && update.plan[0].status == StepStatus::InProgress
        ));
        assert!(matches!(
            &mapped[7].kind,
            ChatItemKind::ProposedPlan(text) if text == "# Final plan"
        ));
    }
}
