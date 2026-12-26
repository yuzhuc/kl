use super::events::{TOOL_OUTPUT_LIMIT, normalize_event, redact_secrets};
use serde_json::json;
#[test]
fn redact_secrets_masks_common_credentials() {
    let redacted = redact_secrets("token=secret api_key:abc sk-1234567890 bearer xyz");
    assert_eq!(redacted, "token=*** api_key:*** sk-*** bearer ***");
}

#[test]
fn normalize_tool_completed_bounds_output() {
    let output = "x".repeat(TOOL_OUTPUT_LIMIT + 10);
    let value = json!({
        "method": "event",
        "params": {
            "session_id": "s1",
            "seq": 7,
            "event": {
                "type": "tool.completed",
                "data": {"name": "shell", "summary": "ok", "output": output}
            }
        }
    });
    let normalized = normalize_event(&value, false);
    let text = normalized["event"]["output"]
        .as_str()
        .expect("bounded output");
    assert_eq!(text.chars().count(), TOOL_OUTPUT_LIMIT + 3);
    assert!(text.ends_with("..."));
    assert_eq!(normalized["event"]["seq"], 7);
}

#[test]
fn normalize_connection_closed_strips_control_characters_and_redacts() {
    let value = json!({
        "method": "connection.closed",
        "params": {"reason": "token=topsecret\u{1b}[31m boom"}
    });
    let normalized = normalize_event(&value, false);
    let reason = normalized["reason"].as_str().expect("reason");
    assert!(reason.contains("token=***"));
    assert!(!reason.contains("topsecret"));
    assert!(!reason.contains('\u{1b}'));
}

#[test]
fn normalize_context_events_preserves_source_and_reset_counts() {
    let sources = normalize_event(
        &json!({
            "method": "event",
            "params": {
                "session_id": "s1",
                "seq": 8,
                "event": {
                    "type": "context.sources",
                    "data": {
                        "turn_id": "turn-1",
                        "sources": [{"kind": "memory", "label": "notes.md", "bytes": 12}],
                        "used_tokens": 40,
                        "remaining_tokens": 500
                    }
                }
            }
        }),
        false,
    );
    assert_eq!(sources["event"]["kind"], "ContextSources");
    assert_eq!(sources["event"]["source_count"], 1);
    assert_eq!(sources["event"]["remaining_tokens"], 500);

    let reset = normalize_event(
        &json!({
            "method": "event",
            "params": {
                "session_id": "s1",
                "seq": 9,
                "event": {
                    "type": "context.window_reset",
                    "data": {
                        "window_messages_before": 4,
                        "window_messages_after": 0,
                        "preserved_messages": 4,
                        "context_start": 4
                    }
                }
            }
        }),
        false,
    );
    assert_eq!(reset["event"]["kind"], "ContextWindowReset");
    assert_eq!(reset["event"]["preserved_messages"], 4);
}

#[test]
fn normalize_approval_requested_preserves_execpolicy_prefix() {
    let value = normalize_event(
        &json!({
            "method": "event",
            "params": {
                "session_id": "s1",
                "seq": 10,
                "event": {
                    "type": "tool.approval.requested",
                    "data": {
                        "turn_id": "turn-1",
                        "call_id": "call-1",
                        "approval_id": "approval-1",
                        "name": "shell",
                        "action": "shell",
                        "resource": "cargo test --all",
                        "resources": ["cargo test --all", "src/lib.rs"],
                        "reason": "requires approval",
                        "args": {"command": "cargo test --all"},
                        "proposed_execpolicy_amendment": ["cargo", "test"]
                    }
                }
            }
        }),
        false,
    );
    assert_eq!(value["event"]["kind"], "ApprovalRequested");
    assert_eq!(
        value["event"]["proposed_execpolicy_amendment"],
        json!(["cargo", "test"])
    );
    assert_eq!(
        value["event"]["resources"],
        json!(["cargo test --all", "src/lib.rs"])
    );
}

#[test]
fn normalize_permission_events_preserves_profile_and_scope() {
    let requested = normalize_event(
        &json!({
            "method": "event",
            "params": {
                "session_id": "s1",
                "seq": 11,
                "event": {
                    "type": "permissions.requested",
                    "data": {
                        "request_id": "permission-1",
                        "turn_id": "turn-1",
                        "call_id": "call-1",
                        "environment_id": "local",
                        "started_at_ms": 42,
                        "reason": "write output",
                        "permissions": {"file_system": {"write": ["out"]}},
                        "cwd": "D:/workspace"
                    }
                }
            }
        }),
        false,
    );
    assert_eq!(requested["event"]["kind"], "PermissionsRequested");
    assert_eq!(requested["event"]["request_id"], "permission-1");
    assert_eq!(
        requested["event"]["permissions"],
        json!({"file_system": {"write": ["out"]}})
    );

    let resolved = normalize_event(
        &json!({
            "method": "event",
            "params": {
                "session_id": "s1",
                "seq": 12,
                "event": {
                    "type": "permissions.resolved",
                    "data": {
                        "request_id": "permission-1",
                        "turn_id": "turn-1",
                        "call_id": "call-1",
                        "permissions": {"network": {"enabled": true}},
                        "scope": "session"
                    }
                }
            }
        }),
        false,
    );
    assert_eq!(resolved["event"]["kind"], "PermissionsResolved");
    assert_eq!(resolved["event"]["scope"], "session");
    assert_eq!(resolved["event"]["permissions"]["network"]["enabled"], true);
}

#[test]
fn parse_session_options_reads_prompt_cache_key_policy() {
    use super::options::parse_session_options;
    use crate::protocol::PromptCacheKeyPolicy;
    use std::ffi::CString;

    let value = CString::new(
        json!({"workspace": ".", "prompt_cache_key": {"custom": "shared-prefix"}}).to_string(),
    )
    .unwrap();
    let options = parse_session_options(value.as_ptr()).ok().unwrap();
    assert_eq!(
        options.prompt_cache_key,
        Some(PromptCacheKeyPolicy::Custom("shared-prefix".to_owned()))
    );

    let invalid = CString::new(json!({"prompt_cache_key": {"custom": 1}}).to_string()).unwrap();
    assert!(parse_session_options(invalid.as_ptr()).is_err());
}
