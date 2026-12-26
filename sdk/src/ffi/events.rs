use serde_json::{Value, json};
pub(super) const TOOL_OUTPUT_LIMIT: usize = 8 * 1024;

fn sanitize_text(text: &str) -> String {
    text.chars()
        .filter(|character| {
            matches!(*character, '\n' | '\r' | '\t')
                || (*character >= ' ' && *character != '\u{007f}')
        })
        .collect()
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(limit).collect();
    short.push_str("...");
    short
}

pub(super) fn redact_secrets(text: &str) -> String {
    let prefixes = [
        "api_key=",
        "api-key=",
        "api_key:",
        "api-key:",
        "token=",
        "token:",
        "secret=",
        "secret:",
        "password=",
        "password:",
    ];
    let mut redact_next = false;
    let mut output = Vec::new();
    for token in text.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if redact_next {
            redact_next = false;
            output.push("***".to_owned());
            continue;
        }
        if lower == "bearer" {
            redact_next = true;
            output.push(token.to_owned());
            continue;
        }
        if lower.starts_with("sk-") {
            output.push("sk-***".to_owned());
            continue;
        }
        if let Some(prefix) = prefixes.iter().find(|prefix| lower.starts_with(**prefix)) {
            let prefix_text: String = token.chars().take(prefix.len()).collect();
            output.push(format!("{prefix_text}***"));
            continue;
        }
        output.push(token.to_owned());
    }
    output.join(" ")
}

pub(super) fn normalize_event(value: &Value, verbose: bool) -> Value {
    if value.get("method").and_then(Value::as_str) == Some("connection.closed") {
        let detail = value
            .pointer("/params/reason")
            .and_then(Value::as_str)
            .unwrap_or("core connection closed");
        let detail = truncate_chars(&redact_secrets(detail), 500);
        let text = if detail.is_empty() {
            "core connection closed".to_owned()
        } else {
            format!("core connection closed: {detail}")
        };
        return json!({"kind": "connection_closed", "reason": text});
    }

    let params = value.get("params").cloned().unwrap_or(Value::Null);
    let session_id = params.get("session_id").cloned().unwrap_or(Value::Null);
    let seq = params.get("seq").and_then(Value::as_u64).unwrap_or(0);
    let envelope = params.get("event").cloned().unwrap_or(Value::Null);
    let event_type = envelope.get("type").and_then(Value::as_str).unwrap_or("");
    let data = envelope.get("data").cloned().unwrap_or(Value::Null);
    let text = |name: &str| {
        data.get(name)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let nullable_text = |name: &str| data.get(name).and_then(Value::as_str).map(str::to_owned);
    let raw = |name: &str| {
        data.get(name)
            .map(Value::to_string)
            .unwrap_or_else(|| "{}".to_owned())
    };
    let number = |name: &str| data.get(name).and_then(Value::as_i64).unwrap_or(0);
    let nullable_number = |name: &str| data.get(name).and_then(Value::as_i64);
    let nullable_float = |name: &str| data.get(name).and_then(Value::as_f64);

    let event = match event_type {
        "user.message" => json!({
            "kind": "UserMessage",
            "text": sanitize_text(&text("text")),
            "turn_id": nullable_text("turn_id"),
            "seq": seq
        }),
        "conversation.rewound" => json!({
            "kind": "ConversationRewound",
            "seq": seq,
            "rewind_from_seq": nullable_number("from_seq")
        }),
        "turn.started" => json!({
            "kind": "TurnStarted",
            "turn_id": text("turn_id"),
            "seq": seq
        }),
        "turn.delta" => json!({
            "kind": "AssistantDelta",
            "text": sanitize_text(&text("text")),
            "turn_id": nullable_text("turn_id"),
            "seq": seq
        }),
        "turn.reasoning" => json!({
            "kind": "ReasoningDelta",
            "text": sanitize_text(&text("text")),
            "turn_id": nullable_text("turn_id"),
            "seq": seq
        }),
        "tool.started" => json!({
            "kind": "ToolStarted",
            "name": text("name"),
            "args": sanitize_text(&raw("args")),
            "turn_id": nullable_text("turn_id"),
            "seq": seq,
            "call_id": nullable_text("call_id")
        }),
        "tool.output" => json!({
            "kind": "ToolOutput",
            "text": sanitize_text(&text("chunk")),
            "turn_id": nullable_text("turn_id"),
            "seq": seq,
            "call_id": nullable_text("call_id")
        }),
        "tool.approval.requested" => json!({
            "kind": "ApprovalRequested",
            "approval_id": text("approval_id"),
            "name": sanitize_text(&text("name")),
            "action": sanitize_text(&text("action")),
            "resource": sanitize_text(&text("resource")),
            "resources": data
                .get("resources")
                .and_then(Value::as_array)
                .map(|values| values.iter().filter_map(Value::as_str).map(sanitize_text).collect::<Vec<_>>())
                .unwrap_or_default(),
            "reason": sanitize_text(&text("reason")),
            "args": sanitize_text(&raw("args")),
            "proposed_execpolicy_amendment": data
                .get("proposed_execpolicy_amendment")
                .and_then(Value::as_array)
                .map(|tokens| tokens.iter().filter_map(Value::as_str).map(sanitize_text).collect::<Vec<_>>()),
            "call_id": nullable_text("call_id"),
            "turn_id": nullable_text("turn_id"),
            "seq": seq
        }),
        "tool.approval.resolved" => json!({
            "kind": "ApprovalResolved",
            "approval_id": nullable_text("approval_id"),
            "decision": text("decision"),
            "turn_id": nullable_text("turn_id"),
            "seq": seq,
            "call_id": nullable_text("call_id")
        }),
        "permissions.requested" => json!({
            "kind": "PermissionsRequested",
            "request_id": text("request_id"),
            "turn_id": nullable_text("turn_id"),
            "call_id": nullable_text("call_id"),
            "environment_id": nullable_text("environment_id"),
            "started_at_ms": number("started_at_ms"),
            "reason": data.get("reason").and_then(Value::as_str).map(sanitize_text),
            "permissions": data.get("permissions").cloned().unwrap_or_else(|| json!({})),
            "cwd": sanitize_text(&text("cwd")),
            "seq": seq
        }),
        "permissions.resolved" => json!({
            "kind": "PermissionsResolved",
            "request_id": text("request_id"),
            "turn_id": nullable_text("turn_id"),
            "call_id": nullable_text("call_id"),
            "permissions": data.get("permissions").cloned().unwrap_or_else(|| json!({})),
            "scope": text("scope"),
            "seq": seq
        }),
        "tool.completed" => json!({
            "kind": "ToolCompleted",
            "name": text("name"),
            "summary": sanitize_text(&text("summary")),
            "diff": data.get("diff").and_then(Value::as_str).map(sanitize_text),
            "ok": data.get("ok").and_then(Value::as_bool).unwrap_or(true),
            "turn_id": nullable_text("turn_id"),
            "seq": seq,
            "call_id": nullable_text("call_id"),
            "output": data.get("output").and_then(Value::as_str)
                .map(|output| sanitize_text(&truncate_chars(output, TOOL_OUTPUT_LIMIT)))
        }),
        "sandbox.violation" => json!({
            "kind": "SandboxViolation",
            "text": sanitize_text(&text("message")),
            "action": text("kind"),
            "resource": text("resource"),
            "turn_id": nullable_text("turn_id"),
            "seq": seq,
            "call_id": nullable_text("call_id")
        }),
        "audit.recorded" if verbose => json!({
            "kind": "AuditRecorded",
            "text": text("record_id"),
            "turn_id": nullable_text("turn_id"),
            "seq": seq
        }),
        "context.compacted" => json!({
            "kind": "ContextCompacted",
            "text": text("trigger"),
            "summary": text("summary"),
            "seq": seq
        }),
        "context.sources" => json!({
            "kind": "ContextSources",
            "turn_id": nullable_text("turn_id"),
            "sources": data.get("sources").cloned().unwrap_or_else(|| json!([])),
            "source_count": data
                .get("sources")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
            "used_tokens": number("used_tokens"),
            "remaining_tokens": number("remaining_tokens"),
            "seq": seq
        }),
        "context.window_reset" => json!({
            "kind": "ContextWindowReset",
            "turn_id": nullable_text("turn_id"),
            "window_messages_before": number("window_messages_before"),
            "window_messages_after": number("window_messages_after"),
            "preserved_messages": number("preserved_messages"),
            "context_start": number("context_start"),
            "seq": seq
        }),
        "turn.completed" => json!({
            "kind": "TurnCompleted",
            "text": text("text"),
            "status": text("status"),
            "turn_id": nullable_text("turn_id"),
            "input_tokens": number("input_tokens"),
            "output_tokens": number("output_tokens"),
            "cost_usd": nullable_float("cost_usd"),
            "seq": seq
        }),
        "turn.failed" => json!({
            "kind": "TurnFailed",
            "text": text("message"),
            "turn_id": nullable_text("turn_id"),
            "seq": seq
        }),
        _ => return json!({"kind": "ignored"}),
    };

    json!({
        "kind": "event",
        "session_id": session_id,
        "seq": seq,
        "event": event
    })
}
