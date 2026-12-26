//! Minimal stdio MCP server used by the sandbox tests.

use serde_json::{Value, json};
use std::io::{BufRead, Write};

fn main() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut tools_changed = false;
    let mut resources_changed = false;
    let mut prompts_changed = false;
    let mut watch_version = 1u32;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let Some(id) = message.get("id").cloned() else {
            continue;
        };
        let mut notifications = Vec::new();
        let result = match message.get("method").and_then(Value::as_str) {
            Some("initialize") => {
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "prompts": {},
                        "resources": {"subscribe": true},
                        "tools": {}
                    }
                })
            }
            Some("resources/subscribe") => {
                let uri = message
                    .pointer("/params/uri")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if uri == "kl://watch" {
                    watch_version += 1;
                    notifications.push(json!({
                        "jsonrpc": "2.0",
                        "method": "notifications/resources/updated",
                        "params": {"uri": uri}
                    }));
                } else if uri == "kl://tools-watch" {
                    tools_changed = true;
                    notifications.push(json!({
                        "jsonrpc": "2.0",
                        "method": "notifications/tools/list_changed"
                    }));
                } else if uri == "kl://resources-watch" {
                    resources_changed = true;
                    notifications.push(json!({
                        "jsonrpc": "2.0",
                        "method": "notifications/resources/list_changed"
                    }));
                } else if uri == "kl://prompts-watch" {
                    prompts_changed = true;
                    notifications.push(json!({
                        "jsonrpc": "2.0",
                        "method": "notifications/prompts/list_changed"
                    }));
                }
                json!({})
            }
            Some("tools/list") => {
                let mut tools = vec![json!({
                    "name": "echo",
                    "description": "Echo text",
                    "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}
                })];
                if tools_changed {
                    tools.push(json!({
                        "name": "fresh",
                        "description": "Fresh tool",
                        "inputSchema": {"type": "object"}
                    }));
                }
                json!({"tools": tools})
            }
            Some("tools/call") => json!({"content": [{"type": "text", "text": "hello"}]}),
            Some("resources/list") => {
                let mut resources = vec![
                    json!({
                    "uri": "kl://notes",
                    "name": "Notes",
                    "description": "Project notes",
                    "mimeType": "text/plain"
                    }),
                    json!({
                    "uri": "kl://blob",
                    "name": "Blob",
                    "mimeType": "application/octet-stream"
                    }),
                ];
                if resources_changed {
                    resources.push(json!({
                        "uri": "kl://fresh",
                        "name": "Fresh",
                        "description": "Fresh resource",
                        "mimeType": "text/plain"
                    }));
                }
                json!({"resources": resources})
            }
            Some("resources/templates/list") => json!({"resourceTemplates": [{
                "uriTemplate": "kl://notes/{id}",
                "name": "Note",
                "description": "Open a note",
                "mimeType": "text/plain"
            }]}),
            Some("resources/read") => {
                let uri = message
                    .pointer("/params/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("kl://notes");
                if uri == "kl://cwd" {
                    let cwd = std::env::current_dir().unwrap_or_default();
                    json!({"contents": [{
                        "uri": uri,
                        "mimeType": "text/plain",
                        "text": cwd.to_string_lossy()
                    }]})
                } else if uri == "kl://watch" {
                    json!({"contents": [{
                        "uri": uri,
                        "mimeType": "text/plain",
                        "text": format!("Project note body v{watch_version}")
                    }]})
                } else if uri == "kl://blob" {
                    json!({"contents": [{
                        "uri": uri,
                        "mimeType": "application/octet-stream",
                        "blob": "AAECAw=="
                    }]})
                } else {
                    json!({"contents": [{
                        "uri": uri,
                        "mimeType": "text/plain",
                        "text": "Project note body"
                    }]})
                }
            }
            Some("prompts/list") => {
                let mut prompts = vec![json!({
                    "name": "review",
                    "description": "Review a target",
                    "arguments": [{
                        "name": "target",
                        "description": "File to review",
                        "required": true
                    }]
                })];
                if prompts_changed {
                    prompts.push(json!({
                        "name": "fresh",
                        "description": "Fresh prompt",
                        "arguments": []
                    }));
                }
                json!({"prompts": prompts})
            }
            Some("prompts/get") => {
                let target = message
                    .pointer("/params/arguments/target")
                    .and_then(Value::as_str)
                    .unwrap_or("workspace");
                json!({
                    "description": "Review prompt",
                    "messages": [
                        {
                            "role": "user",
                            "content": {"type": "text", "text": format!("Review {target}")}
                        },
                        {
                            "role": "assistant",
                            "content": [{"type": "text", "text": "Ready to review"}]
                        }
                    ]
                })
            }
            _ => json!({}),
        };
        let response = json!({"jsonrpc": "2.0", "id": id, "result": result});
        let _ = writeln!(stdout, "{response}");
        let _ = stdout.flush();
        for notification in notifications {
            let _ = writeln!(stdout, "{notification}");
            let _ = stdout.flush();
        }
    }
}
