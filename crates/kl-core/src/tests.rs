use super::*;
use crate::history::history_message_text;
use kl_policy::Action;
use kl_protocol::{
    FileSystemAccessMode, FileSystemPath, FileSystemPermissions, FileSystemSandboxEntry,
};
use std::io::Cursor;
use std::sync::Barrier;

#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct BlockingApprovalProvider {
    first: Arc<Barrier>,
    release_first: Arc<Barrier>,
    second: Arc<Barrier>,
    release_second: Arc<Barrier>,
    calls: AtomicUsize,
}

impl Provider for BlockingApprovalProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            self.first.wait();
            self.release_first.wait();
            Ok(ChatOutcome {
                text: String::new(),
                tool_calls: vec![kl_provider::ToolCall {
                    id: "call-1".to_owned(),
                    name: "write_file".to_owned(),
                    arguments: r#"{"path":"out.txt","content":"approved"}"#.to_owned(),
                }],
                finish_reason: FinishReason::ToolCalls,
                usage: Usage::default(),
            })
        } else {
            self.second.wait();
            self.release_second.wait();
            Ok(ChatOutcome {
                text: "done".to_owned(),
                tool_calls: Vec::new(),
                finish_reason: FinishReason::Stop,
                usage: Usage::default(),
            })
        }
    }
}

fn serve(input: &str, config: Option<PathBuf>, home: PathBuf) -> Vec<Value> {
    let buffer = Buffer::default();
    run_with_io_args(
        Cursor::new(input),
        Emitter::new(Box::new(buffer.clone())),
        config,
        Some(home),
    )
    .unwrap();
    let bytes = buffer.0.lock().unwrap().clone();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn event_hub_projects_live_items_and_hydrates_after_restart() {
    let temp = tempfile::tempdir().unwrap();
    let store = Arc::new(SessionStore::new(temp.path()).unwrap());
    let session = store
        .create("D:/workspace", "scripted", "scripted", "high")
        .unwrap();
    let session_id = session.meta.id;

    let first = Buffer::default();
    {
        let hub = EventHub::new(Emitter::new(Box::new(first.clone())), store.clone());
        hub.emit(
            &session_id,
            CoreEvent::UserMessage {
                turn_id: "turn-1".to_owned(),
                text: "hello".to_owned(),
                attachments: Vec::new(),
            },
        )
        .unwrap();
        hub.emit(
            &session_id,
            CoreEvent::TurnStarted {
                turn_id: "turn-1".to_owned(),
            },
        )
        .unwrap();
        hub.emit(
            &session_id,
            CoreEvent::ToolStarted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                args: json!({"command": "echo hi"}),
            },
        )
        .unwrap();
    }
    let first_lines = output_lines(&first);
    let user = first_lines
        .iter()
        .find(|value| value["params"]["event"]["type"] == "user.message")
        .unwrap();
    assert_eq!(user["params"]["items"][0]["type"], "item.completed");
    assert_eq!(user["params"]["items"][0]["item"]["type"], "user_message");
    let tool_started = first_lines
        .iter()
        .find(|value| value["params"]["event"]["type"] == "tool.started")
        .unwrap();
    assert_eq!(tool_started["params"]["items"][0]["type"], "item.started");
    let tool_id = tool_started["params"]["items"][0]["item"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let stored = store
        .read_events(&session_id)
        .unwrap()
        .into_iter()
        .map(|event| StoredSessionEvent {
            seq: event.seq,
            at: event.at,
            event: event.event,
        })
        .collect::<Vec<_>>();
    let history_items = build_session_items(&session_id, &[], &stored);
    assert!(history_items.iter().any(|item| item.item_id == tool_id));

    let second = Buffer::default();
    {
        let hub = EventHub::new(Emitter::new(Box::new(second.clone())), store.clone());
        hub.register(&session_id, 3);
        hub.emit(
            &session_id,
            CoreEvent::ToolOutput {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                stream: "stdout".to_owned(),
                chunk: "hi\n".to_owned(),
            },
        )
        .unwrap();
    }
    let tool_updated = output_lines(&second)
        .into_iter()
        .find(|value| value["params"]["event"]["type"] == "tool.output")
        .unwrap();
    assert_eq!(tool_updated["params"]["items"][0]["type"], "item.updated");
    assert_eq!(tool_updated["params"]["items"][0]["item"]["id"], tool_id);

    let third = Buffer::default();
    {
        let hub = EventHub::new(Emitter::new(Box::new(third.clone())), store.clone());
        hub.register(&session_id, 4);
        hub.emit(
            &session_id,
            CoreEvent::ToolCompleted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                ok: true,
                summary: "exit 0".to_owned(),
                output: Some("hi\n".to_owned()),
                diff: Some("--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1 @@\n+hi\n".to_owned()),
            },
        )
        .unwrap();
    }
    let completed = output_lines(&third)
        .into_iter()
        .find(|value| value["params"]["event"]["type"] == "tool.completed")
        .unwrap();
    assert_eq!(completed["params"]["items"][0]["type"], "item.completed");
    assert_eq!(completed["params"]["items"][0]["item"]["id"], tool_id);
    assert_eq!(
        completed["params"]["items"][1]["item"]["type"],
        "file_change"
    );
}

#[test]
fn approval_broker_timeout_and_cancel_deny() {
    let broker = ApprovalBroker::new(Duration::from_millis(20));
    let receiver = broker.register("timeout");
    let started = Instant::now();
    assert_eq!(
        broker.wait_registered("timeout", receiver, &AtomicBool::new(false)),
        ApprovalDecision::Deny
    );
    assert!(started.elapsed() >= Duration::from_millis(15));

    let receiver = broker.register("cancel");
    assert_eq!(
        broker.wait_registered("cancel", receiver, &AtomicBool::new(true)),
        ApprovalDecision::Deny
    );
}

#[test]
fn permission_broker_times_out_checks_session_and_cancels_by_turn() {
    let broker = PermissionBroker::new(Duration::from_millis(20));
    let receiver = broker.register("timeout", "session-1");
    let response = broker.wait_registered("timeout", receiver, &Arc::new(AtomicBool::new(false)));
    assert!(response.permissions.is_empty());
    assert_eq!(response.scope, PermissionGrantScope::Turn);

    let receiver = broker.register("pending", "session-1");
    let profile = RequestPermissionProfile {
        network: None,
        file_system: Some(FileSystemPermissions {
            entries: vec![FileSystemSandboxEntry {
                path: FileSystemPath::Path {
                    path: "out".to_owned(),
                },
                access: FileSystemAccessMode::Write,
                missing_path_behavior: None,
            }],
            glob_scan_max_depth: None,
        }),
    };
    let response = PermissionResponse {
        permissions: profile.clone(),
        scope: PermissionGrantScope::Session,
        strict_auto_review: false,
    };
    assert!(!broker.resolve("session-2", "pending", response.clone()));
    assert!(broker.resolve("session-1", "pending", response));
    let response = broker.wait_registered("pending", receiver, &Arc::new(AtomicBool::new(false)));
    assert_eq!(response.permissions, profile);
    assert_eq!(response.scope, PermissionGrantScope::Session);

    let receiver = broker.register("turn-1:call-1:permissions", "session-1");
    broker.cancel_turn("turn-1");
    let response = broker.wait_registered(
        "turn-1:call-1:permissions",
        receiver,
        &Arc::new(AtomicBool::new(false)),
    );
    assert!(response.permissions.is_empty());
}

#[test]
fn approval_rule_key_covers_exact_resource_set() {
    let request = |resource: &str, resources: Vec<&str>| ApprovalRequest {
        approval_id: "approval".to_owned(),
        turn_id: "turn".to_owned(),
        call_id: "call".to_owned(),
        tool: "apply_patch".to_owned(),
        action: "edit".to_owned(),
        resource: resource.to_owned(),
        resources: resources.into_iter().map(str::to_owned).collect(),
        args: serde_json::Value::Null,
        reason: "approval".to_owned(),
        remember: true,
        proposed_execpolicy_amendment: None,
    };
    let single = CoreApprovalGate::rule_key(&request("a", vec!["a"]));
    let pair = CoreApprovalGate::rule_key(&request("a", vec!["a", "b"]));
    let reversed = CoreApprovalGate::rule_key(&request("a", vec!["b", "a"]));
    let other = CoreApprovalGate::rule_key(&request("a", vec!["a", "c"]));
    let legacy = CoreApprovalGate::rule_key(&request("a", Vec::new()));
    assert_eq!(single, "apply_patch:a");
    assert_eq!(legacy, single);
    assert_eq!(pair, reversed);
    assert_ne!(pair, single);
    assert_ne!(pair, other);
}

#[test]
fn handshake_then_ping() {
    let home = tempfile::tempdir().unwrap();
    let output = serve(
        r#"{"jsonrpc":"2.0","id":1,"method":"kl.handshake","params":{"client_name":"test","client_version":"0.1.0","protocol_versions":[1]}}
{"jsonrpc":"2.0","id":2,"method":"kl.ping","params":{"nonce":"abc"}}
"#,
        None,
        home.path().to_path_buf(),
    );
    assert_eq!(output.len(), 2);
    assert_eq!(output[0]["result"]["protocol_version"], 1);
    assert_eq!(output[0]["result"]["server_name"], "kl-core");
    assert_eq!(output[1]["result"]["pong"], true);
    assert_eq!(output[1]["result"]["nonce"], "abc");
}

#[test]
fn rejects_incompatible_version() {
    let home = tempfile::tempdir().unwrap();
    let output = serve(
        r#"{"jsonrpc":"2.0","id":1,"method":"kl.handshake","params":{"client_name":"test","client_version":"0.1.0","protocol_versions":[9]}}
"#,
        None,
        home.path().to_path_buf(),
    );
    assert_eq!(output.len(), 1);
    assert_eq!(output[0]["error"]["code"], error_codes::VERSION_MISMATCH);
    assert_eq!(output[0]["error"]["data"]["server_max"], 1);
}

#[test]
fn requires_handshake_for_sessions() {
    let home = tempfile::tempdir().unwrap();
    let output = serve(
        r#"{"jsonrpc":"2.0","id":1,"method":"session.list","params":{}}
"#,
        None,
        home.path().to_path_buf(),
    );
    assert_eq!(output[0]["error"]["code"], error_codes::NOT_INITIALIZED);
}

#[test]
fn routes_three_native_protocols_and_redacts_keys() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("providers")).unwrap();
    std::fs::write(
        temp.path().join("providers/opencode.toml"),
        r#"
api_key = "super-secret-key"
[protocols]
openai-chat = "https://gateway.example/v1/chat/completions"
anthropic = "https://gateway.example/v1/messages"
openai-responses = "https://gateway.example/v1/responses"
[[models]]
id = "gpt-5-chat"
protocol = "openai-chat"
context_window = 128000
compact_threshold = 0.8
max_output_tokens = 4096
[[models]]
id = "claude-native"
protocol = "anthropic"
context_window = 200000
compact_threshold = 0.75
max_output_tokens = 8192
[[models]]
id = "gpt-5-responses"
protocol = "openai-responses"
context_window = 256000
compact_threshold = 0.9
max_output_tokens = 16384
url = "https://gateway.example/custom/responses"
"#,
    )
    .unwrap();
    std::fs::write(
        temp.path().join("kl.toml"),
        r#"
[agent]
provider = "opencode"
model = "gpt-5-responses"
[providers.opencode]
enabled = true
path = "providers/opencode.toml"
"#,
    )
    .unwrap();
    let workspace = temp.path().to_string_lossy().replace('\\', "\\\\");
    let input = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"kl.handshake\",\"params\":{{\"client_name\":\"test\",\"client_version\":\"0.1.0\",\"protocol_versions\":[1]}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"provider.list\",\"params\":{{}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session.create\",\"params\":{{\"workspace\":\"{workspace}\",\"provider\":\"opencode\",\"model\":\"gpt-5-responses\"}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"config.get\",\"params\":{{}}}}\n"
    );
    let output = serve(
        &input,
        Some(temp.path().join("kl.toml")),
        temp.path().join(".kl"),
    );
    let providers = &output.iter().find(|value| value["id"] == 2).unwrap()["result"];
    let models = providers["models"].as_array().unwrap();
    assert_eq!(models.len(), 3);
    assert_eq!(providers["active_provider"], "opencode");
    assert_eq!(providers["active_model"], "gpt-5-responses");
    let model = |id: &str| models.iter().find(|model| model["model"] == id).unwrap();
    assert_eq!(model("gpt-5-chat")["protocol"], "openai-chat");
    assert_eq!(model("claude-native")["protocol"], "anthropic");
    assert_eq!(model("gpt-5-responses")["protocol"], "openai-responses");
    assert_eq!(model("gpt-5-responses")["context_window"], 256000);
    let threshold = model("gpt-5-responses")["compact_threshold"]
        .as_f64()
        .unwrap();
    assert!((threshold - 0.9).abs() < 1e-6);
    assert_eq!(model("gpt-5-responses")["max_output_tokens"], 16384);
    assert_eq!(
        model("gpt-5-responses")["url"],
        "https://gateway.example/custom/responses"
    );
    assert_eq!(
        model("gpt-5-chat")["capabilities"],
        json!([
            "tools",
            "parallel_tools",
            "vision",
            "prompt_cache",
            "structured_output",
            "reasoning_effort",
            "output_verbosity"
        ])
    );
    assert_eq!(
        model("claude-native")["capabilities"],
        json!(["tools", "parallel_tools", "vision"])
    );
    assert_eq!(
        model("gpt-5-responses")["capabilities"],
        json!([
            "tools",
            "parallel_tools",
            "vision",
            "prompt_cache",
            "structured_output",
            "reasoning_effort",
            "reasoning_summary",
            "output_verbosity",
            "search_tool"
        ])
    );

    let create = output.iter().find(|value| value["id"] == 3).unwrap();
    assert_eq!(create["result"]["provider"], "opencode");
    assert_eq!(create["result"]["model"], "gpt-5-responses");

    let config = output.iter().find(|value| value["id"] == 4).unwrap();
    assert!(!config.to_string().contains("super-secret-key"));
    assert!(config.to_string().contains("configured"));
}

#[test]
fn disabled_provider_has_no_models_and_selection_fails() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join("kl.toml"),
        r#"
[agent]
provider = "opencode"
model = "gpt-5-chat"
[providers.opencode]
enabled = false
path = "providers/missing.toml"
"#,
    )
    .unwrap();
    let workspace = temp.path().to_string_lossy().replace('\\', "\\\\");
    let input = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"kl.handshake\",\"params\":{{\"client_name\":\"test\",\"client_version\":\"0.1.0\",\"protocol_versions\":[1]}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"provider.list\",\"params\":{{}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session.create\",\"params\":{{\"workspace\":\"{workspace}\",\"provider\":\"opencode\"}}}}\n"
    );
    let output = serve(
        &input,
        Some(temp.path().join("kl.toml")),
        temp.path().join(".kl"),
    );
    let providers = output.iter().find(|value| value["id"] == 2).unwrap();
    assert_eq!(providers["result"]["models"].as_array().unwrap().len(), 0);
    let create = output.iter().find(|value| value["id"] == 3).unwrap();
    assert_eq!(create["error"]["code"], error_codes::PROVIDER_UNAVAILABLE);
    assert!(
        create["error"]["message"]
            .as_str()
            .unwrap()
            .contains("disabled")
    );
}

#[test]
fn provider_model_upsert_registers_and_persists_discovered_model() {
    let temp = tempfile::tempdir().unwrap();
    let config_path = temp.path().join("kl.toml");
    let home_path = temp.path().join("home");
    let input = r#"{"jsonrpc":"2.0","id":1,"method":"kl.handshake","params":{"client_name":"test","client_version":"0.1.0","protocol_versions":[1]}}
{"jsonrpc":"2.0","id":2,"method":"provider.upsert","params":{"id":"local","protocols":{"openai-responses":"https://gateway.example/custom/responses"},"models":[{"id":"old-model","protocol":"openai-responses","context_window":1000,"compact_threshold":0.8,"max_output_tokens":100,"enabled":true}],"enabled":true}}
{"jsonrpc":"2.0","id":3,"method":"provider.model.upsert","params":{"provider":"local","model":{"id":"new-model","protocol":"openai-responses","context_window":128000,"compact_threshold":0.8,"max_output_tokens":8192,"enabled":true}}}
{"jsonrpc":"2.0","id":4,"method":"provider.list","params":{}}
{"jsonrpc":"2.0","id":5,"method":"config.set_default_model","params":{"provider":"local","model":"new-model"}}
"#;
    let first = serve(input, Some(config_path.clone()), home_path.clone());
    assert!(
        first.iter().all(|value| value.get("error").is_none()),
        "{first:?}"
    );
    let listed = first.iter().find(|value| value["id"] == 4).unwrap();
    let models = listed["result"]["models"].as_array().unwrap();
    assert_eq!(models.len(), 2, "{listed:?}");
    assert!(models.iter().any(|model| model["model"] == "new-model"));

    let provider_text = std::fs::read_to_string(temp.path().join("providers/local.toml")).unwrap();
    assert!(provider_text.contains("old-model"));
    assert!(provider_text.contains("new-model"));
    assert!(
        std::fs::read_to_string(&config_path)
            .unwrap()
            .contains(r#"model = "new-model""#)
    );

    let second = serve(
        r#"{"jsonrpc":"2.0","id":1,"method":"kl.handshake","params":{"client_name":"test","client_version":"0.1.0","protocol_versions":[1]}}
{"jsonrpc":"2.0","id":2,"method":"provider.list","params":{}}
"#,
        Some(config_path),
        home_path,
    );
    let listed = second.iter().find(|value| value["id"] == 2).unwrap();
    let models = listed["result"]["models"].as_array().unwrap();
    assert_eq!(models.len(), 2);
    assert!(models.iter().any(|model| model["model"] == "new-model"));
}

#[test]
fn provider_upsert_and_key_survive_core_restart() {
    let temp = tempfile::tempdir().unwrap();
    let config_path = temp.path().join("kl.toml");
    let home_path = temp.path().join("home");
    let input = r#"{"jsonrpc":"2.0","id":1,"method":"kl.handshake","params":{"client_name":"test","client_version":"0.1.0","protocol_versions":[1]}}
{"jsonrpc":"2.0","id":2,"method":"provider.upsert","params":{"id":"local","protocols":{"openai-responses":"https://gateway.example/custom/responses?tenant=kl"},"models":[{"id":"gpt-5-responses","name":"Local GPT","protocol":"openai-responses","context_window":1000,"compact_threshold":0.8,"max_output_tokens":100}],"enabled":true}}
{"jsonrpc":"2.0","id":3,"method":"provider.set_api_key","params":{"id":"local","key":"super-secret"}}
{"jsonrpc":"2.0","id":4,"method":"config.set_default_model","params":{"provider":"local","model":"gpt-5-responses"}}
"#;
    let first = serve(input, Some(config_path.clone()), home_path.clone());
    assert!(
        first.iter().all(|value| value.get("error").is_none()),
        "{first:?}"
    );

    let second = serve(
        r#"{"jsonrpc":"2.0","id":1,"method":"kl.handshake","params":{"client_name":"test","client_version":"0.1.0","protocol_versions":[1]}}
{"jsonrpc":"2.0","id":2,"method":"provider.list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"config.get","params":{}}
"#,
        Some(config_path),
        home_path.clone(),
    );
    let providers = second.iter().find(|value| value["id"] == 2).unwrap();
    let models = providers["result"]["models"].as_array().unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0]["provider"], "local");
    assert_eq!(models[0]["model"], "gpt-5-responses");
    assert_eq!(models[0]["name"], "Local GPT");
    assert_eq!(models[0]["protocol"], "openai-responses");
    assert_eq!(models[0]["enabled"], true);
    assert_eq!(models[0]["key_configured"], true);
    assert_eq!(
        models[0]["url"],
        "https://gateway.example/custom/responses?tenant=kl"
    );
    let config = second.iter().find(|value| value["id"] == 3).unwrap();
    assert!(!config.to_string().contains("super-secret"));
    assert_eq!(
        std::fs::read_to_string(home_path.join("credentials/local.key")).unwrap(),
        "super-secret"
    );
    assert!(
        !std::fs::read_to_string(temp.path().join("providers/local.toml"))
            .unwrap()
            .contains("super-secret")
    );
}
#[test]
fn creates_scripted_session_and_lists_it() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("script.json"), r#"[{"text":"hello"}]"#).unwrap();
    std::fs::write(
        temp.path().join("kl.toml"),
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
"#,
    )
    .unwrap();
    let workspace = temp.path().to_string_lossy().replace('\\', "\\\\");
    let input = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"kl.handshake\",\"params\":{{\"client_name\":\"test\",\"client_version\":\"0.1.0\",\"protocol_versions\":[1]}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"session.create\",\"params\":{{\"workspace\":\"{workspace}\"}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session.list\",\"params\":{{}}}}\n"
    );
    let output = serve(
        &input,
        Some(temp.path().join("kl.toml")),
        temp.path().join(".kl"),
    );
    let create = output
        .iter()
        .find(|value| value["id"] == 2)
        .expect("session.create response");
    let list = output
        .iter()
        .find(|value| value["id"] == 3)
        .expect("session.list response");
    assert_eq!(create["result"]["provider"], "scripted", "{create}");
    assert!(create["result"]["session_id"].as_str().is_some());
    assert_eq!(list["result"]["sessions"].as_array().unwrap().len(), 1);
}

#[test]
fn turn_state_tracks_working_approval_and_completion() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;

    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    let first = Arc::new(Barrier::new(2));
    let release_first = Arc::new(Barrier::new(2));
    let second = Arc::new(Barrier::new(2));
    let release_second = Arc::new(Barrier::new(2));
    core.router.register(
        metadata,
        Arc::new(BlockingApprovalProvider {
            first: first.clone(),
            release_first: release_first.clone(),
            second: second.clone(),
            release_second: release_second.clone(),
            calls: AtomicUsize::new(0),
        }),
    );

    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    assert_eq!(created["turn_state"], TURN_STATE_IDLE);
    let listed = core.session_list(Value::Null).unwrap();
    assert_eq!(listed["sessions"][0]["turn_state"], TURN_STATE_IDLE);

    core.turn_start(json!({"session_id": session_id, "prompt": "write a file"}))
        .unwrap();
    first.wait();
    assert_eq!(
        session_turn_state(&core, &session_id).as_deref(),
        Some(TURN_STATE_WORKING)
    );
    release_first.wait();

    wait_for_session_turn_state(&core, &session_id, TURN_STATE_WAITING_APPROVAL);
    let approval_id = wait_for_approval_id(&buffer);
    let response = core
        .approval_respond(json!({
            "session_id": session_id,
            "approval_id": approval_id,
            "decision": "allow"
        }))
        .unwrap();
    assert_eq!(response["accepted"], true);

    wait_for_session_turn_state(&core, &session_id, TURN_STATE_WORKING);
    second.wait();
    assert_eq!(
        session_turn_state(&core, &session_id).as_deref(),
        Some(TURN_STATE_WORKING)
    );
    release_second.wait();

    wait_for_threads(&mut core);
    assert_eq!(
        session_turn_state(&core, &session_id).as_deref(),
        Some(TURN_STATE_IDLE)
    );
    let listed = core.session_list(Value::Null).unwrap();
    assert_eq!(listed["sessions"][0]["turn_state"], TURN_STATE_IDLE);
}

#[test]
fn prefix_approval_persists_and_skips_future_approval() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(
        temp.path().join("script.json"),
        r#"[
            {"tool_calls":[{"name":"shell","arguments":{"command":"echo prefix-ok"}}]},
            {"text":"done"},
            {"tool_calls":[{"name":"shell","arguments":{"command":"echo prefix-ok again"}}]},
            {"text":"second done"}
        ]"#,
    )
    .unwrap();
    let config = temp.path().join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
max_iterations = 2
[sandbox]
mode = "policy"
"#,
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({"session_id": session_id, "prompt": "run echo"}))
        .unwrap();
    wait_for_session_turn_state(&core, &session_id, TURN_STATE_WAITING_APPROVAL);
    let approval_id = wait_for_approval_id(&buffer);
    let request = output_lines(&buffer)
        .into_iter()
        .find(|value| value["params"]["event"]["type"] == "tool.approval.requested")
        .expect("approval request");
    assert_eq!(
        request["params"]["event"]["data"]["proposed_execpolicy_amendment"],
        json!(["echo", "prefix-ok"])
    );
    core.approval_respond(json!({
        "session_id": session_id,
        "approval_id": approval_id,
        "decision": "allow_prefix"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    let rules = home.path().join("rules").join("default.rules");
    let saved = std::fs::read_to_string(&rules).unwrap();
    assert!(
        saved.contains(r#"pattern = ["echo", "prefix-ok"]"#),
        "{saved}"
    );

    let approvals_before = output_lines(&buffer)
        .iter()
        .filter(|value| value["params"]["event"]["type"] == "tool.approval.requested")
        .count();
    core.turn_start(json!({"session_id": session_id, "prompt": "run echo again"}))
        .unwrap();
    wait_for_threads(&mut core);
    let approvals_after = output_lines(&buffer)
        .iter()
        .filter(|value| value["params"]["event"]["type"] == "tool.approval.requested")
        .count();
    assert_eq!(approvals_after, approvals_before);
}

#[test]
fn apply_patch_approval_carries_all_resources_and_applies_after_allow() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let patch = "*** Begin Patch\n*** Add File: .ssh/id_rsa\n+secret\n*** Add File: .aws/credentials\n+secret\n*** End Patch";
    std::fs::write(
        temp.path().join("script.json"),
        json!([
            {"tool_calls": [{"name": "apply_patch", "arguments": {"patch": patch}}]},
            {"text": "done"}
        ])
        .to_string(),
    )
    .unwrap();
    let config = temp.path().join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
max_iterations = 2
[sandbox]
mode = "policy"
"#,
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({"session_id": session_id, "prompt": "write secrets"}))
        .unwrap();
    wait_for_session_turn_state(&core, &session_id, TURN_STATE_WAITING_APPROVAL);
    let approval_id = wait_for_approval_id(&buffer);
    let approval = output_lines(&buffer)
        .into_iter()
        .find(|value| value["params"]["event"]["type"] == "tool.approval.requested")
        .expect("approval request");
    assert_eq!(
        approval["params"]["event"]["data"]["resource"],
        json!(".ssh/id_rsa")
    );
    assert_eq!(
        approval["params"]["event"]["data"]["resources"],
        json!([".ssh/id_rsa", ".aws/credentials"])
    );
    core.approval_respond(json!({
        "session_id": session_id,
        "approval_id": approval_id,
        "decision": "allow"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    assert_eq!(
        std::fs::read_to_string(workspace.join(".ssh/id_rsa")).unwrap(),
        "secret\n"
    );
    assert_eq!(
        std::fs::read_to_string(workspace.join(".aws/credentials")).unwrap(),
        "secret\n"
    );
}

#[test]
fn turn_state_survives_core_restart() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let session_id = {
        let (mut core, _) = new_test_core(config.clone(), home.path());
        core.handshaken = true;
        let created = core
            .session_create(json!({"workspace": workspace.to_string_lossy()}))
            .unwrap();
        let session_id = created["session_id"].as_str().unwrap().to_owned();
        core.store
            .set_turn_state(&session_id, TURN_STATE_WAITING_APPROVAL)
            .unwrap();
        session_id
    };

    let (mut restarted, _) = new_test_core(config, home.path());
    restarted.handshaken = true;
    let listed = restarted.session_list(Value::Null).unwrap();
    assert_eq!(
        listed["sessions"][0]["turn_state"],
        TURN_STATE_WAITING_APPROVAL
    );
    let resumed = restarted
        .session_resume(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(resumed["turn_state"], TURN_STATE_WAITING_APPROVAL);
}

struct BlockingTextProvider {
    started: Arc<Barrier>,
    release: Arc<Barrier>,
}

impl Provider for BlockingTextProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.started.wait();
        self.release.wait();
        Ok(ChatOutcome {
            text: "done".to_owned(),
            tool_calls: Vec::new(),
            finish_reason: FinishReason::Stop,
            usage: Usage::default(),
        })
    }
}

struct SteerProvider {
    started: Arc<Barrier>,
    release: Arc<Barrier>,
    calls: AtomicUsize,
}

impl Provider for SteerProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            self.started.wait();
            self.release.wait();
            Ok(ChatOutcome {
                text: "first answer".to_owned(),
                tool_calls: Vec::new(),
                finish_reason: FinishReason::Stop,
                usage: Usage::default(),
            })
        } else {
            Ok(ChatOutcome {
                text: "second answer".to_owned(),
                tool_calls: Vec::new(),
                finish_reason: FinishReason::Stop,
                usage: Usage::default(),
            })
        }
    }
}

#[test]
fn session_rewind_rejects_a_running_turn() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    let started = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    core.router.register(
        metadata,
        Arc::new(BlockingTextProvider {
            started: started.clone(),
            release: release.clone(),
        }),
    );
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({"session_id": session_id, "prompt": "running"}))
        .unwrap();
    started.wait();
    let from_seq = core
        .store
        .read_events(&session_id)
        .unwrap()
        .into_iter()
        .find_map(|stored| {
            matches!(stored.event, CoreEvent::UserMessage { .. }).then_some(stored.seq)
        })
        .expect("user event seq");
    let error = core
        .session_rewind(json!({"session_id": session_id, "from_seq": from_seq}))
        .unwrap_err();
    assert_eq!(error.code, error_codes::TURN_IN_PROGRESS);
    release.wait();
    wait_for_threads(&mut core);
}

#[test]
fn queue_enqueue_list_remove_persist_across_core_restart() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config.clone(), home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let first = core
        .queue_enqueue(json!({
            "session_id": session_id,
            "id": "queue-1",
            "prompt": "persist me"
        }))
        .unwrap();
    assert_eq!(first["queued"]["id"], "queue-1");
    let duplicate = core
        .queue_enqueue(json!({
            "session_id": session_id,
            "id": "queue-1",
            "prompt": "must not duplicate"
        }))
        .unwrap();
    assert_eq!(duplicate["queued"]["prompt"], "persist me");
    assert_eq!(duplicate["queue"].as_array().unwrap().len(), 1);

    drop(core);
    let (mut restarted, _) = new_test_core(config, home.path());
    restarted.handshaken = true;
    let listed = restarted
        .queue_list(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(listed["queue"].as_array().unwrap().len(), 1);
    assert_eq!(listed["queue"][0]["prompt"], "persist me");

    let removed = restarted
        .queue_remove(json!({"session_id": session_id, "queue_id": "queue-1"}))
        .unwrap();
    assert_eq!(removed["removed"], true);
    let removed_again = restarted
        .queue_remove(json!({"session_id": session_id, "queue_id": "queue-1"}))
        .unwrap();
    assert_eq!(removed_again["removed"], false);
}

#[test]
fn queue_run_next_starts_the_first_prompt_and_keeps_the_rest() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    let started = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    core.router.register(
        metadata,
        Arc::new(BlockingTextProvider {
            started: started.clone(),
            release: release.clone(),
        }),
    );
    let session_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (id, prompt) in [("q1", "first queued"), ("q2", "second queued")] {
        core.queue_enqueue(json!({
            "session_id": session_id,
            "id": id,
            "prompt": prompt
        }))
        .unwrap();
    }

    let started_turn = core
        .queue_run_next(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(started_turn["started"], true);
    assert_eq!(started_turn["queue"].as_array().unwrap().len(), 1);
    assert_eq!(started_turn["queue"][0]["id"], "q2");
    started.wait();
    release.wait();
    wait_for_threads(&mut core);

    let history = core
        .session_history(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(history["messages"][0]["role"], "user");
    assert_eq!(history["messages"][0]["text"], "first queued");
    let queue = core.queue_list(json!({"session_id": session_id})).unwrap();
    assert_eq!(queue["queue"].as_array().unwrap().len(), 1);
    assert_eq!(queue["queue"][0]["prompt"], "second queued");
}

#[test]
fn turn_steer_reaches_the_agent_and_falls_back_to_the_persistent_queue() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    let started = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    core.router.register(
        metadata,
        Arc::new(SteerProvider {
            started: started.clone(),
            release: release.clone(),
            calls: AtomicUsize::new(0),
        }),
    );
    let session_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    core.turn_start(json!({"session_id": session_id, "prompt": "start"}))
        .unwrap();
    started.wait();

    let steered = core
        .turn_steer(json!({
            "session_id": session_id,
            "queue_id": "fallback-id",
            "prompt": "change direction"
        }))
        .unwrap();
    assert_eq!(steered["steered"], true);
    assert!(steered["queued"].is_null());
    release.wait();
    wait_for_threads(&mut core);

    let history = core
        .session_history(json!({"session_id": session_id}))
        .unwrap();
    let entries = history["messages"].as_array().unwrap();
    assert_eq!(entries.len(), 4, "{history}");
    assert_eq!(entries[0]["text"], "start");
    assert_eq!(entries[1]["text"], "first answer");
    assert_eq!(entries[2]["text"], "change direction");
    assert_eq!(entries[3]["text"], "second answer");
    let events = core.store.read_events(&session_id).unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|stored| matches!(
                &stored.event,
                CoreEvent::UserMessage { text, .. } if text == "change direction"
            ))
            .count(),
        1
    );

    let fallback = core
        .turn_steer(json!({
            "session_id": session_id,
            "queue_id": "after-turn",
            "prompt": "run after completion"
        }))
        .unwrap();
    assert_eq!(fallback["steered"], false);
    assert_eq!(fallback["queued"]["id"], "after-turn");
    assert_eq!(fallback["queue"].as_array().unwrap().len(), 1);
}
#[test]
fn turn_cancel_requeues_accepted_but_undelivered_steers() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config.clone(), home.path());
    core.handshaken = true;
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    let started = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    core.router.register(
        metadata,
        Arc::new(SteerProvider {
            started: started.clone(),
            release: release.clone(),
            calls: AtomicUsize::new(0),
        }),
    );
    let session_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let turn_id = core
        .turn_start(json!({"session_id": session_id, "prompt": "start"}))
        .unwrap()["turn_id"]
        .as_str()
        .unwrap()
        .to_owned();
    started.wait();

    let steered = core
        .turn_steer(json!({"session_id": session_id, "prompt": "keep this steer"}))
        .unwrap();
    assert_eq!(steered["steered"], true);
    let cancelled = core
        .turn_cancel(json!({"session_id": session_id, "turn_id": turn_id}))
        .unwrap();
    assert_eq!(cancelled["cancelled"], true);
    release.wait();
    wait_for_threads(&mut core);

    let history = core
        .session_history(json!({"session_id": session_id}))
        .unwrap();
    assert!(
        !history["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["text"] == "keep this steer")
    );

    drop(core);
    let (mut restarted, _) = new_test_core(config, home.path());
    restarted.handshaken = true;
    let queue = restarted
        .queue_list(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(queue["queue"].as_array().unwrap().len(), 1);
    assert_eq!(queue["queue"][0]["prompt"], "keep this steer");
}

use kl_provider::{ChatOutcome, FinishReason, ModelInfo, ProviderErrorKind};
use kl_tools::{PolicyRequest, TOOL_SEARCH_NAME, ToolOutcome};

fn copy_dir(source: &Path, target: &Path) {
    std::fs::create_dir_all(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == ".git" {
            continue;
        }
        let destination = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &destination);
        } else {
            std::fs::copy(entry.path(), destination).unwrap();
        }
    }
}

fn test_git(workspace: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(workspace)
        .args([
            "-c",
            "user.email=review@example.test",
            "-c",
            "user.name=review",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {:?} failed", args);
}

fn output_lines(buffer: &Buffer) -> Vec<Value> {
    let bytes = buffer.0.lock().unwrap().clone();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn wait_for_threads(core: &mut Core) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline && core.threads.iter().any(|handle| !handle.is_finished()) {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        core.threads.iter().all(|handle| handle.is_finished()),
        "core turn thread did not finish"
    );
    for handle in core.threads.drain(..) {
        handle.join().unwrap();
    }
}

fn session_turn_state(core: &Core, session_id: &str) -> Option<String> {
    core.store
        .load(session_id)
        .ok()
        .map(|data| data.meta.turn_state)
}

fn wait_for_session_turn_state(core: &Core, session_id: &str, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if session_turn_state(core, session_id).as_deref() == Some(expected) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "turn state did not become {expected}: {:?}",
            session_turn_state(core, session_id)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_approval_id(buffer: &Buffer) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        for value in output_lines(buffer) {
            if value["params"]["event"]["type"] == "tool.approval.requested" {
                if let Some(id) = value["params"]["event"]["data"]["approval_id"].as_str() {
                    return id.to_owned();
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "tool approval request was not emitted"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_permission_id(buffer: &Buffer) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        for value in output_lines(buffer) {
            if value["params"]["event"]["type"] == "permissions.requested" {
                if let Some(id) = value["params"]["event"]["data"]["request_id"].as_str() {
                    return id.to_owned();
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "permission request was not emitted"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn deep_config(temp: &Path) -> PathBuf {
    std::fs::write(
            temp.join("script.json"),
            r#"[
                {"text":"explored src/lib.rs:1"},
                {"text":"PLAN write out.txt"},
                {"tool_calls":[{"name":"write_file","arguments":{"path":"out.txt","content":"done"}}]},
                {"text":"IMPLEMENTATION wrote out.txt:1"},
                {"text":"REVIEW out.txt:1 evidence=done"},
                {"text":"VERIFY out.txt:1 tests passed"}
            ]"#,
        )
        .unwrap();
    let config = temp.join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
scripted_sequential = true
quality = "deep"

[policy]
auto_approve_edits = true
"#,
    )
    .unwrap();
    config
}

fn new_test_core(config: PathBuf, home: &Path) -> (Core, Buffer) {
    let buffer = Buffer::default();
    let core = Core::new(
        ServerContext::resolve(Some(config), Some(home.to_path_buf())),
        Emitter::new(Box::new(buffer.clone())),
    )
    .unwrap();
    (core, buffer)
}

#[test]
fn permission_gate_intersects_applies_and_persists_session_grants() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    let outside = temp.path().join("outside");
    let allowed = outside.join("allowed");
    let denied = outside.join("denied");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&allowed).unwrap();
    std::fs::create_dir_all(&denied).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let entry = |path: &Path| FileSystemSandboxEntry {
        path: FileSystemPath::Path {
            path: path.to_string_lossy().into_owned(),
        },
        access: FileSystemAccessMode::Write,
        missing_path_behavior: None,
    };
    let requested = RequestPermissionProfile {
        network: None,
        file_system: Some(FileSystemPermissions {
            entries: vec![entry(&allowed)],
            glob_scan_max_depth: None,
        }),
    };
    let granted = RequestPermissionProfile {
        network: None,
        file_system: Some(FileSystemPermissions {
            entries: vec![entry(&allowed), entry(&denied)],
            glob_scan_max_depth: None,
        }),
    };
    let policy = Arc::new(PolicyEngine::new(&workspace, core.config.policy.clone()).unwrap());
    let gate = CorePermissionGate {
        broker: core.permission_requests.clone(),
        hub: core.hub.clone(),
        sessions: core.sessions.clone(),
        session_id: session_id.clone(),
        cancel: Arc::new(AtomicBool::new(false)),
        allow_requests: true,
        policy: policy.clone(),
    };
    let request_id = "turn-1:call-1:permissions".to_owned();
    let cwd = policy.workspace().to_string_lossy().into_owned();
    let handle = thread::spawn(move || {
        gate.request(PermissionRequest {
            request_id: "turn-1:call-1:permissions".to_owned(),
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            environment_id: None,
            reason: Some("write output".to_owned()),
            permissions: requested,
            cwd,
        })
    });
    assert_eq!(wait_for_permission_id(&buffer), request_id);
    let responded = core
        .permissions_request_respond(json!({
            "session_id": session_id,
            "request_id": request_id,
            "permissions": granted,
            "scope": "session"
        }))
        .unwrap();
    assert_eq!(responded["accepted"], true);
    let response = handle.join().unwrap();
    assert_eq!(response.scope, PermissionGrantScope::Session);
    assert_eq!(
        response
            .permissions
            .file_system
            .as_ref()
            .unwrap()
            .entries
            .len(),
        1
    );
    assert_eq!(
        policy
            .evaluate(Action::Edit, allowed.join("out.txt").to_str().unwrap())
            .effect,
        Effect::Allow
    );
    assert_eq!(
        policy
            .evaluate(Action::Edit, denied.join("out.txt").to_str().unwrap())
            .effect,
        Effect::Deny
    );
    let stored = core.store.load(&session_id).unwrap();
    assert_eq!(stored.permission_grants, vec![response.permissions]);
}

fn wait_for_subagent(core: &mut Core, session_id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let value = core
            .subagent_wait(json!({"session_id": session_id, "timeout_ms": 50}))
            .unwrap();
        if value["done"].as_bool() == Some(true) {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "subagent did not finish: {value}"
        );
    }
}

#[test]
fn persistent_subagent_lifecycle_keeps_parent_selected() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(
        temp.path().join("script.json"),
        r#"[{"text":"first child result"},{"text":"second child result"}]"#,
    )
    .unwrap();
    let config = temp.path().join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
scripted_sequential = true
"#,
    )
    .unwrap();
    let (mut core, _) = new_test_core(config, temp.path());
    let parent = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let parent_id = parent["session_id"].as_str().unwrap().to_owned();

    let spawned = core
        .subagent_spawn(json!({
            "parent_session_id": parent_id,
            "name": "scout",
            "prompt": "inspect the workspace"
        }))
        .unwrap();
    let child_id = spawned["subagent"]["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(spawned["subagent"]["parent_session_id"], parent_id);
    assert_eq!(core.current_session.as_deref(), Some(parent_id.as_str()));
    let first = wait_for_subagent(&mut core, &child_id);
    assert_eq!(first["subagent"]["status"], "completed");
    assert_eq!(first["subagent"]["last_message"], "first child result");

    let listed = core
        .subagent_list(json!({"parent_session_id": parent_id}))
        .unwrap();
    assert_eq!(listed["subagents"].as_array().unwrap().len(), 1);
    let sent = core
        .subagent_message(json!({
            "session_id": child_id,
            "prompt": "follow up"
        }))
        .unwrap();
    assert_eq!(sent["subagent"]["session_id"], child_id);
    assert_eq!(core.current_session.as_deref(), Some(parent_id.as_str()));
    let second = wait_for_subagent(&mut core, &child_id);
    assert_eq!(second["subagent"]["last_message"], "second child result");

    let nested = core
        .subagent_spawn(json!({"parent_session_id": child_id, "prompt": "nested"}))
        .unwrap_err();
    assert_eq!(nested.code, error_codes::POLICY_DENIED);

    let closed = core
        .subagent_close(json!({"session_id": child_id}))
        .unwrap();
    assert_eq!(closed["subagent"]["status"], "closed");
    let active = core
        .subagent_list(json!({"parent_session_id": parent_id}))
        .unwrap();
    assert!(active["subagents"].as_array().unwrap().is_empty());
    let all = core
        .subagent_list(json!({
            "parent_session_id": parent_id,
            "include_closed": true
        }))
        .unwrap();
    assert_eq!(all["subagents"].as_array().unwrap().len(), 1);
    let rejected = core
        .subagent_message(json!({"session_id": child_id, "prompt": "again"}))
        .unwrap_err();
    assert_eq!(rejected.code, error_codes::INVALID_PARAMS);
    let resumed = core
        .subagent_resume(json!({"session_id": child_id}))
        .unwrap();
    assert_eq!(resumed["subagent"]["status"], "ready");
}

#[test]
fn subagent_activity_events_persist_in_parent_item_history() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(
        temp.path().join("script.json"),
        r#"[{"text":"first child result"},{"text":"second child result"}]"#,
    )
    .unwrap();
    let config = temp.path().join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
scripted_sequential = true
"#,
    )
    .unwrap();
    let (mut core, _) = new_test_core(config.clone(), temp.path());
    let parent_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let child_id = core
        .subagent_spawn(json!({
            "parent_session_id": parent_id,
            "prompt": "inspect"
        }))
        .unwrap()["subagent"]["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    wait_for_subagent(&mut core, &child_id);
    core.subagent_message(json!({
        "session_id": child_id,
        "prompt": "follow up"
    }))
    .unwrap();
    wait_for_subagent(&mut core, &child_id);
    drop(core);

    let (restarted, _) = new_test_core(config, temp.path());
    let items = restarted
        .session_item_list(json!({"session_id": parent_id, "limit": 100}))
        .unwrap();
    let activities = items["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["payload"]["type"] == "subagent_activity")
        .collect::<Vec<_>>();
    let kinds = activities
        .iter()
        .filter_map(|item| item["payload"]["kind"].as_str())
        .collect::<Vec<_>>();
    assert_eq!(kinds.first(), Some(&"started"));
    assert!(kinds.contains(&"interacted"));
    assert_eq!(kinds.iter().filter(|kind| **kind == "completed").count(), 2);
    assert!(
        activities
            .iter()
            .all(|item| item["payload"]["agent_session_id"] == child_id)
    );
    let started = activities
        .iter()
        .find(|item| item["payload"]["kind"] == "started")
        .unwrap();
    assert_eq!(started["payload"]["model"], "scripted");
}

#[test]
fn persistent_subagent_survives_core_restart() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(
        temp.path().join("script.json"),
        r#"[{"text":"first child result"},{"text":"restarted child result"}]"#,
    )
    .unwrap();
    let config = temp.path().join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
scripted_sequential = true
"#,
    )
    .unwrap();
    let (mut core, _) = new_test_core(config.clone(), temp.path());
    let parent = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let parent_id = parent["session_id"].as_str().unwrap();
    let spawned = core
        .subagent_spawn(json!({"parent_session_id": parent_id, "prompt": "inspect"}))
        .unwrap();
    let child_id = spawned["subagent"]["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    wait_for_subagent(&mut core, &child_id);
    drop(core);

    let (mut restarted, _) = new_test_core(config, temp.path());
    let listed = restarted.subagent_list(json!({})).unwrap();
    assert_eq!(listed["subagents"].as_array().unwrap().len(), 1);
    assert_eq!(listed["subagents"][0]["session_id"], child_id);
    assert_eq!(listed["subagents"][0]["status"], "completed");
    restarted
        .subagent_message(json!({"session_id": child_id, "prompt": "continue"}))
        .unwrap();
    let finished = wait_for_subagent(&mut restarted, &child_id);
    assert_eq!(finished["subagent"]["status"], "completed");
    assert!(finished["subagent"]["message_count"].as_u64().unwrap() >= 4);
}

#[test]
fn subagent_session_is_read_only_and_cannot_spawn_children() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(
        temp.path().join("script.json"),
        r#"[{"tool_calls":[{"id":"write-1","name":"write_file","arguments":{"path":"out.txt","content":"bad"}},{"id":"spawn-1","name":"subagent","arguments":{"prompt":"nested"}}]},{"text":"finished"}]"#,
    )
    .unwrap();
    let config = temp.path().join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
scripted_sequential = true
"#,
    )
    .unwrap();
    let (mut core, _) = new_test_core(config, temp.path());
    let parent = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let parent_id = parent["session_id"].as_str().unwrap();
    let spawned = core
        .subagent_spawn(json!({"parent_session_id": parent_id, "prompt": "inspect"}))
        .unwrap();
    let child_id = spawned["subagent"]["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    wait_for_subagent(&mut core, &child_id);

    assert!(!workspace.join("out.txt").exists());
    let all = core.subagent_list(json!({})).unwrap();
    assert_eq!(all["subagents"].as_array().unwrap().len(), 1);
}

#[test]
fn side_conversation_forks_history_without_goal_and_survives_restart() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let (mut core, _) = new_test_core(config.clone(), temp.path());
    let parent = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let parent_id = parent["session_id"].as_str().unwrap().to_owned();
    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&parent_id).unwrap().messages = vec![
            ChatMessage::user("parent question"),
            ChatMessage::assistant_with_text("parent answer", Vec::new()),
        ];
    }
    core.session_goal_set(json!({
        "session_id": parent_id,
        "objective": "parent goal"
    }))
    .unwrap();

    let started = core
        .session_side_start(json!({"parent_session_id": parent_id}))
        .unwrap();
    let side_id = started["side"]["session_id"].as_str().unwrap().to_owned();
    assert_eq!(started["reused"], false);
    assert_eq!(started["side"]["kind"], "side");
    assert_eq!(started["side"]["parent_session_id"], parent_id);
    assert_eq!(core.current_session.as_deref(), Some(side_id.as_str()));
    {
        let sessions = core.sessions.lock().unwrap();
        let side = sessions.get(&side_id).unwrap();
        assert!(side.goal.is_none());
        assert_eq!(side.messages.len(), 3);
        assert_eq!(side.messages[0].text(), "parent question");
        assert!(side.messages[2].internal);
        assert!(
            side.messages[2]
                .text()
                .contains("Side conversation boundary.")
        );
    }
    let stored = core.store.load(&side_id).unwrap();
    assert!(stored.goal.is_none());
    assert_eq!(stored.messages.len(), 3);
    assert_eq!(stored.messages[2]["internal"], true);

    assert_eq!(
        core.session_goal_set(json!({
            "session_id": side_id,
            "objective": "not allowed"
        }))
        .unwrap_err()
        .code,
        error_codes::INVALID_PARAMS
    );
    assert_eq!(
        core.session_rename(json!({"session_id": side_id, "name": "renamed"}))
            .unwrap_err()
            .code,
        error_codes::INVALID_PARAMS
    );

    let reused = core
        .session_side_start(json!({"parent_session_id": parent_id, "reuse": true}))
        .unwrap();
    assert_eq!(reused["reused"], true);
    assert_eq!(reused["side"]["session_id"], side_id);
    let second = core
        .session_side_start(json!({"parent_session_id": parent_id}))
        .unwrap();
    let second_id = second["side"]["session_id"].as_str().unwrap().to_owned();
    assert_ne!(second_id, side_id);
    core.sessions
        .lock()
        .unwrap()
        .get_mut(&second_id)
        .unwrap()
        .active_turn = Some("turn-active".to_owned());
    assert_eq!(
        core.session_side_close(json!({"session_id": second_id}))
            .unwrap_err()
            .code,
        error_codes::TURN_IN_PROGRESS
    );
    core.sessions
        .lock()
        .unwrap()
        .get_mut(&second_id)
        .unwrap()
        .active_turn = None;
    let closed = core
        .session_side_close(json!({"session_id": second_id}))
        .unwrap();
    assert_eq!(closed["closed"], true);
    assert_eq!(closed["parent_session_id"], parent_id);
    assert_eq!(core.current_session.as_deref(), Some(parent_id.as_str()));
    assert!(core.sessions.lock().unwrap().get(&second_id).is_none());
    assert!(core.store.load(&second_id).is_err());

    drop(core);
    let (restarted, _) = new_test_core(config, temp.path());
    let listed = restarted
        .session_side_list(json!({"parent_session_id": parent_id}))
        .unwrap();
    assert_eq!(listed["sides"].as_array().unwrap().len(), 1);
    assert_eq!(listed["sides"][0]["session_id"], side_id);
    assert_eq!(listed["sides"][0]["kind"], "side");
}

#[test]
fn side_turn_injects_policy_and_blocks_subagents() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let (mut core, _) = new_test_core(config, temp.path());
    let parent = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let parent_id = parent["session_id"].as_str().unwrap().to_owned();
    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&parent_id).unwrap().messages = vec![
            ChatMessage::user("parent task"),
            ChatMessage::assistant_with_text("parent result", Vec::new()),
        ];
    }
    let provider = Arc::new(RecordingProvider {
        requests: Mutex::new(Vec::new()),
    });
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    core.router.register(metadata, provider.clone());

    let started = core
        .session_side_start(json!({"parent_session_id": parent_id}))
        .unwrap();
    let side_id = started["side"]["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({"session_id": side_id, "prompt": "quick question"}))
        .unwrap();
    wait_for_threads(&mut core);

    {
        let requests = provider.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].system.contains("<side_conversation>"));
        assert!(requests[0].system.contains("Sub-agents are off-limits"));
        assert!(!requests[0].system.contains("<subagent_mode>"));
        assert!(requests[0].tools.iter().all(|tool| tool.name != "subagent"));
        assert!(requests[0].tools.iter().all(|tool| tool.name != "goal"));
        let boundary = requests[0]
            .messages
            .iter()
            .find(|message| message.text().contains("Side conversation boundary."))
            .expect("side boundary message");
        assert!(boundary.internal);
        assert_eq!(
            requests[0].messages.last().unwrap().text(),
            "quick question"
        );
    }
    assert_eq!(
        core.subagent_spawn(json!({"parent_session_id": side_id, "prompt": "nested"}))
            .unwrap_err()
            .code,
        error_codes::POLICY_DENIED
    );
    assert_eq!(
        core.session_side_start(json!({"parent_session_id": side_id}))
            .unwrap_err()
            .code,
        error_codes::POLICY_DENIED
    );
    assert!(
        core.subagent_list(json!({})).unwrap()["subagents"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn ephemeral_sessions_and_forks_stay_out_of_the_persisted_list() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let (mut core, _) = new_test_core(config, temp.path());

    let ephemeral = core
        .session_create(json!({
            "workspace": workspace.to_string_lossy(),
            "ephemeral": true
        }))
        .unwrap();
    let ephemeral_id = ephemeral["session_id"].as_str().unwrap().to_owned();
    assert!(core.store.is_ephemeral(&ephemeral_id));
    assert!(core.store.stored_path(&ephemeral_id).is_err());

    let persistent = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let persistent_id = persistent["session_id"].as_str().unwrap().to_owned();
    let fork = core
        .session_fork(json!({"session_id": persistent_id, "ephemeral": true}))
        .unwrap();
    let fork_id = fork["session_id"].as_str().unwrap().to_owned();
    assert!(core.store.is_ephemeral(&fork_id));

    let listed = core.session_list(json!({})).unwrap();
    let ids = listed["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|session| session["session_id"].as_str())
        .collect::<Vec<_>>();
    assert!(ids.contains(&persistent_id.as_str()));
    assert!(!ids.contains(&ephemeral_id.as_str()));
    assert!(!ids.contains(&fork_id.as_str()));

    assert_eq!(
        core.session_resume(json!({"session_id": fork_id})).unwrap()["session_id"],
        fork_id
    );
    core.session_delete(json!({"session_id": fork_id})).unwrap();
    assert!(!core.store.is_ephemeral(&fork_id));
    core.session_delete(json!({"session_id": ephemeral_id}))
        .unwrap();
    assert!(!core.store.is_ephemeral(&ephemeral_id));
}

fn command_config(temp: &Path) -> PathBuf {
    std::fs::write(temp.join("script.json"), r#"[{"text":"unused"}]"#).unwrap();
    let config = temp.join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
max_iterations = 2
"#,
    )
    .unwrap();
    config
}

fn core_hook_script(dir: &Path, name: &str, context: &str) -> String {
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        std::fs::write(
            &path,
            format!(
                "@echo off\r\necho {{\"additionalContext\":\"{}\"}}\r\n",
                context
            ),
        )
        .unwrap();
        format!("call \"{}\"", path.display())
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(format!("{name}.sh"));
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\nprintf '%s\\n' '{{\"additionalContext\":\"{}\"}}'\n",
                context
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        format!("\"{}\"", path.display())
    }
}

struct RecordingProvider {
    requests: Mutex<Vec<ChatRequest>>,
}

impl Provider for RecordingProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(ChatOutcome {
            text: "fresh response".to_owned(),
            tool_calls: Vec::new(),
            finish_reason: FinishReason::Stop,
            usage: Usage::default(),
        })
    }
}

#[test]
fn session_context_reports_sources_budget_and_new_context_preserves_history() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(workspace.join(".kl/memory")).unwrap();
    std::fs::create_dir_all(workspace.join(".kl/skills/demo")).unwrap();
    std::fs::write(workspace.join("AGENTS.md"), "Root instructions").unwrap();
    std::fs::write(workspace.join(".kl/memory/notes.md"), "remember the milk").unwrap();
    std::fs::write(
        workspace.join(".kl/skills/demo/SKILL.md"),
        "---\nname: demo\ndescription: Demo skill\n---\nUse the demo workflow.",
    )
    .unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config.clone(), home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let old_messages = vec![
        ChatMessage::user("old question"),
        ChatMessage::assistant_with_text("old answer", Vec::new()),
    ];
    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().messages = old_messages.clone();
    }

    let context = core
        .dispatch(methods::SESSION_CONTEXT, json!({"session_id": session_id}))
        .unwrap();
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    let budget = effective_context_budget(&metadata);
    let used = estimate_conversation_tokens(&old_messages);
    assert_eq!(context["context_used_tokens"], used);
    assert_eq!(context["effective_context_budget_tokens"], budget);
    assert_eq!(
        context["context_remaining_tokens"],
        budget.saturating_sub(used)
    );
    assert_eq!(context["window_messages"], 2);
    assert_eq!(context["history_messages"], 2);
    assert_eq!(context["context_start"], 0);
    let kinds: Vec<&str> = context["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|source| source["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"instructions"), "{context}");
    assert!(kinds.contains(&"memory"), "{context}");
    assert!(kinds.contains(&"skills"), "{context}");

    let reset = core
        .session_new_context(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(reset["window_messages_before"], 2);
    assert_eq!(reset["window_messages_after"], 0);
    assert_eq!(reset["preserved_messages"], 2);
    assert_eq!(reset["context_start"], 2);

    let history = core
        .session_history(json!({"session_id": session_id, "limit": 10}))
        .unwrap();
    let history_text: Vec<&str> = history["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|message| message["text"].as_str())
        .collect();
    assert_eq!(history_text, vec!["old question", "old answer"]);

    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().active_turn = Some("turn-active".to_owned());
    }
    let active = core
        .session_new_context(json!({"session_id": session_id}))
        .unwrap_err();
    assert_eq!(active.code, error_codes::TURN_IN_PROGRESS);
    core.sessions
        .lock()
        .unwrap()
        .get_mut(&session_id)
        .unwrap()
        .active_turn = None;
    assert!(
        core.store
            .read_events(&session_id)
            .unwrap()
            .iter()
            .any(|event| matches!(event.event, CoreEvent::ContextWindowReset { .. }))
    );

    drop(core);
    let (mut restarted, _) = new_test_core(config, home.path());
    restarted.handshaken = true;
    restarted
        .session_resume(json!({"session_id": session_id}))
        .unwrap();
    let persisted = restarted.store.load(&session_id).unwrap();
    assert_eq!(persisted.context_start, 2);
    assert_eq!(persisted.messages.len(), 2);
    let provider = Arc::new(RecordingProvider {
        requests: Mutex::new(Vec::new()),
    });
    let (_, metadata) = restarted
        .router
        .get(Some("scripted"), Some("scripted"))
        .unwrap();
    restarted.router.register(metadata, provider.clone());
    restarted
        .turn_start(json!({"session_id": session_id, "prompt": "fresh prompt"}))
        .unwrap();
    wait_for_threads(&mut restarted);
    {
        let requests = provider.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].messages.len(), 1);
        assert_eq!(requests[0].messages[0].text(), "fresh prompt");
    }
    let fresh_context = restarted
        .session_context(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(fresh_context["window_messages"], 2);
    assert_eq!(fresh_context["history_messages"], 4);
    assert_eq!(fresh_context["context_start"], 2);
    assert!(
        restarted
            .store
            .read_events(&session_id)
            .unwrap()
            .iter()
            .any(|event| matches!(event.event, CoreEvent::ContextSources { .. }))
    );
}

#[test]
fn session_context_uses_configured_project_instruction_discovery() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("repo");
    let workspace = root.join("crates").join("app");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(root.join(".repo-root"), "").unwrap();
    std::fs::write(root.join("AGENTS.md"), "ROOT RULES\n").unwrap();
    std::fs::write(workspace.join("RULES.md"), "NESTED RULES\n").unwrap();
    std::fs::write(temp.path().join("AGENTS.md"), "OUTSIDE RULES\n").unwrap();
    std::fs::write(temp.path().join("script.json"), r#"[{"text":"unused"}]"#).unwrap();
    let config_path = temp.path().join("kl.toml");
    std::fs::write(
        &config_path,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
project_doc_fallback_filenames = ["RULES.md"]
project_root_markers = [".repo-root"]
"#,
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config_path, home.path());
    core.handshaken = true;
    let session = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = session["session_id"].as_str().unwrap();
    let context = core
        .dispatch(methods::SESSION_CONTEXT, json!({"session_id": session_id}))
        .unwrap();
    let names = context["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|source| source["kind"] == "instructions")
        .filter_map(|source| source["path"].as_str())
        .filter_map(|path| Path::new(path).file_name().and_then(|name| name.to_str()))
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["AGENTS.md", "RULES.md"], "{context}");
}

#[test]
fn lifecycle_hooks_inject_context_into_turns_and_list_config() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    let scripts = temp.path().join("scripts");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&scripts).unwrap();
    let session_start = core_hook_script(&scripts, "session", "session hook note");
    let user_prompt = core_hook_script(&scripts, "prompt", "prompt hook note");
    let stop = core_hook_script(&scripts, "stop", "stop hook note");
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join("hooks.toml"),
        format!(
            "[hooks]\nsession_start = ['{session_start}']\nuser_prompt_submit = ['{user_prompt}']\nstop = ['{stop}']\n"
        ),
    )
    .unwrap();
    let config = command_config(temp.path());
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let listed = core.dispatch(methods::HOOK_LIST, json!({})).unwrap();
    let events: Vec<&str> = listed["hooks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|hook| hook["event"].as_str())
        .collect();
    assert_eq!(events, vec!["session_start", "user_prompt_submit", "stop"]);
    let filtered = core.hook_list(json!({"event": "SessionStart"})).unwrap();
    assert_eq!(filtered["hooks"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["hooks"][0]["event"], "session_start");

    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let context = core
        .session_context(json!({"session_id": session_id}))
        .unwrap();
    assert!(
        context["sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|source| { source["kind"] == "hook" && source["label"] == "Lifecycle hooks" })
    );

    let provider = Arc::new(RecordingProvider {
        requests: Mutex::new(Vec::new()),
    });
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    core.router.register(metadata, provider.clone());

    core.turn_start(json!({"session_id": session_id, "prompt": "first prompt"}))
        .unwrap();
    wait_for_threads(&mut core);
    {
        let requests = provider.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].system.contains("session hook note"));
        assert!(requests[0].messages[0].text().contains("first prompt"));
        assert!(requests[0].messages[0].text().contains("prompt hook note"));
    }

    core.turn_start(json!({"session_id": session_id, "prompt": "second prompt"}))
        .unwrap();
    wait_for_threads(&mut core);
    let requests = provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].system.contains("stop hook note"));
    let events = core.store.read_events(&session_id).unwrap();
    assert!(events.iter().any(|event| matches!(
        &event.event,
        CoreEvent::ContextSources { sources, .. }
            if sources.iter().any(|source| source.label == "UserPromptSubmit hook")
    )));
    let hook_prompts = events
        .iter()
        .filter_map(|event| match &event.event {
            CoreEvent::HookPrompt { fragments, .. } => Some(fragments),
            _ => None,
        })
        .flatten()
        .collect::<Vec<_>>();
    for text in ["session hook note", "prompt hook note", "stop hook note"] {
        assert!(
            hook_prompts.iter().any(|fragment| fragment.text == text),
            "missing typed hook prompt: {text}"
        );
    }
    assert!(
        hook_prompts
            .iter()
            .all(|fragment| !fragment.hook_run_id.is_empty())
    );
}

#[test]
fn compaction_keeps_messages_before_the_active_context_start() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    {
        let mut sessions = core.sessions.lock().unwrap();
        let state = sessions.get_mut(&session_id).unwrap();
        state.messages = vec![
            ChatMessage::user("history question"),
            ChatMessage::assistant_with_text("history answer", Vec::new()),
            ChatMessage::user("active question"),
            ChatMessage::assistant_with_text("active answer", Vec::new()),
        ];
        state.context_start = 2;
    }
    core.session_compact(json!({"session_id": session_id}))
        .unwrap();
    let loaded = core.store.load(&session_id).unwrap();
    assert_eq!(loaded.context_start, 2);
    assert_eq!(loaded.messages.len(), 4);
    assert_eq!(loaded.messages[0]["content"][0]["data"], "history question");
    assert_eq!(loaded.messages[1]["content"][0]["data"], "history answer");
}

#[test]
fn session_status_reports_the_loaded_session_and_turn_state() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let status = core.session_status(json!({})).unwrap();
    assert_eq!(status["session_id"], session_id);
    let expected_workspace = std::fs::canonicalize(&workspace).unwrap();
    let expected_text = expected_workspace.to_string_lossy();
    let expected_text = expected_text
        .strip_prefix(r"\\?\")
        .unwrap_or(expected_text.as_ref());
    assert_eq!(status["workspace"], expected_text);
    assert_eq!(status["provider"], "scripted");
    assert_eq!(status["model"], "scripted");
    assert_eq!(status["context_window"], 8192);
    assert!(
        status["rollout_path"]
            .as_str()
            .is_some_and(|path| std::path::Path::new(path).is_file()),
        "session.status should expose the persisted rollout file: {status}"
    );
    assert_eq!(status["turn_active"], false);
    assert_eq!(status["approval_mode"], "ask");
    assert!(status["sandbox"]["backend"].as_str().is_some());
    assert!(status["sandbox"]["capabilities"].is_object());

    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().active_turn = Some("turn-test".to_owned());
    }
    let active = core
        .session_status(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(active["turn_active"], true);
}

#[test]
fn session_cd_persists_workspace_and_workspace_diff_reads_git_changes() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    let next_workspace = temp.path().join("next-workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&next_workspace).unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(&next_workspace)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "test"]);
    std::fs::write(next_workspace.join("tracked.txt"), "before\n").unwrap();
    git(&["add", "tracked.txt"]);
    git(&["commit", "-qm", "initial"]);
    std::fs::write(next_workspace.join("tracked.txt"), "after\n").unwrap();
    std::fs::write(next_workspace.join("untracked.txt"), "new file\n").unwrap();

    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let changed = core
        .session_cd(json!({
            "session_id": session_id,
            "path": next_workspace.to_string_lossy()
        }))
        .unwrap();
    let expected = dunce::canonicalize(&next_workspace).unwrap();
    let expected = expected.to_string_lossy();
    let expected = expected.strip_prefix(r"\\?\").unwrap_or(expected.as_ref());
    assert_eq!(changed["session_id"], session_id);
    assert_eq!(changed["workspace"], expected);

    let status = core.session_status(json!({})).unwrap();
    assert_eq!(status["workspace"], expected);
    let stored = core.store.load(&session_id).unwrap();
    assert_eq!(stored.meta.workspace, expected);

    let diff = core
        .workspace_diff(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(diff["workspace"], expected);
    let text = diff["diff"].as_str().unwrap();
    assert!(text.contains("-before"), "{text}");
    assert!(text.contains("+after"), "{text}");
    assert!(text.contains("+++ b/untracked.txt"), "{text}");
    assert!(text.contains("+new file"), "{text}");
}

#[test]
fn workspace_worktree_list_create_and_remove_use_the_shared_tool_policy() {
    if std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(&workspace)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "test"]);
    std::fs::write(workspace.join("tracked.txt"), "initial\n").unwrap();
    git(&["add", "tracked.txt"]);
    git(&["commit", "-qm", "initial"]);

    let config = command_config(temp.path());
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("\n[sandbox]\nmode = \"policy\"\n");
    std::fs::write(&config, text).unwrap();
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let empty = core
        .workspace_worktree(json!({"session_id": session_id, "action": "list"}))
        .unwrap();
    assert!(empty.get("worktrees").is_none());

    let created = core
        .workspace_worktree(
            json!({"session_id": session_id, "action": "create", "name": "feature"}),
        )
        .unwrap();
    assert_eq!(created["action"], "create");
    assert!(created["summary"].as_str().unwrap().contains("feature"));
    let worktree_path = workspace.join(".kl/worktrees/feature");
    assert!(worktree_path.is_dir());

    let listed = core
        .workspace_worktree(json!({"session_id": session_id, "action": "list"}))
        .unwrap();
    let entries = listed["worktrees"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["name"], "feature");
    assert!(entries[0].get("branch").is_none());
    assert!(
        entries[0]["head"]
            .as_str()
            .is_some_and(|head| !head.is_empty())
    );

    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().active_turn = Some("turn-live".to_owned());
    }
    let listed_while_running = core
        .workspace_worktree(json!({"session_id": session_id, "action": "list"}))
        .unwrap();
    assert_eq!(
        listed_while_running["worktrees"].as_array().unwrap().len(),
        1
    );
    let busy = core
        .workspace_worktree(
            json!({"session_id": session_id, "action": "remove", "name": "feature"}),
        )
        .unwrap_err();
    assert_eq!(busy.code, error_codes::SESSION_BUSY);
    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().active_turn = None;
    }

    core.config.agent.approval_mode = ApprovalMode::ReadOnly;
    let read_only = core
        .workspace_worktree(
            json!({"session_id": session_id, "action": "create", "name": "blocked"}),
        )
        .unwrap_err();
    assert_eq!(read_only.code, error_codes::POLICY_DENIED);
    core.config.agent.approval_mode = ApprovalMode::Ask;

    let removed = core
        .workspace_worktree(
            json!({"session_id": session_id, "action": "remove", "name": "feature"}),
        )
        .unwrap();
    assert_eq!(removed["action"], "remove");
    assert!(!worktree_path.exists());

    let invalid = core
        .workspace_worktree(
            json!({"session_id": session_id, "action": "create", "name": "../escape"}),
        )
        .unwrap_err();
    assert_eq!(invalid.code, error_codes::INVALID_PARAMS);
}

#[test]
fn trusted_project_loads_layered_execpolicy_rules_and_persists() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    let nested = repo.join("crates").join("app");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join(".kl").join("rules")).unwrap();
    std::fs::create_dir_all(nested.join(".kl").join("rules")).unwrap();
    let root_rules = repo.join(".kl").join("rules").join("root.rules");
    let nested_rules = nested.join(".kl").join("rules").join("nested.rules");
    std::fs::write(
        &root_rules,
        "prefix_rule(pattern = [\"echo\", \"allowed\"], decision = \"allow\")\n",
    )
    .unwrap();
    std::fs::write(
        &nested_rules,
        "prefix_rule(pattern = [\"echo\", \"allowed\", \"blocked\"], decision = \"forbidden\")\n",
    )
    .unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config.clone(), home.path());

    let untrusted = core.effective_policy_config_for(&nested);
    assert!(untrusted.execpolicy_rules.is_empty());
    let status = core
        .workspace_trust_get(json!({"workspace": nested.to_string_lossy()}))
        .unwrap();
    assert_eq!(status["state"], "unset");

    let trusted = core
        .workspace_trust(json!({"workspace": nested.to_string_lossy()}))
        .unwrap();
    assert_eq!(trusted["trusted"], true);
    assert_eq!(
        Path::new(trusted["project_root"].as_str().unwrap()),
        dunce::canonicalize(&repo).unwrap()
    );
    let status = core
        .workspace_trust_get(json!({"workspace": nested.to_string_lossy()}))
        .unwrap();
    assert_eq!(status["state"], "trusted");

    let effective = core.effective_policy_config_for(&nested);
    assert_eq!(effective.execpolicy_rules.len(), 2);
    assert_eq!(
        Path::new(&effective.execpolicy_rules[0]),
        dunce::canonicalize(&root_rules).unwrap()
    );
    assert_eq!(
        Path::new(&effective.execpolicy_rules[1]),
        dunce::canonicalize(&nested_rules).unwrap()
    );
    let rule_paths = effective
        .execpolicy_rules
        .iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let policy = kl_policy::ExecPolicy::load_files(&rule_paths).unwrap();
    assert_eq!(
        policy
            .check(&["echo".into(), "allowed".into()], false)
            .decision,
        Some(kl_policy::ExecPolicyDecision::Allow)
    );
    assert_eq!(
        policy
            .check(&["echo".into(), "allowed".into(), "blocked".into()], false)
            .decision,
        Some(kl_policy::ExecPolicyDecision::Forbidden)
    );

    drop(core);
    let (restarted, _) = new_test_core(config, home.path());
    assert!(restarted.config.project_trusted(&nested));
}

#[test]
fn workspace_trust_does_not_override_explicit_untrust() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    let repo = dunce::canonicalize(&repo).unwrap();
    core.config.projects.insert(
        repo.to_string_lossy().into_owned(),
        config::ProjectConfig {
            trust_level: Some("untrusted".to_owned()),
        },
    );

    let error = core
        .workspace_trust(json!({"workspace": repo.to_string_lossy()}))
        .unwrap_err();
    assert_eq!(error.code, error_codes::POLICY_DENIED);
    assert!(!core.config.project_trusted(&repo));
    assert_eq!(
        core.workspace_trust_get(json!({"workspace": repo.to_string_lossy()}))
            .unwrap()["state"],
        "untrusted"
    );
}

#[test]
fn permissions_modes_are_hot_updated_and_persisted() {
    let temp = tempfile::tempdir().unwrap();
    let config_path = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config_path.clone(), home.path());
    core.handshaken = true;

    for mode in ["ask", "plan", "acceptEdits", "dontAsk", "auto", "read-only"] {
        let result = core
            .permissions_set(json!({"approval_mode": mode}))
            .unwrap();
        assert_eq!(result["approval_mode"], mode);
        assert_eq!(core.permissions_get().unwrap(), result);
        let saved = Config::load(&config_path).unwrap();
        assert_eq!(saved.agent.approval_mode.as_str(), mode);
        let (edits, shell, plugins) = match mode {
            "acceptEdits" => (true, false, false),
            "dontAsk" | "auto" => (true, true, true),
            _ => (false, false, false),
        };
        assert_eq!(saved.policy.auto_approve_edits, edits);
        assert_eq!(saved.policy.auto_approve_shell, shell);
        assert_eq!(saved.policy.auto_approve_plugins, plugins);
        assert_eq!(
            core.tool_access(),
            if matches!(mode, "plan" | "read-only") {
                ToolAccess::ReadOnly
            } else {
                ToolAccess::Full
            }
        );
    }

    let error = core
        .permissions_set(json!({"approval_mode": "unknown"}))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
    assert_eq!(
        core.permissions_get().unwrap()["approval_mode"],
        "read-only"
    );
}

#[test]
fn auto_preserves_policy_flags_while_dont_ask_overrides_them() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("script.json"), r#"[{"text":"unused"}]"#).unwrap();
    let config_path = temp.path().join("kl.toml");
    std::fs::write(
        &config_path,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"

[policy]
auto_approve_edits = true
auto_approve_shell = false
auto_approve_plugins = true
"#,
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();

    {
        let (mut core, _) = new_test_core(config_path.clone(), home.path());
        core.handshaken = true;
        core.permissions_set(json!({"approval_mode": "auto"}))
            .unwrap();
        assert!(core.config.policy.auto_approve_edits);
        assert!(!core.config.policy.auto_approve_shell);
        assert!(core.config.policy.auto_approve_plugins);
        let effective = core.effective_policy_config();
        assert!(effective.auto_approve_edits);
        assert!(!effective.auto_approve_shell);
        assert!(effective.auto_approve_plugins);
    }

    {
        let (mut restarted, _) = new_test_core(config_path.clone(), home.path());
        restarted.handshaken = true;
        assert!(restarted.config.policy.auto_approve_edits);
        assert!(!restarted.config.policy.auto_approve_shell);
        assert!(restarted.config.policy.auto_approve_plugins);
        restarted
            .permissions_set(json!({"approval_mode": "dontAsk"}))
            .unwrap();
        assert!(restarted.config.policy.auto_approve_edits);
        assert!(restarted.config.policy.auto_approve_shell);
        assert!(restarted.config.policy.auto_approve_plugins);
    }
}

#[test]
fn permissions_and_reasoning_effort_survive_restart() {
    let temp = tempfile::tempdir().unwrap();
    let config_path = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    {
        let (mut core, _) = new_test_core(config_path.clone(), home.path());
        core.handshaken = true;
        assert_eq!(
            core.agent_config_get().unwrap()["reasoning_effort"],
            "default"
        );
        core.permissions_set(json!({"approval_mode": "auto"}))
            .unwrap();
        core.agent_config_set(json!({
            "reasoning_effort": "high",
            "web_search": false,
            "network_access": false,
            "output_verbosity": "concise",
            "reasoning_summary": "detailed",
            "memory_enabled": false,
            "plugins_enabled": false,
            "custom_instructions": "  be terse  ",
            "personal_style": "professional",
            "warmth": "low",
            "enthusiasm": "high",
            "emoji_usage": "less",
            "visual_answers": "off",
            "heading_style": "detailed",
            "quick_answers": false
        }))
        .unwrap();
    }

    let (mut restarted, _) = new_test_core(config_path, home.path());
    restarted.handshaken = true;
    assert_eq!(
        restarted.permissions_get().unwrap()["approval_mode"],
        "auto"
    );
    let agent = restarted.agent_config_get().unwrap();
    assert_eq!(agent["reasoning_effort"], "high");
    assert_eq!(agent["web_search"], false);
    assert_eq!(agent["network_access"], false);
    assert_eq!(agent["output_verbosity"], "concise");
    assert_eq!(agent["reasoning_summary"], "detailed");
    assert_eq!(agent["memory_enabled"], false);
    assert_eq!(agent["plugins_enabled"], false);
    assert_eq!(agent["custom_instructions"], "be terse");
    assert_eq!(agent["personal_style"], "professional");
    assert_eq!(agent["warmth"], "low");
    assert_eq!(agent["enthusiasm"], "high");
    assert_eq!(agent["emoji_usage"], "less");
    assert_eq!(agent["visual_answers"], "off");
    assert_eq!(agent["heading_style"], "detailed");
    assert_eq!(agent["quick_answers"], false);
    assert!(restarted.tools.get("web_fetch").is_none());
    assert!(restarted.tools.get("memory").is_none());
    assert!(restarted.effective_policy_config().deny_network);
    let error = restarted
        .agent_config_set(json!({"reasoning_effort": "extreme"}))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
}

#[test]
fn personalization_block_reflects_agent_settings() {
    let temp = tempfile::tempdir().unwrap();
    let config_path = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config_path, home.path());
    core.handshaken = true;
    core.agent_config_set(json!({
        "personal_style": "friendly",
        "warmth": "high",
        "enthusiasm": "low",
        "emoji_usage": "more",
        "visual_answers": "on",
        "heading_style": "concise",
        "quick_answers": false
    }))
    .unwrap();

    let block = core.personalization_block();
    assert!(block.contains("friendly"));
    assert!(block.contains("warm and supportive"));
    assert!(block.contains("enthusiasm understated"));
    assert!(block.contains("emoji"));
    assert!(block.contains("visual structure"));
    assert!(block.contains("headings and lists short"));
    assert!(!block.contains("general knowledge is sufficient"));
}

#[test]
fn session_compact_reuses_agent_compaction_and_keeps_tool_pairs() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let empty = core
        .session_compact(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(empty["omitted_messages"], 0);
    assert!(empty["estimated_tokens"].as_u64().unwrap() > 0);
    let tool_call = kl_provider::ToolCall {
        id: "latest-call".to_owned(),
        name: "read_file".to_owned(),
        arguments: r#"{"path":"README.md"}"#.to_owned(),
    };
    let mut messages = Vec::new();
    for round in 0..3 {
        messages.push(ChatMessage::user(format!("round {round}")));
        if round == 2 {
            messages.push(ChatMessage::assistant("", vec![tool_call.clone()]));
            messages.push(ChatMessage::tool("latest-call", "file contents"));
            messages.push(ChatMessage::assistant("latest answer", Vec::new()));
        } else {
            messages.push(ChatMessage::assistant(
                format!("answer {round}"),
                Vec::new(),
            ));
        }
    }
    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().messages = messages;
    }

    let compacted = core
        .session_compact(json!({"session_id": session_id}))
        .unwrap();
    assert!(compacted["omitted_messages"].as_u64().unwrap() <= 3);
    assert!(compacted["estimated_tokens"].as_u64().unwrap() > 0);
    assert_eq!(compacted["context_window"], 8192);
    assert!((compacted["compact_threshold"].as_f64().unwrap() - 0.8).abs() < 0.001);

    let history = {
        let sessions = core.sessions.lock().unwrap();
        sessions.get(&session_id).unwrap().messages.clone()
    };
    let tool_ids: Vec<String> = history
        .iter()
        .filter_map(|message| message.tool_call_id.clone())
        .collect();
    for call in history.iter().flat_map(|message| &message.tool_calls) {
        assert!(
            tool_ids.contains(&call.id),
            "tool call {} lost its result",
            call.id
        );
    }
    assert!(
        history
            .iter()
            .any(|message| message.text() == "latest answer")
    );
    let persisted = core.store.load(&session_id).unwrap();
    assert_eq!(persisted.messages.len(), history.len());
    let events = core.store.read_events(&session_id).unwrap();
    assert!(events.iter().any(|event| matches!(
        &event.event,
        CoreEvent::ContextCompacted {
            trigger,
            summary_used: false,
            ..
        } if trigger == "session.compact"
    )));

    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().active_turn = Some("turn-test".to_owned());
    }
    let active_error = core
        .session_compact(json!({"session_id": session_id}))
        .unwrap_err();
    assert_eq!(active_error.code, error_codes::TURN_IN_PROGRESS);

    let empty_home = tempfile::tempdir().unwrap();
    let (mut empty, _) = new_test_core(temp.path().join("empty.toml"), empty_home.path());
    empty.handshaken = true;
    let error = empty.session_compact(json!({})).unwrap_err();
    assert_eq!(error.code, error_codes::SESSION_NOT_FOUND);
}

struct RecapProvider {
    requests: Mutex<Vec<ChatRequest>>,
}

impl Provider for RecapProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(ChatOutcome {
            text: "## Goal\nFix the parser.\n\n## Verification\nTests pass.".to_owned(),
            tool_calls: Vec::new(),
            finish_reason: FinishReason::Stop,
            usage: Usage::default(),
        })
    }
}

#[test]
fn session_recap_summarizes_history_without_mutating_it() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    let provider = Arc::new(RecapProvider {
        requests: Mutex::new(Vec::new()),
    });
    core.router.register(metadata, provider.clone());
    let session_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let messages = vec![
        ChatMessage::user("fix the input parser"),
        ChatMessage::assistant_with_text("changed parser.rs", Vec::new()),
    ];
    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().messages = messages.clone();
    }

    let recap = core
        .session_recap(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(recap["messages"], 2);
    assert_eq!(recap["provider"], "scripted");
    assert_eq!(recap["model"], "scripted");
    assert!(
        recap["summary"]
            .as_str()
            .unwrap()
            .contains("Fix the parser")
    );
    assert_eq!(
        core.sessions
            .lock()
            .unwrap()
            .get(&session_id)
            .unwrap()
            .messages,
        messages
    );
    let requests = provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].system.contains("Summarize this coding session"));
    assert!(
        requests[0].messages[0]
            .text()
            .contains("fix the input parser")
    );
    assert!(requests[0].messages[0].text().contains("changed parser.rs"));
    drop(requests);

    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&session_id).unwrap().active_turn = Some("turn-test".to_owned());
    }
    let active = core
        .session_recap(json!({"session_id": session_id}))
        .unwrap_err();
    assert_eq!(active.code, error_codes::TURN_IN_PROGRESS);

    {
        let mut sessions = core.sessions.lock().unwrap();
        let state = sessions.get_mut(&session_id).unwrap();
        state.active_turn = None;
        state.messages.clear();
    }
    let empty = core
        .session_recap(json!({"session_id": session_id}))
        .unwrap_err();
    assert_eq!(empty.code, error_codes::INVALID_PARAMS);
}

#[test]
fn session_search_scans_live_and_persisted_sessions_with_filters_and_paging() {
    let temp = tempfile::tempdir().unwrap();
    let workspace_a = temp.path().join("workspace-a");
    let workspace_b = temp.path().join("workspace-b");
    std::fs::create_dir_all(&workspace_a).unwrap();
    std::fs::create_dir_all(&workspace_b).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let a_id = core
        .session_create(json!({"workspace": workspace_a.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    {
        let mut sessions = core.sessions.lock().unwrap();
        sessions.get_mut(&a_id).unwrap().messages = vec![
            ChatMessage::system("needle in system"),
            ChatMessage::user("alpha needle 中文片段"),
            ChatMessage::assistant_with_text("second NEEDLE reply", Vec::new()),
            ChatMessage {
                internal: true,
                ..ChatMessage::user("needle internal")
            },
            ChatMessage::tool("call-1", "needle tool"),
        ];
    }

    let b_id = core
        .session_create(json!({"workspace": workspace_b.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    {
        let mut data = core.store.load(&b_id).unwrap();
        data.messages = vec![
            serde_json::to_value(ChatMessage::user("beta needle context")).unwrap(),
            serde_json::to_value(ChatMessage::assistant_with_text(
                "β NEEDLE result",
                Vec::new(),
            ))
            .unwrap(),
        ];
        core.store.save(&data).unwrap();
        core.sessions.lock().unwrap().remove(&b_id);
    }

    let first = core
        .session_search(json!({"query": "needle", "limit": 2}))
        .unwrap();
    let first_matches = first["matches"].as_array().unwrap();
    assert_eq!(first_matches.len(), 2);
    assert!(first["next_cursor"].as_u64().is_some());
    let second = core
        .session_search(json!({
            "query": "needle",
            "limit": 2,
            "cursor": first["next_cursor"]
        }))
        .unwrap();
    assert_eq!(second["matches"].as_array().unwrap().len(), 2);
    assert!(second.get("next_cursor").is_none());
    let all: Vec<Value> = first_matches
        .iter()
        .chain(second["matches"].as_array().unwrap())
        .cloned()
        .collect();
    assert!(all.iter().any(|hit| hit["session_id"] == a_id));
    assert!(all.iter().any(|hit| hit["session_id"] == b_id));
    assert!(all.iter().all(|hit| {
        let snippet = hit["snippet"].as_str().unwrap();
        let start = hit["match_start"].as_u64().unwrap() as usize;
        let end = hit["match_end"].as_u64().unwrap() as usize;
        snippet[start..end].eq_ignore_ascii_case("needle")
            && !snippet.contains("internal")
            && !snippet.contains("tool")
            && !snippet.contains("system")
    }));
    assert!(all.iter().any(|hit| {
        hit["snippet"]
            .as_str()
            .is_some_and(|snippet| snippet.contains("中文片段"))
    }));

    let workspace_hits = core
        .session_search(json!({
            "query": "needle",
            "workspace": workspace_a.to_string_lossy(),
            "limit": 10
        }))
        .unwrap();
    assert_eq!(workspace_hits["matches"].as_array().unwrap().len(), 2);
    assert!(
        workspace_hits["matches"]
            .as_array()
            .unwrap()
            .iter()
            .all(|hit| hit["session_id"] == a_id)
    );

    let explicit = core
        .session_search(json!({"query": "needle", "session_id": b_id, "limit": 10}))
        .unwrap();
    assert_eq!(explicit["matches"].as_array().unwrap().len(), 2);
    assert!(
        explicit["matches"]
            .as_array()
            .unwrap()
            .iter()
            .all(|hit| hit["session_id"] == b_id)
    );

    core.session_archive(json!({"session_id": b_id, "archived": true}))
        .unwrap();
    let active = core
        .session_search(json!({"query": "needle", "limit": 10}))
        .unwrap();
    assert_eq!(active["matches"].as_array().unwrap().len(), 2);
    assert!(
        active["matches"]
            .as_array()
            .unwrap()
            .iter()
            .all(|hit| hit["session_id"] == a_id)
    );
    let archived = core
        .session_search(json!({"query": "needle", "archived": true, "limit": 10}))
        .unwrap();
    assert_eq!(archived["matches"].as_array().unwrap().len(), 2);
    assert!(
        archived["matches"]
            .as_array()
            .unwrap()
            .iter()
            .all(|hit| hit["session_id"] == b_id)
    );

    let empty = core.session_search(json!({"query": "   "})).unwrap_err();
    assert_eq!(empty.code, error_codes::INVALID_PARAMS);
}

#[test]
fn session_search_persists_reuses_and_rebuilds_the_index() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let session_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    {
        let mut data = core.store.load(&session_id).unwrap();
        data.messages
            .push(serde_json::to_value(ChatMessage::user("first indexed needle")).unwrap());
        core.store.save(&data).unwrap();
        core.sessions.lock().unwrap().remove(&session_id);
    }

    let first = core
        .session_search(json!({"query": "needle", "session_id": session_id}))
        .unwrap();
    assert_eq!(first["matches"].as_array().unwrap().len(), 1);
    let index_path = home.path().join("session_search_index.json");
    let indexed: Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
    assert_eq!(indexed["version"], 1);
    assert_eq!(indexed["sessions"][&session_id]["readable"], true);

    std::fs::write(&index_path, serde_json::to_vec_pretty(&indexed).unwrap()).unwrap();
    let before_reuse = std::fs::read(&index_path).unwrap();
    let reused = core
        .session_search(json!({"query": "needle", "session_id": session_id}))
        .unwrap();
    assert_eq!(reused["matches"].as_array().unwrap().len(), 1);
    assert_eq!(std::fs::read(&index_path).unwrap(), before_reuse);

    {
        let mut data = core.store.load(&session_id).unwrap();
        data.messages.push(
            serde_json::to_value(ChatMessage::assistant_with_text(
                "fresh rollup needle",
                Vec::new(),
            ))
            .unwrap(),
        );
        core.store.save(&data).unwrap();
    }
    let rebuilt = core
        .session_search(json!({"query": "rollup", "session_id": session_id}))
        .unwrap();
    assert_eq!(rebuilt["matches"].as_array().unwrap().len(), 1);
    let updated: Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
    assert_eq!(
        updated["sessions"][&session_id]["messages"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_ne!(std::fs::read(&index_path).unwrap(), before_reuse);
}

#[test]
fn session_search_rebuilds_corrupt_or_outdated_index_without_breaking_resume() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let session_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    {
        let mut data = core.store.load(&session_id).unwrap();
        data.messages.push(
            serde_json::to_value(ChatMessage::assistant_with_text(
                "recoverable needle",
                Vec::new(),
            ))
            .unwrap(),
        );
        core.store.save(&data).unwrap();
        core.sessions.lock().unwrap().remove(&session_id);
    }

    let index_path = home.path().join("session_search_index.json");
    std::fs::write(&index_path, b"{not-json").unwrap();
    let resumed = core
        .session_resume(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(resumed["session_id"], session_id);
    core.sessions.lock().unwrap().remove(&session_id);

    let rebuilt = core
        .session_search(json!({"query": "needle", "session_id": session_id}))
        .unwrap();
    assert_eq!(rebuilt["matches"].as_array().unwrap().len(), 1);
    let valid: Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
    assert_eq!(valid["version"], 1);

    let mut outdated = valid;
    outdated["version"] = json!(999);
    std::fs::write(&index_path, serde_json::to_vec(&outdated).unwrap()).unwrap();
    let rebuilt = core
        .session_search(json!({"query": "needle", "session_id": session_id}))
        .unwrap();
    assert_eq!(rebuilt["matches"].as_array().unwrap().len(), 1);
    let refreshed: Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
    assert_eq!(refreshed["version"], 1);
}

#[test]
fn session_search_index_tracks_archive_delete_and_skips_ephemeral_sessions() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let persisted_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    {
        let mut data = core.store.load(&persisted_id).unwrap();
        data.messages
            .push(serde_json::to_value(ChatMessage::user("persisted needle")).unwrap());
        core.store.save(&data).unwrap();
        core.sessions.lock().unwrap().remove(&persisted_id);
    }
    let ephemeral_id = core
        .session_create(json!({
            "workspace": workspace.to_string_lossy(),
            "ephemeral": true
        }))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    core.sessions
        .lock()
        .unwrap()
        .get_mut(&ephemeral_id)
        .unwrap()
        .messages
        .push(ChatMessage::user("ephemeral needle"));

    let active = core
        .session_search(json!({"query": "needle", "limit": 10}))
        .unwrap();
    assert_eq!(active["matches"].as_array().unwrap().len(), 1);
    assert_eq!(active["matches"][0]["session_id"], persisted_id);
    let ephemeral = core
        .session_search(json!({"query": "needle", "session_id": ephemeral_id}))
        .unwrap();
    assert_eq!(ephemeral["matches"].as_array().unwrap().len(), 1);

    let index_path = home.path().join("session_search_index.json");
    let index_text = std::fs::read_to_string(&index_path).unwrap();
    assert!(!index_text.contains(&ephemeral_id));
    assert!(!index_text.contains("ephemeral needle"));

    core.session_archive(json!({"session_id": persisted_id, "archived": true}))
        .unwrap();
    let active = core
        .session_search(json!({"query": "persisted", "limit": 10}))
        .unwrap();
    assert!(active["matches"].as_array().unwrap().is_empty());
    let archived = core
        .session_search(json!({"query": "persisted", "archived": true, "limit": 10}))
        .unwrap();
    assert_eq!(archived["matches"].as_array().unwrap().len(), 1);
    let indexed: Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
    assert_eq!(indexed["sessions"][&persisted_id]["archived"], true);

    core.session_delete(json!({"session_id": persisted_id}))
        .unwrap();
    let deleted = core
        .session_search(json!({"query": "persisted", "archived": true, "limit": 10}))
        .unwrap();
    assert!(deleted["matches"].as_array().unwrap().is_empty());
    let indexed: Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
    assert!(indexed["sessions"].get(&persisted_id).is_none());
}

#[test]
fn session_search_rpc_dispatches_and_rejects_empty_queries() {
    let home = tempfile::tempdir().unwrap();
    let output = serve(
        r#"{"jsonrpc":"2.0","id":1,"method":"kl.handshake","params":{"client_name":"test","client_version":"0.1.0","protocol_versions":[1]}}
{"jsonrpc":"2.0","id":2,"method":"session.search","params":{"query":"   "}}
"#,
        None,
        home.path().to_path_buf(),
    );
    assert_eq!(output.len(), 2);
    assert_eq!(
        output[1]["error"]["code"],
        error_codes::INVALID_PARAMS,
        "{:?}",
        output[1]
    );
}

#[test]
fn install_metadata_keeps_a_stable_installation_id() {
    let temp = tempfile::tempdir().unwrap();
    write_install_metadata(temp.path());
    let first = std::fs::read_to_string(temp.path().join("installation_id")).unwrap();
    assert_eq!(first.len(), 36);

    let version: Value =
        serde_json::from_str(&std::fs::read_to_string(temp.path().join("version.json")).unwrap())
            .unwrap();
    assert_eq!(version["version"], CORE_VERSION);
    assert_eq!(version["protocol"], PROTOCOL_VERSION);
    assert_eq!(version["event_schema"], EVENT_SCHEMA_VERSION);

    write_install_metadata(temp.path());
    assert_eq!(
        std::fs::read_to_string(temp.path().join("installation_id")).unwrap(),
        first
    );
}

#[test]
fn workspace_init_creates_without_overwriting_and_rejects_escape() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    let nested = workspace.join("nested");
    let outside = temp.path().join("outside");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let config = command_config(temp.path());
    let config_path = config.clone();
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    core.session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();

    let created = core
        .workspace_init(json!({"path": "nested", "force": false}))
        .unwrap();
    assert_eq!(created["created"], true);
    let agents_path = PathBuf::from(created["path"].as_str().unwrap());
    assert!(agents_path.is_file());
    std::fs::write(&agents_path, "keep me").unwrap();

    let existing = core
        .workspace_init(json!({"path": "nested", "force": false}))
        .unwrap();
    assert_eq!(existing["created"], false);
    assert_eq!(std::fs::read_to_string(&agents_path).unwrap(), "keep me");

    let forced = core
        .workspace_init(json!({"path": "nested", "force": true}))
        .unwrap();
    assert_eq!(forced["created"], true);
    assert!(
        std::fs::read_to_string(&agents_path)
            .unwrap()
            .starts_with("# AGENTS.md")
    );

    let error = core
        .workspace_init(json!({"path": outside.to_string_lossy()}))
        .unwrap_err();
    assert_eq!(error.code, error_codes::POLICY_DENIED);
    assert!(!outside.join("AGENTS.md").exists());

    let standalone_home = tempfile::tempdir().unwrap();
    let (mut standalone, _) = new_test_core(config_path, standalone_home.path());
    standalone.handshaken = true;
    let initialized = standalone
        .workspace_init(json!({"path": workspace.to_string_lossy()}))
        .unwrap();
    assert_eq!(initialized["created"], true);
    assert!(workspace.join("AGENTS.md").is_file());
}

#[cfg(unix)]
#[test]
fn workspace_init_rejects_agents_symlink() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let outside = temp.path().join("outside.md");
    std::fs::write(&outside, "outside").unwrap();
    symlink(&outside, workspace.join("AGENTS.md")).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    core.session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();

    let error = core.workspace_init(json!({"force": true})).unwrap_err();
    assert_eq!(error.code, error_codes::POLICY_DENIED);
    assert_eq!(std::fs::read_to_string(outside).unwrap(), "outside");
}

#[test]
fn review_run_finds_fixture_rules_without_a_provider() {
    let temp = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workspace = temp.path().join("repo");
    copy_dir(&root.join("tests/fixtures/review-repo/base"), &workspace);
    test_git(&workspace, &["init"]);
    test_git(&workspace, &["add", "."]);
    test_git(&workspace, &["commit", "-m", "base"]);
    copy_dir(&root.join("tests/fixtures/review-repo/changed"), &workspace);
    let home = tempfile::tempdir().unwrap();
    let escaped = workspace.to_string_lossy().replace('\\', "\\\\");
    let input = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"kl.handshake\",\"params\":{{\"client_name\":\"test\",\"client_version\":\"0.1.0\",\"protocol_versions\":[1]}}}}\n\
             {{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"review.run\",\"params\":{{\"workspace\":\"{escaped}\",\"mode\":\"strict\"}}}}\n"
    );
    let output = serve(&input, None, home.path().to_path_buf());
    let review = output.iter().find(|value| value["id"] == 2).unwrap();
    let rules: Vec<&str> = review["result"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["rule"].as_str().unwrap())
        .collect();
    for expected in [
        "debug-unwrap",
        "secret-openai",
        "missing-test",
        "cross-file-command-injection",
        "llm-review-unavailable",
    ] {
        assert!(
            rules.contains(&expected),
            "missing {expected}; got {rules:?}"
        );
    }
}

#[test]
fn rewind_from_a_user_message_truncates_and_hides_the_old_branch() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({"session_id": session_id, "prompt": "first"}))
        .unwrap();
    wait_for_threads(&mut core);
    let first_user_seq = core
        .store
        .read_events(&session_id)
        .unwrap()
        .iter()
        .find_map(|stored| match &stored.event {
            CoreEvent::UserMessage { text, .. } if text == "first" => Some(stored.seq),
            _ => None,
        })
        .expect("first user event");

    core.turn_start(json!({"session_id": session_id, "prompt": "second"}))
        .unwrap();
    wait_for_threads(&mut core);

    let started = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "again",
            "rewind_from_seq": first_user_seq,
        }))
        .unwrap();
    assert!(started["turn_id"].as_str().is_some());
    wait_for_threads(&mut core);

    let history = core
        .session_history(json!({"session_id": session_id}))
        .unwrap();
    let entries = history["messages"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "{history}");
    assert_eq!(entries[0]["role"], "user");
    assert_eq!(entries[0]["text"], "again");
    assert_eq!(entries[1]["role"], "assistant");

    let events = core.store.read_events(&session_id).unwrap();
    assert!(events.iter().any(|stored| matches!(
        &stored.event,
        CoreEvent::ConversationRewound { from_seq } if *from_seq == first_user_seq
    )));
    // The old branch stays on disk for audit; the marker hides it.
    assert!(events.iter().any(|stored| matches!(
        &stored.event,
        CoreEvent::UserMessage { text, .. } if text == "second"
    )));

    let audit = core.audit_tail(json!({ "limit": 20 })).unwrap();
    let expected = first_user_seq.to_string();
    assert!(audit["records"].as_array().unwrap().iter().any(|record| {
        record["tool"].as_str() == Some("session")
            && record["action"].as_str() == Some("rewind")
            && record["resource"].as_str() == Some(expected.as_str())
    }));
}

#[test]
fn rewind_rejects_events_that_are_not_live_user_messages() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({"session_id": session_id, "prompt": "hello"}))
        .unwrap();
    wait_for_threads(&mut core);

    let events = core.store.read_events(&session_id).unwrap();
    let started_seq = events
        .iter()
        .find(|stored| matches!(stored.event, CoreEvent::TurnStarted { .. }))
        .map(|stored| stored.seq)
        .expect("turn.started event");

    let not_user = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "rewrite",
            "rewind_from_seq": started_seq,
        }))
        .unwrap_err();
    assert_eq!(not_user.code, error_codes::INVALID_PARAMS);

    let missing = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "rewrite",
            "rewind_from_seq": 9999,
        }))
        .unwrap_err();
    assert_eq!(missing.code, error_codes::INVALID_PARAMS);
}

#[test]
fn rewind_validation_failure_writes_no_audit() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({"session_id": session_id, "prompt": "hello"}))
        .unwrap();
    wait_for_threads(&mut core);

    let events = core.store.read_events(&session_id).unwrap();
    let started_seq = events
        .iter()
        .find(|stored| matches!(stored.event, CoreEvent::TurnStarted { .. }))
        .map(|stored| stored.seq)
        .expect("turn.started event");
    let error = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "rewrite",
            "rewind_from_seq": started_seq,
        }))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);

    let audit = core.audit_tail(json!({ "limit": 20 })).unwrap();
    assert!(
        !audit["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|record| record["action"].as_str() == Some("rewind"))
    );
}

#[test]
fn live_events_hide_rewound_intervals_but_keep_markers() {
    let user = |seq: u64, text: &str| StoredSessionEvent {
        seq,
        at: format!("t{seq}"),
        event: CoreEvent::UserMessage {
            turn_id: format!("turn-{seq}"),
            text: text.to_owned(),
            attachments: Vec::new(),
        },
    };
    let marker = |seq: u64, from_seq: u64| StoredSessionEvent {
        seq,
        at: format!("t{seq}"),
        event: CoreEvent::ConversationRewound { from_seq },
    };
    let events = vec![
        user(1, "old"),
        marker(2, 1),
        user(3, "dropped"),
        marker(4, 3),
        user(5, "kept"),
    ];
    let live: Vec<u64> = live_events(events).iter().map(|event| event.seq).collect();
    assert_eq!(live, vec![2, 4, 5]);
}

#[test]
fn build_session_history_pairs_retained_user_messages_with_newest_events() {
    let message = |role: &str, text: &str| json!({"role": role, "content": text});
    let messages = vec![
        message("user", "kept question"),
        message("assistant", "answer"),
    ];
    let events = vec![
        StoredSessionEvent {
            seq: 1,
            at: "t1".to_owned(),
            event: CoreEvent::UserMessage {
                turn_id: "old".to_owned(),
                text: "compacted question".to_owned(),
                attachments: Vec::new(),
            },
        },
        StoredSessionEvent {
            seq: 2,
            at: "t2".to_owned(),
            event: CoreEvent::TurnDelta {
                turn_id: "old".to_owned(),
                text: "old answer".to_owned(),
            },
        },
        StoredSessionEvent {
            seq: 3,
            at: "t3".to_owned(),
            event: CoreEvent::UserMessage {
                turn_id: "new".to_owned(),
                text: "kept question".to_owned(),
                attachments: Vec::new(),
            },
        },
        StoredSessionEvent {
            seq: 4,
            at: "t4".to_owned(),
            event: CoreEvent::TurnDelta {
                turn_id: "new".to_owned(),
                text: "answer".to_owned(),
            },
        },
    ];
    let entries = build_session_history(&messages, &events);
    let user = entries
        .iter()
        .find(|entry| entry.role == "user")
        .expect("user entry");
    assert_eq!(user.seq, Some(3));
    assert_eq!(user.text, "kept question");
}

#[test]
fn turn_start_records_one_user_message_before_the_agent_starts() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({"session_id": session_id, "prompt": "hello"}))
        .unwrap();
    wait_for_threads(&mut core);

    let events = core.store.read_events(&session_id).unwrap();
    let user_messages: Vec<_> = events
        .iter()
        .filter_map(|stored| match &stored.event {
            CoreEvent::UserMessage { turn_id, text, .. } => Some((stored.seq, turn_id, text)),
            _ => None,
        })
        .collect();
    assert_eq!(user_messages.len(), 1);
    assert_eq!(user_messages[0].2, "hello");
    let started_seq = events
        .iter()
        .find(|stored| {
            matches!(
                &stored.event,
                CoreEvent::TurnStarted { turn_id } if turn_id == user_messages[0].1
            )
        })
        .map(|stored| stored.seq)
        .expect("matching turn.started event");
    assert!(user_messages[0].0 < started_seq);
}

#[test]
fn turn_start_loads_session_from_disk() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let session_id = {
        let (mut core, _) = new_test_core(config.clone(), home.path());
        core.handshaken = true;
        let created = core
            .session_create(json!({"workspace": workspace.to_string_lossy()}))
            .unwrap();
        created["session_id"].as_str().unwrap().to_owned()
    };

    let (mut restarted, _) = new_test_core(config, home.path());
    restarted.handshaken = true;
    assert!(
        !restarted
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains_key(&session_id),
        "session should only exist on disk after restart"
    );
    let missing = restarted
        .turn_start(json!({"session_id": "missing-session", "prompt": "hello"}))
        .unwrap_err();
    assert_eq!(missing.code, error_codes::SESSION_NOT_FOUND);

    let started = restarted
        .turn_start(json!({"session_id": session_id, "prompt": "hello"}))
        .unwrap();
    assert_eq!(started["provider"], "scripted");
    assert_eq!(started["model"], "scripted");
    assert!(started["turn_id"].as_str().is_some_and(|id| !id.is_empty()));
    wait_for_threads(&mut restarted);

    let events = restarted.store.read_events(&session_id).unwrap();
    assert!(
        events.iter().any(|stored| matches!(
            &stored.event,
            CoreEvent::UserMessage { text, .. } if text == "hello"
        )),
        "turn.start should load the session from disk and record the user message"
    );
}

#[test]
fn session_history_uses_raw_user_text_reasoning_and_tool_details() {
    let messages = vec![
        json!({
            "role": "user",
            "content": [{"type": "text", "data": "skills\nOriginal prompt"}]
        }),
        json!({
            "role": "assistant",
            "content": [],
            "tool_calls": [{"id": "call-1", "name": "read_file", "arguments": "{}"}]
        }),
        json!({
            "role": "tool",
            "tool_call_id": "call-1",
            "content": [{"type": "text", "data": "file text"}]
        }),
        json!({
            "role": "assistant",
            "content": [{"type": "text", "data": "done"}]
        }),
    ];
    let event = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let events = vec![
        event(
            1,
            CoreEvent::UserMessage {
                turn_id: "turn-1".to_owned(),
                text: "Original prompt".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            2,
            CoreEvent::TurnStarted {
                turn_id: "turn-1".to_owned(),
            },
        ),
        event(
            3,
            CoreEvent::TurnReasoning {
                turn_id: "turn-1".to_owned(),
                text: "Check ".to_owned(),
            },
        ),
        event(
            4,
            CoreEvent::TurnReasoning {
                turn_id: "turn-1".to_owned(),
                text: "files.".to_owned(),
            },
        ),
        event(
            5,
            CoreEvent::ToolStarted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "read_file".to_owned(),
                args: json!({"path": "a.txt"}),
            },
        ),
        event(
            6,
            CoreEvent::ToolCompleted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "read_file".to_owned(),
                ok: true,
                summary: "read a file".to_owned(),
                output: Some("file text".to_owned()),
                diff: Some("+new".to_owned()),
            },
        ),
        event(
            7,
            CoreEvent::TurnDelta {
                turn_id: "turn-1".to_owned(),
                text: "done".to_owned(),
            },
        ),
        event(
            8,
            CoreEvent::TurnCompleted {
                turn_id: "turn-1".to_owned(),
                status: "completed".to_owned(),
                text: "done".to_owned(),
                input_tokens: 1,
                output_tokens: 1,
                cost_usd: None,
            },
        ),
    ];

    let history = build_session_history(&messages, &events);
    assert_eq!(history.len(), 3);
    assert_eq!(history[0].role, "user");
    assert_eq!(history[0].text, "Original prompt");
    assert_eq!(history[0].seq, Some(1));
    assert_eq!(history[1].role, "tool");
    assert_eq!(history[1].seq, Some(6));
    let tool = history[1].tool.as_ref().unwrap();
    assert_eq!(tool.output.as_deref(), Some("file text"));
    assert_eq!(tool.diff.as_deref(), Some("+new"));
    assert_eq!(history[2].role, "assistant");
    assert_eq!(history[2].seq, Some(7));
    assert_eq!(history[2].reasoning.as_deref(), Some("Check files."));
}

#[test]
fn typed_session_items_preserve_order_payloads_and_metadata() {
    use kl_protocol::SessionItemStatus;
    use kl_protocol::exec::{CommandExecutionStatus, PatchApplyStatus, TurnItemDetails};

    let messages = vec![
        json!({"role":"user","content":[{"type":"text","data":"fix it"}]}),
        json!({
            "role": "assistant",
            "content": [],
            "tool_calls": [{"id": "call-1", "name": "shell", "arguments": "{}"}]
        }),
        json!({
            "role": "tool",
            "tool_call_id": "call-1",
            "content": [{"type":"text","data":"hi\n"}]
        }),
        json!({"role":"assistant","content":[{"type":"text","data":"done"}]}),
    ];
    let event = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let diff = "--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1 @@\n+hi\n--- a/old.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-hi\n";
    let events = vec![
        event(
            1,
            CoreEvent::UserMessage {
                turn_id: "turn-1".to_owned(),
                text: "fix it".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            2,
            CoreEvent::TurnStarted {
                turn_id: "turn-1".to_owned(),
            },
        ),
        event(
            3,
            CoreEvent::TurnReasoning {
                turn_id: "turn-1".to_owned(),
                text: "checking".to_owned(),
            },
        ),
        event(
            4,
            CoreEvent::ToolStarted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                args: json!({"command": "printf hi"}),
            },
        ),
        event(
            5,
            CoreEvent::ToolOutput {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                stream: "stdout".to_owned(),
                chunk: "hi\n".to_owned(),
            },
        ),
        event(
            6,
            CoreEvent::ToolCompleted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                ok: true,
                summary: "exit 0 in 2 ms".to_owned(),
                output: Some("hi\n".to_owned()),
                diff: Some(diff.to_owned()),
            },
        ),
        event(
            7,
            CoreEvent::TurnDelta {
                turn_id: "turn-1".to_owned(),
                text: "done".to_owned(),
            },
        ),
        event(
            8,
            CoreEvent::TurnCompleted {
                turn_id: "turn-1".to_owned(),
                status: "completed".to_owned(),
                text: "done".to_owned(),
                input_tokens: 1,
                output_tokens: 1,
                cost_usd: None,
            },
        ),
        event(
            9,
            CoreEvent::SandboxViolation {
                turn_id: "turn-1".to_owned(),
                call_id: "call-1".to_owned(),
                kind: "write".to_owned(),
                resource: "secret".to_owned(),
                message: "write denied".to_owned(),
            },
        ),
        event(
            10,
            CoreEvent::ContextCompacted {
                trigger: "session.compact".to_owned(),
                omitted_messages: 4,
                estimated_tokens: 120,
                summary_used: true,
                summary: Some("summary".to_owned()),
            },
        ),
    ];

    let items = build_session_items("session-1", &messages, &events);
    let types = items
        .iter()
        .map(|item| match item.payload {
            TurnItemDetails::UserMessage(_) => "user_message",
            TurnItemDetails::AgentMessage(_) => "agent_message",
            TurnItemDetails::HookPrompt(_) => "hook_prompt",
            TurnItemDetails::Reasoning(_) => "reasoning",
            TurnItemDetails::WebSearch(_) => "web_search",
            TurnItemDetails::ImageView(_) => "image_view",
            TurnItemDetails::McpToolCall(_) => "mcp_tool_call",
            TurnItemDetails::CommandExecution(_) => "command_execution",
            TurnItemDetails::FileChange(_) => "file_change",
            TurnItemDetails::ToolCall(_) => "tool_call",
            TurnItemDetails::Error(_) => "error",
            TurnItemDetails::ContextCompaction(_) => "context_compaction",
            TurnItemDetails::SubagentActivity(_) => "subagent_activity",
            TurnItemDetails::Plan(_) => "plan",
            TurnItemDetails::PlanUpdate(_) => "plan_update",
        })
        .collect::<Vec<_>>();
    assert_eq!(
        types,
        vec![
            "user_message",
            "reasoning",
            "command_execution",
            "file_change",
            "agent_message",
            "error",
            "context_compaction"
        ]
    );
    assert!(items.iter().all(|item| item.session_id == "session-1"));
    assert!(items.iter().all(|item| item.revision >= 1));
    assert!(items.iter().all(|item| item.created_at.is_some()));
    assert_eq!(items[1].status, SessionItemStatus::Completed);
    assert_eq!(items[4].turn_id.as_deref(), Some("turn-1"));
    assert_eq!(items[4].revision, 2);
    match &items[2].payload {
        TurnItemDetails::CommandExecution(command) => {
            assert_eq!(items[2].seq, Some(4));
            assert_eq!(command.command, "printf hi");
            assert_eq!(command.aggregated_output, "hi\n");
            assert_eq!(command.exit_code, Some(0));
            assert_eq!(command.status, CommandExecutionStatus::Completed);
        }
        other => panic!("expected command item, got {other:?}"),
    }
    match &items[3].payload {
        TurnItemDetails::FileChange(change) => {
            assert_eq!(change.status, PatchApplyStatus::Completed);
            assert_eq!(change.changes.len(), 2);
            assert_eq!(change.diff.as_deref(), Some(diff));
        }
        other => panic!("expected file change item, got {other:?}"),
    }
    match &items[6].payload {
        TurnItemDetails::ContextCompaction(compaction) => {
            assert_eq!(compaction.omitted_messages, 4);
            assert_eq!(compaction.estimated_tokens, 120);
            assert!(compaction.summary_used);
        }
        other => panic!("expected compaction item, got {other:?}"),
    }
}

#[test]
fn typed_session_items_project_hosted_web_search_lifecycle() {
    use kl_protocol::SessionItemStatus;
    use kl_protocol::exec::{TurnItemDetails, WebSearchStatus};

    let events = vec![
        StoredSessionEvent {
            seq: 1,
            at: "2026-10-26T00:00:01.000Z".to_owned(),
            event: CoreEvent::TurnStarted {
                turn_id: "turn-1".to_owned(),
            },
        },
        StoredSessionEvent {
            seq: 2,
            at: "2026-10-26T00:00:02.000Z".to_owned(),
            event: CoreEvent::WebSearch {
                turn_id: "turn-1".to_owned(),
                call_id: "ws-1".to_owned(),
                status: WebSearchStatus::InProgress,
                query: None,
            },
        },
        StoredSessionEvent {
            seq: 3,
            at: "2026-10-26T00:00:03.000Z".to_owned(),
            event: CoreEvent::WebSearch {
                turn_id: "turn-1".to_owned(),
                call_id: "ws-1".to_owned(),
                status: WebSearchStatus::Completed,
                query: Some("rust news".to_owned()),
            },
        },
        StoredSessionEvent {
            seq: 4,
            at: "2026-10-26T00:00:04.000Z".to_owned(),
            event: CoreEvent::TurnCompleted {
                turn_id: "turn-1".to_owned(),
                status: "completed".to_owned(),
                text: "answer".to_owned(),
                input_tokens: 1,
                output_tokens: 1,
                cost_usd: None,
            },
        },
    ];

    let items = build_session_items("session-1", &[], &events);
    let search = items
        .iter()
        .find(|item| matches!(item.payload, TurnItemDetails::WebSearch(_)))
        .expect("web search item");
    assert_eq!(search.item_id, "item_web_search_77732d31");
    assert_eq!(search.turn_id.as_deref(), Some("turn-1"));
    assert_eq!(search.seq, Some(2));
    assert_eq!(search.status, SessionItemStatus::Completed);
    assert_eq!(search.revision, 2);
    assert_eq!(
        search.created_at.as_deref(),
        Some("2026-10-26T00:00:02.000Z")
    );
    assert_eq!(
        search.updated_at.as_deref(),
        Some("2026-10-26T00:00:03.000Z")
    );
    match &search.payload {
        TurnItemDetails::WebSearch(payload) => {
            assert_eq!(payload.query, "rust news");
            assert_eq!(payload.status, WebSearchStatus::Completed);
        }
        other => panic!("expected web search, got {other:?}"),
    }
}

#[test]
fn typed_session_items_include_live_turn_events_without_a_snapshot() {
    use kl_protocol::SessionItemStatus;
    use kl_protocol::exec::TurnItemDetails;

    let event = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let events = vec![
        event(
            1,
            CoreEvent::UserMessage {
                turn_id: "turn-live".to_owned(),
                text: "inspect".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            2,
            CoreEvent::TurnStarted {
                turn_id: "turn-live".to_owned(),
            },
        ),
        event(
            3,
            CoreEvent::TurnReasoning {
                turn_id: "turn-live".to_owned(),
                text: "thinking".to_owned(),
            },
        ),
        event(
            4,
            CoreEvent::TurnDelta {
                turn_id: "turn-live".to_owned(),
                text: "partial".to_owned(),
            },
        ),
        event(
            5,
            CoreEvent::ToolStarted {
                turn_id: "turn-live".to_owned(),
                call_id: "call-live".to_owned(),
                name: "read_file".to_owned(),
                args: json!({"path": "src/lib.rs"}),
            },
        ),
        event(
            6,
            CoreEvent::ToolOutput {
                turn_id: "turn-live".to_owned(),
                call_id: "call-live".to_owned(),
                stream: "stdout".to_owned(),
                chunk: "partial output".to_owned(),
            },
        ),
    ];

    let items = build_session_items("session-live", &[], &events);
    assert_eq!(items.len(), 4);
    assert_eq!(items[0].status, SessionItemStatus::Completed);
    assert!(
        items[1..]
            .iter()
            .all(|item| item.status == SessionItemStatus::InProgress)
    );
    assert_eq!(items[0].seq, Some(1));
    assert_eq!(items[1].seq, Some(3));
    assert_eq!(items[2].seq, Some(4));
    assert_eq!(items[3].seq, Some(5));
    match &items[3].payload {
        TurnItemDetails::ToolCall(call) => {
            assert_eq!(call.tool, "read_file");
            assert_eq!(call.output.as_deref(), Some("partial output"));
            assert!(call.arguments.is_some());
        }
        other => panic!("expected live tool call, got {other:?}"),
    }
}

#[test]
fn typed_session_items_pair_multiple_turns_without_duplicate_ids() {
    let messages = vec![
        json!({"role":"user","content":[{"type":"text","data":"one"}]}),
        json!({"role":"assistant","content":[{"type":"text","data":"first"}]}),
        json!({"role":"user","content":[{"type":"text","data":"two"}]}),
        json!({"role":"assistant","content":[{"type":"text","data":"second"}]}),
    ];
    let event = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let mut events = Vec::new();
    for (turn_id, prompt, reply, base) in [
        ("turn-1", "one", "first", 1_u64),
        ("turn-2", "two", "second", 5_u64),
    ] {
        events.push(event(
            base,
            CoreEvent::UserMessage {
                turn_id: turn_id.to_owned(),
                text: prompt.to_owned(),
                attachments: Vec::new(),
            },
        ));
        events.push(event(
            base + 1,
            CoreEvent::TurnStarted {
                turn_id: turn_id.to_owned(),
            },
        ));
        events.push(event(
            base + 2,
            CoreEvent::TurnDelta {
                turn_id: turn_id.to_owned(),
                text: reply.to_owned(),
            },
        ));
        events.push(event(
            base + 3,
            CoreEvent::TurnCompleted {
                turn_id: turn_id.to_owned(),
                status: "completed".to_owned(),
                text: reply.to_owned(),
                input_tokens: 1,
                output_tokens: 1,
                cost_usd: None,
            },
        ));
    }

    let items = build_session_items("session-1", &messages, &events);
    assert_eq!(items.len(), 4);
    let ids = items
        .iter()
        .map(|item| item.item_id.as_str())
        .collect::<Vec<_>>();
    assert!(
        ids.iter().enumerate().all(|(index, id)| {
            ids.iter()
                .enumerate()
                .all(|(other, candidate)| index == other || id != candidate)
        }),
        "item ids must be unique: {ids:?}"
    );
    assert_eq!(items[1].turn_id.as_deref(), Some("turn-1"));
    assert_eq!(items[3].turn_id.as_deref(), Some("turn-2"));
    assert_eq!(items[1].seq, Some(3));
    assert_eq!(items[3].seq, Some(7));
    assert!(matches!(
        &items[3].payload,
        kl_protocol::exec::TurnItemDetails::AgentMessage(message) if message.text == "second"
    ));
}

#[test]
fn typed_session_items_project_plan_updates_and_hide_control_tool() {
    use kl_protocol::exec::{PlanItemArg, StepStatus, TurnItemDetails, UpdatePlanArgs};

    let make = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let update = UpdatePlanArgs {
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
    };
    let events = vec![
        make(
            1,
            CoreEvent::UserMessage {
                turn_id: "turn-1".to_owned(),
                text: "run the plan".to_owned(),
                attachments: Vec::new(),
            },
        ),
        make(
            2,
            CoreEvent::TurnStarted {
                turn_id: "turn-1".to_owned(),
            },
        ),
        make(
            3,
            CoreEvent::ToolStarted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-plan".to_owned(),
                name: "update_plan".to_owned(),
                args: json!({"plan": []}),
            },
        ),
        make(
            4,
            CoreEvent::PlanUpdated {
                turn_id: "turn-1".to_owned(),
                explanation: update.explanation.clone(),
                plan: update.plan.clone(),
            },
        ),
        make(
            5,
            CoreEvent::ToolCompleted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-plan".to_owned(),
                name: "update_plan".to_owned(),
                ok: true,
                summary: "Plan updated".to_owned(),
                output: None,
                diff: None,
            },
        ),
    ];

    let items = build_session_items("session-plan", &[], &events);
    let plan_items = items
        .iter()
        .filter(|item| matches!(item.payload, TurnItemDetails::PlanUpdate(_)))
        .collect::<Vec<_>>();
    assert_eq!(plan_items.len(), 1);
    let plan_item = plan_items[0];
    assert_eq!(plan_item.item_id, "item_4_plan_update");
    assert_eq!(plan_item.seq, Some(4));
    assert_eq!(plan_item.turn_id.as_deref(), Some("turn-1"));
    assert_eq!(plan_item.payload, TurnItemDetails::PlanUpdate(update));

    let messages = vec![
        json!({"role": "user", "content": "run the plan"}),
        json!({
            "role": "tool",
            "content": "Plan updated",
            "tool_call_id": "call-plan"
        }),
    ];
    let history = crate::history::build_session_history(&messages, &events);
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].role, "user");
    assert_eq!(history[0].text, "run the plan");
}

#[test]
fn typed_session_items_project_view_image_lifecycle() {
    use kl_protocol::SessionItemStatus;
    use kl_protocol::exec::{
        ImageViewItem, ToolCallItem, ToolCallStatus, TurnItemDetails, VIEW_IMAGE_TOOL_NAME,
    };

    let make = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let events = vec![
        make(
            1,
            CoreEvent::ToolStarted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-image".to_owned(),
                name: VIEW_IMAGE_TOOL_NAME.to_owned(),
                args: json!({"path": "diagram.png"}),
            },
        ),
        make(
            2,
            CoreEvent::ToolOutput {
                turn_id: "turn-1".to_owned(),
                call_id: "call-image".to_owned(),
                stream: "stdout".to_owned(),
                chunk: r#"{"path":"diagram.png"}"#.to_owned(),
            },
        ),
        make(
            3,
            CoreEvent::ToolCompleted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-image".to_owned(),
                name: VIEW_IMAGE_TOOL_NAME.to_owned(),
                ok: true,
                summary: "viewed image".to_owned(),
                output: Some(r#"{"path":"diagram.png"}"#.to_owned()),
                diff: None,
            },
        ),
        make(
            4,
            CoreEvent::ToolStarted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-failed".to_owned(),
                name: VIEW_IMAGE_TOOL_NAME.to_owned(),
                args: json!({"path": "bad.png"}),
            },
        ),
        make(
            5,
            CoreEvent::ToolCompleted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-failed".to_owned(),
                name: VIEW_IMAGE_TOOL_NAME.to_owned(),
                ok: false,
                summary: "invalid image".to_owned(),
                output: None,
                diff: None,
            },
        ),
    ];

    let items = build_session_items("session-image", &[], &events);
    let view = items
        .iter()
        .find(|item| item.item_id == "item_tool_63616c6c2d696d616765")
        .expect("view image item");
    assert_eq!(view.status, SessionItemStatus::Completed);
    assert_eq!(view.seq, Some(1));
    assert_eq!(view.revision, 3);
    assert_eq!(
        view.payload,
        TurnItemDetails::ImageView(ImageViewItem {
            path: "diagram.png".to_owned(),
        })
    );
    let failed = items
        .iter()
        .find(|item| item.item_id == "item_tool_63616c6c2d6661696c6564")
        .expect("failed view item");
    assert_eq!(failed.status, SessionItemStatus::Failed);
    assert!(matches!(
        &failed.payload,
        TurnItemDetails::ToolCall(ToolCallItem { tool, status, .. })
            if tool == VIEW_IMAGE_TOOL_NAME && *status == Some(ToolCallStatus::Failed)
    ));
}

#[test]
fn typed_session_items_project_mcp_tool_calls() {
    use kl_protocol::SessionItemStatus;
    use kl_protocol::exec::{
        McpToolCallError, McpToolCallItem, McpToolCallStatus, TurnItemDetails,
    };

    let make = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let events = vec![
        make(
            1,
            CoreEvent::ToolStarted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-mcp".to_owned(),
                name: "mcp__github__create_issue".to_owned(),
                args: json!({"title": "bug"}),
            },
        ),
        make(
            2,
            CoreEvent::ToolOutput {
                turn_id: "turn-1".to_owned(),
                call_id: "call-mcp".to_owned(),
                stream: "stdout".to_owned(),
                chunk: r##"{"content":[{"type":"text","text":"#1"}]}"##.to_owned(),
            },
        ),
        make(
            3,
            CoreEvent::ToolCompleted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-mcp".to_owned(),
                name: "mcp__github__create_issue".to_owned(),
                ok: true,
                summary: "called mcp tool create_issue".to_owned(),
                output: Some(r##"{"content":[{"type":"text","text":"#1"}]}"##.to_owned()),
                diff: None,
            },
        ),
    ];
    let items = build_session_items("session-mcp", &[], &events);
    let item = items
        .iter()
        .find(|item| item.item_id == "item_tool_63616c6c2d6d6370")
        .expect("MCP tool item");
    assert_eq!(item.status, SessionItemStatus::Completed);
    assert_eq!(item.seq, Some(1));
    assert_eq!(item.revision, 3);
    assert_eq!(
        item.payload,
        TurnItemDetails::McpToolCall(McpToolCallItem {
            server: "github".to_owned(),
            tool: "create_issue".to_owned(),
            arguments: json!({"title": "bug"}),
            status: McpToolCallStatus::Completed,
            result: Some(json!({"content": [{"type": "text", "text": "#1"}]})),
            error: None,
        })
    );

    let failed_events = vec![
        make(
            4,
            CoreEvent::ToolStarted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-mcp-fail".to_owned(),
                name: "mcp__github__create_issue".to_owned(),
                args: json!({"title": "duplicate"}),
            },
        ),
        make(
            5,
            CoreEvent::ToolCompleted {
                turn_id: "turn-1".to_owned(),
                call_id: "call-mcp-fail".to_owned(),
                name: "mcp__github__create_issue".to_owned(),
                ok: false,
                summary: "server unavailable".to_owned(),
                output: None,
                diff: None,
            },
        ),
    ];
    let failed = build_session_items("session-mcp", &[], &failed_events);
    let failed = failed
        .iter()
        .find(|item| item.item_id == "item_tool_63616c6c2d6d63702d6661696c")
        .expect("failed MCP tool item");
    assert_eq!(failed.status, SessionItemStatus::Failed);
    assert_eq!(
        failed.payload,
        TurnItemDetails::McpToolCall(McpToolCallItem {
            server: "github".to_owned(),
            tool: "create_issue".to_owned(),
            arguments: json!({"title": "duplicate"}),
            status: McpToolCallStatus::Failed,
            result: None,
            error: Some(McpToolCallError {
                message: "server unavailable".to_owned(),
            }),
        })
    );
}

#[test]
fn typed_session_items_project_hook_prompts() {
    use kl_protocol::SessionItemStatus;
    use kl_protocol::exec::{HookPromptFragment, HookPromptItem, TurnItemDetails};

    let make = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let fragments = vec![HookPromptFragment {
        text: "check generated files".to_owned(),
        hook_run_id: "post_tool-7".to_owned(),
    }];
    let events = vec![
        make(
            1,
            CoreEvent::HookPrompt {
                turn_id: None,
                fragments: fragments.clone(),
            },
        ),
        make(
            2,
            CoreEvent::HookPrompt {
                turn_id: Some("turn-1".to_owned()),
                fragments: fragments.clone(),
            },
        ),
    ];
    let items = build_session_items("session-hook", &[], &events);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].item_id, "item_1_hook_prompt");
    assert_eq!(items[0].turn_id, None);
    assert_eq!(items[0].status, SessionItemStatus::Completed);
    assert_eq!(
        items[0].payload,
        TurnItemDetails::HookPrompt(HookPromptItem {
            fragments: fragments.clone(),
        })
    );
    assert_eq!(items[1].item_id, "item_2_hook_prompt");
    assert_eq!(items[1].turn_id.as_deref(), Some("turn-1"));
}

#[test]
fn typed_session_items_merge_and_finish_proposed_plans() {
    use kl_protocol::SessionItemStatus;
    use kl_protocol::exec::{ProposedPlanItem, TurnItemDetails, plan_item_id};

    let make = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let events = vec![
        make(
            1,
            CoreEvent::TurnStarted {
                turn_id: "turn-1".to_owned(),
            },
        ),
        make(
            2,
            CoreEvent::PlanDelta {
                turn_id: "turn-1".to_owned(),
                delta: "# Final plan\n".to_owned(),
            },
        ),
        make(
            3,
            CoreEvent::PlanDelta {
                turn_id: "turn-1".to_owned(),
                delta: "- verify\n".to_owned(),
            },
        ),
        make(
            4,
            CoreEvent::TurnCompleted {
                turn_id: "turn-1".to_owned(),
                status: "completed".to_owned(),
                text: String::new(),
                input_tokens: 1,
                output_tokens: 1,
                cost_usd: None,
            },
        ),
        make(
            5,
            CoreEvent::TurnStarted {
                turn_id: "turn-2".to_owned(),
            },
        ),
        make(
            6,
            CoreEvent::PlanDelta {
                turn_id: "turn-2".to_owned(),
                delta: "Failed plan".to_owned(),
            },
        ),
        make(
            7,
            CoreEvent::TurnFailed {
                turn_id: "turn-2".to_owned(),
                message: "failed".to_owned(),
            },
        ),
    ];

    let items = build_session_items("session-plan", &[], &events);
    let plans = items
        .iter()
        .filter(|item| matches!(item.payload, TurnItemDetails::Plan(_)))
        .collect::<Vec<_>>();
    assert_eq!(plans.len(), 2);

    let completed = plans
        .iter()
        .find(|item| item.turn_id.as_deref() == Some("turn-1"))
        .unwrap();
    assert_eq!(completed.item_id, plan_item_id("turn-1"));
    assert_eq!(completed.seq, Some(2));
    assert_eq!(completed.status, SessionItemStatus::Completed);
    assert_eq!(completed.revision, 2);
    assert_eq!(
        completed.created_at.as_deref(),
        Some("2026-10-26T00:00:02.000Z")
    );
    assert_eq!(
        completed.updated_at.as_deref(),
        Some("2026-10-26T00:00:03.000Z")
    );
    assert_eq!(
        completed.payload,
        TurnItemDetails::Plan(ProposedPlanItem {
            text: "# Final plan\n- verify\n".to_owned(),
        })
    );

    let failed = plans
        .iter()
        .find(|item| item.turn_id.as_deref() == Some("turn-2"))
        .unwrap();
    assert_eq!(failed.status, SessionItemStatus::Failed);
    assert_eq!(
        failed.payload,
        TurnItemDetails::Plan(ProposedPlanItem {
            text: "Failed plan".to_owned(),
        })
    );
}

#[test]
fn session_item_rpc_paginates_reads_and_rejects_unknown_cursors() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.hub
        .emit(
            &session_id,
            CoreEvent::UserMessage {
                turn_id: "turn-1".to_owned(),
                text: "hello".to_owned(),
                attachments: Vec::new(),
            },
        )
        .unwrap();
    core.hub
        .emit(
            &session_id,
            CoreEvent::TurnStarted {
                turn_id: "turn-1".to_owned(),
            },
        )
        .unwrap();
    core.hub
        .emit(
            &session_id,
            CoreEvent::TurnReasoning {
                turn_id: "turn-1".to_owned(),
                text: "thinking".to_owned(),
            },
        )
        .unwrap();
    core.hub
        .emit(
            &session_id,
            CoreEvent::TurnDelta {
                turn_id: "turn-1".to_owned(),
                text: "done".to_owned(),
            },
        )
        .unwrap();
    core.hub
        .emit(
            &session_id,
            CoreEvent::TurnCompleted {
                turn_id: "turn-1".to_owned(),
                status: "completed".to_owned(),
                text: "done".to_owned(),
                input_tokens: 1,
                output_tokens: 1,
                cost_usd: None,
            },
        )
        .unwrap();

    let page = core
        .session_item_list(json!({"session_id": session_id, "limit": 2}))
        .unwrap();
    let page_items = page["items"].as_array().unwrap();
    assert_eq!(page_items.len(), 2);
    assert_eq!(page_items[0]["payload"]["type"], "reasoning", "{page}");
    assert_eq!(page_items[1]["payload"]["type"], "agent_message");
    let cursor = page["next_cursor"].as_str().unwrap().to_owned();
    let older = core
        .session_item_list(json!({
            "session_id": session_id,
            "limit": 2,
            "cursor": cursor
        }))
        .unwrap();
    assert_eq!(older["items"].as_array().unwrap().len(), 1);
    assert_eq!(older["items"][0]["payload"]["type"], "user_message");
    assert!(older.get("next_cursor").is_none());

    let item_id = page_items[1]["item_id"].as_str().unwrap();
    let read = core
        .session_item_read(json!({"session_id": session_id, "item_id": item_id}))
        .unwrap();
    assert_eq!(read["item"]["item_id"], item_id);
    assert_eq!(read["item"]["payload"]["text"], "done");
    let missing = core
        .session_item_read(json!({"session_id": session_id, "item_id": "missing"}))
        .unwrap_err();
    assert_eq!(missing.code, error_codes::INVALID_PARAMS);
    let bad_cursor = core
        .session_item_list(json!({"session_id": session_id, "cursor": "missing"}))
        .unwrap_err();
    assert_eq!(bad_cursor.code, error_codes::INVALID_PARAMS);
}

#[test]
fn history_pairs_the_retained_turn_after_compaction() {
    let messages = vec![
        json!({"role":"user","content":[{"type":"text","data":"kept prompt"}]}),
        json!({"role":"assistant","content":[{"type":"text","data":"kept answer"}]}),
    ];
    let event = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let events = vec![
        event(
            1,
            CoreEvent::UserMessage {
                turn_id: "dropped".to_owned(),
                text: "dropped prompt".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            2,
            CoreEvent::TurnDelta {
                turn_id: "dropped".to_owned(),
                text: "dropped answer".to_owned(),
            },
        ),
        event(
            3,
            CoreEvent::UserMessage {
                turn_id: "kept".to_owned(),
                text: "kept prompt".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            4,
            CoreEvent::TurnDelta {
                turn_id: "kept".to_owned(),
                text: "kept answer".to_owned(),
            },
        ),
    ];

    let history = build_session_history(&messages, &events);

    assert_eq!(history.len(), 2);
    assert_eq!(history[0].seq, Some(3));
    assert_eq!(history[0].text, "kept prompt");
    assert_eq!(history[1].seq, Some(4));
    assert_eq!(history[1].text, "kept answer");
}

#[test]
fn history_pairs_the_retained_tool_after_compaction() {
    let messages = vec![
        json!({"role":"user","content":[{"type":"text","data":"kept prompt"}]}),
        json!({
            "role": "assistant",
            "content": [],
            "tool_calls": [{"id": "kept-call", "name": "read_file", "arguments": "{}"}]
        }),
        json!({
            "role": "tool",
            "tool_call_id": "kept-call",
            "content": [{"type":"text","data":"file text"}]
        }),
        json!({"role":"assistant","content":[{"type":"text","data":"kept answer"}]}),
    ];
    let event = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let events = vec![
        event(
            1,
            CoreEvent::UserMessage {
                turn_id: "dropped".to_owned(),
                text: "dropped prompt".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            2,
            CoreEvent::ToolCompleted {
                turn_id: "dropped".to_owned(),
                call_id: "dropped-call".to_owned(),
                name: "read_file".to_owned(),
                ok: true,
                summary: "dropped tool".to_owned(),
                output: None,
                diff: None,
            },
        ),
        event(
            3,
            CoreEvent::UserMessage {
                turn_id: "kept".to_owned(),
                text: "kept prompt".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            4,
            CoreEvent::TurnDelta {
                turn_id: "kept".to_owned(),
                text: String::new(),
            },
        ),
        event(
            5,
            CoreEvent::ToolCompleted {
                turn_id: "kept".to_owned(),
                call_id: "kept-call".to_owned(),
                name: "read_file".to_owned(),
                ok: true,
                summary: "kept tool".to_owned(),
                output: Some("file text".to_owned()),
                diff: None,
            },
        ),
        event(
            6,
            CoreEvent::TurnDelta {
                turn_id: "kept".to_owned(),
                text: "kept answer".to_owned(),
            },
        ),
    ];

    let history = build_session_history(&messages, &events);

    assert_eq!(history.len(), 3);
    assert_eq!(history[0].seq, Some(3));
    assert_eq!(history[1].role, "tool");
    assert_eq!(history[1].seq, Some(5));
    assert_eq!(history[1].tool.as_ref().unwrap().summary, "kept tool");
    assert_eq!(history[2].seq, Some(6));
    assert_eq!(history[2].text, "kept answer");
}

#[test]
fn memory_methods_round_trip_and_reject_unsafe_input() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let empty = core.memory_list(json!({"session_id": session_id})).unwrap();
    assert_eq!(empty["entries"].as_array().unwrap().len(), 0);

    let written = core
        .memory_write(json!({
            "session_id": session_id,
            "name": "notes.md",
            "content": "# hello"
        }))
        .unwrap();
    assert_eq!(written["name"], "notes.md");
    assert_eq!(written["scope"], "workspace");
    assert!(workspace.join(".kl/memory/notes.md").is_file());

    let listed = core.memory_list(json!({"session_id": session_id})).unwrap();
    assert_eq!(listed["entries"].as_array().unwrap().len(), 1);
    assert_eq!(listed["entries"][0]["name"], "notes.md");

    let read = core
        .memory_read(json!({"session_id": session_id, "name": "notes.md"}))
        .unwrap();
    assert_eq!(read["content"], "# hello");
    assert_eq!(read["scope"], "workspace");

    for name in ["../escape.md", "sub/dir.md", "..", "notes.txt"] {
        let error = core
            .memory_write(json!({
                "session_id": session_id,
                "name": name,
                "content": "x"
            }))
            .unwrap_err();
        assert_eq!(error.code, error_codes::INVALID_PARAMS, "{name}");
    }
    assert!(!workspace.join(".kl/escape.md").exists());

    let error = core
        .memory_write(json!({
            "session_id": session_id,
            "name": "big.md",
            "content": "a".repeat(70 * 1024)
        }))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);

    let deleted = core
        .memory_delete(json!({"session_id": session_id, "name": "notes.md"}))
        .unwrap();
    assert_eq!(deleted["deleted"], true);
    assert!(!workspace.join(".kl/memory/notes.md").exists());

    let listed = core.memory_list(json!({"session_id": session_id})).unwrap();
    assert_eq!(listed["entries"].as_array().unwrap().len(), 0);
}

#[test]
fn memory_is_injected_into_the_system_prompt_and_dropped_after_delete() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(workspace.join(".kl/memory")).unwrap();
    std::fs::write(workspace.join(".kl/memory/notes.md"), "remember the milk").unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let system = Arc::new(Mutex::new(Vec::new()));
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    core.router.register(
        metadata,
        Arc::new(CapturingProvider {
            system: system.clone(),
        }),
    );

    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({"session_id": session_id, "prompt": "hello"}))
        .unwrap();
    wait_for_threads(&mut core);
    let captured = system
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    assert!(
        !captured.is_empty(),
        "the agent must have called the provider"
    );
    assert!(
        captured[0].contains("remember the milk"),
        "memory must reach the system prompt: {}",
        captured[0]
    );

    let records = core.audit.tail(50).unwrap();
    assert!(
        records
            .iter()
            .any(|record| record["tool"] == "memory" && record["action"] == "inject"),
        "the injection must be recorded in the audit trail"
    );

    core.memory_delete(json!({"session_id": session_id, "name": "notes.md"}))
        .unwrap();
    core.turn_start(json!({"session_id": session_id, "prompt": "hello again"}))
        .unwrap();
    wait_for_threads(&mut core);
    let captured = system
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let last = captured.last().unwrap();
    assert!(
        !last.contains("remember the milk"),
        "a deleted memory must not be injected again: {last}"
    );
}

#[test]
fn user_memory_is_injected_but_the_workspace_wins() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(workspace.join(".kl/memory")).unwrap();
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("memory")).unwrap();
    std::fs::write(home.path().join("memory/global.md"), "global note").unwrap();
    std::fs::write(home.path().join("memory/dup.md"), "user version").unwrap();
    std::fs::write(workspace.join(".kl/memory/dup.md"), "workspace version").unwrap();

    let config = command_config(temp.path());
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let system = Arc::new(Mutex::new(Vec::new()));
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    core.router.register(
        metadata,
        Arc::new(CapturingProvider {
            system: system.clone(),
        }),
    );

    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({"session_id": session_id, "prompt": "hello"}))
        .unwrap();
    wait_for_threads(&mut core);

    let captured = system
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let prompt = captured.first().unwrap();
    assert!(prompt.contains("global note"), "{prompt}");
    assert!(prompt.contains("workspace version"), "{prompt}");
    assert!(!prompt.contains("user version"), "{prompt}");
}

#[test]
fn agent_preset_defaults_and_tool_access_are_bounded() {
    assert_eq!(
        capped_tool_access(ToolAccess::Full, AgentPreset::Plan.tool_access()),
        ToolAccess::ReadOnly
    );
    assert_eq!(
        capped_tool_access(ToolAccess::Full, AgentPreset::Verify.tool_access()),
        ToolAccess::VerifyOnly
    );
    assert_eq!(
        capped_tool_access(ToolAccess::ReadOnly, AgentPreset::Build.tool_access()),
        ToolAccess::ReadOnly
    );
    assert_eq!(
        capped_tool_access(ToolAccess::ReadOnly, AgentPreset::Deep.tool_access()),
        ToolAccess::ReadOnly
    );
}

#[test]
fn agent_list_includes_custom_profiles() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("agents")).unwrap();
    std::fs::write(
            home.path().join("agents/reviewer.toml"),
            "id = \"reviewer\"\nname = \"Reviewer\"\ndescription = \"strict\"\npolicy = \"read-only\"\n",
        )
        .unwrap();
    let (core, _) = new_test_core(config, home.path());
    let list = core.agent_list().unwrap();
    let agents = list["agents"].as_array().unwrap();
    assert!(agents.iter().any(|agent| agent["id"] == "reviewer"
        && agent["policy"] == "read-only"
        && agent["built_in"] == false));
    assert!(
        agents
            .iter()
            .any(|agent| agent["id"] == "deep" && agent["built_in"] == true)
    );
}

#[test]
fn turn_start_rejects_unknown_agent_preset() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    let error = core
        .turn_start(json!({
            "session_id": "missing",
            "prompt": "hello",
            "agent": "turbo"
        }))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
    assert!(error.message.contains("unknown agent preset"));
}

#[test]
fn turn_start_prepends_the_agent_preset_prompt() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "hello",
        "agent": "plan"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    let first = {
        let sessions = core.sessions.lock().unwrap();
        sessions[&session_id].messages[0].text()
    };
    assert!(first.contains(AgentPreset::Plan.prompt_prefix()));
    assert!(first.ends_with("hello"));
    let history = core
        .session_history(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(history["messages"][0]["text"], "hello");
}

#[test]
fn turn_start_keeps_skill_summaries_out_of_the_user_message() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let skill = home.path().join("skills").join("alpha");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: alpha\ndescription: Alpha description\n---\nSECRET BODY\n",
    )
    .unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "hello"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    let first = {
        let sessions = core.sessions.lock().unwrap();
        sessions[&session_id].messages[0].text()
    };
    assert_eq!(first, "hello");
    assert!(!first.contains("SECRET BODY"));
    let history = core
        .session_history(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(history["messages"][0]["text"], "hello");
}

#[test]
fn skill_rpc_lists_summaries_and_loads_body() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let skill = workspace.join(".kl/skills/alpha");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: alpha\ndescription: Alpha description\n---\nSECRET BODY\n",
    )
    .unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let list = core.skill_list(json!({"session_id": session_id})).unwrap();
    assert_eq!(list["skills"][0]["name"], "alpha");
    assert_eq!(list["skills"][0]["description"], "Alpha description");
    assert_eq!(list["skills"][0]["enabled"], true);
    assert!(!list.to_string().contains("SECRET BODY"));
    assert!(!list.to_string().contains("SKILL.md"));

    let loaded = core
        .skill_get(json!({"session_id": session_id, "name": "alpha"}))
        .unwrap();
    assert_eq!(loaded["name"], "alpha");
    assert_eq!(loaded["content"], "SECRET BODY\n");

    let disabled = core
        .skill_set_enabled(json!({
            "session_id": session_id,
            "name": "alpha",
            "enabled": false
        }))
        .unwrap();
    assert_eq!(disabled["enabled"], false);
    let list = core.skill_list(json!({"session_id": session_id})).unwrap();
    assert_eq!(list["skills"][0]["enabled"], false);
    assert_eq!(
        core.skill_get(json!({"session_id": session_id, "name": "alpha"}))
            .unwrap()["content"],
        "SECRET BODY\n"
    );
    let enabled = core
        .skill_set_enabled(json!({
            "session_id": session_id,
            "name": "alpha",
            "enabled": true
        }))
        .unwrap();
    assert_eq!(enabled["enabled"], true);

    let missing = core
        .skill_get(json!({"session_id": session_id, "name": "missing"}))
        .unwrap_err();
    assert_eq!(missing.code, error_codes::INVALID_PARAMS);
    assert!(missing.message.contains("unknown skill: missing"));
}

#[test]
fn skill_rpc_lists_by_workspace_and_rejects_missing_target() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    let skill = workspace.join(".kl/skills/alpha");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: alpha\ndescription: Alpha description\n---\nSECRET BODY\n",
    )
    .unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let list = core
        .skill_list(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    assert_eq!(list["skills"][0]["name"], "alpha");
    assert_eq!(list["skills"][0]["description"], "Alpha description");

    let missing = core.skill_list(json!({})).unwrap_err();
    assert_eq!(missing.code, error_codes::INVALID_PARAMS);
    assert!(missing.message.contains("session_id or workspace"));
}

#[test]
fn skill_rpc_loads_home_skill_body() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let skill = home.path().join("skills/global");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: global\ndescription: Global skill\n---\nGLOBAL BODY\n",
    )
    .unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let list = core.skill_list(json!({"session_id": session_id})).unwrap();
    assert_eq!(list["skills"][0]["name"], "global");

    let loaded = core
        .skill_get(json!({"session_id": session_id, "name": "global"}))
        .unwrap();
    assert_eq!(loaded["name"], "global");
    assert_eq!(loaded["content"], "GLOBAL BODY\n");
}

#[test]
fn mcp_list_is_empty_without_mcp_tools() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    let result = core.mcp_list().unwrap();
    assert_eq!(result["tools"], json!([]));
}

#[test]
fn mcp_reload_workspace_tracks_the_current_session() {
    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let session_id = core
        .session_create(json!({"workspace": first.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        core.active_mcp_workspace(),
        dunce::canonicalize(&first).unwrap()
    );

    core.session_cd(json!({
        "session_id": session_id,
        "path": second.to_string_lossy()
    }))
    .unwrap();
    assert_eq!(
        core.active_mcp_workspace(),
        dunce::canonicalize(&second).unwrap()
    );

    core.current_session = None;
    assert_eq!(core.active_mcp_workspace(), mcp_workspace(&core.context));
}

#[test]
fn mcp_clients_are_session_scoped_and_follow_workspace_changes() {
    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    let third = temp.path().join("third");
    for workspace in [&first, &second, &third] {
        std::fs::create_dir_all(workspace).unwrap();
    }
    let config = command_config(temp.path());
    let config_text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{config_text}\n[sandbox]\nmode = \"policy\"\nbackend = \"policy\"\n"),
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let command = mcp::fake_server_binary()
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    std::fs::write(
        home.path().join("mcp.toml"),
        format!(
            r#"
[servers.alpha]
command = "{command}"
"#
        ),
    )
    .unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let first_id = core
        .session_create(json!({"workspace": first.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let first_cwd = core
        .mcp_resource_read(json!({"server": "alpha", "uri": "kl://cwd"}))
        .unwrap()["contents"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        first_cwd,
        dunce::canonicalize(&first)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    );

    let second_id = core
        .session_create(json!({"workspace": second.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let second_cwd = core
        .mcp_resource_read(json!({"server": "alpha", "uri": "kl://cwd"}))
        .unwrap()["contents"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        second_cwd,
        dunce::canonicalize(&second)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    );
    assert_eq!(core.mcp_sessions.len(), 2);
    let first_client = core.mcp_sessions[&first_id].clients["alpha"].clone();
    let second_client = core.mcp_sessions[&second_id].clients["alpha"].clone();
    assert!(!Arc::ptr_eq(&first_client, &second_client));
    assert!(
        core.tools_for_session(&first_id, false, false)
            .names()
            .contains(&"mcp__alpha__echo".to_owned())
    );
    assert!(!core.tools.names().contains(&"mcp__alpha__echo".to_owned()));

    core.current_session = Some(first_id);
    let first_again = core
        .mcp_resource_read(json!({"server": "alpha", "uri": "kl://cwd"}))
        .unwrap()["contents"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        first_again,
        dunce::canonicalize(&first)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    );

    core.session_cd(json!({"session_id": second_id, "path": third.to_string_lossy()}))
        .unwrap();
    assert!(!core.mcp_sessions.contains_key(&second_id));
    core.current_session = Some(second_id);
    let third_cwd = core
        .mcp_resource_read(json!({"server": "alpha", "uri": "kl://cwd"}))
        .unwrap()["contents"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        third_cwd,
        dunce::canonicalize(&third)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    );
}

#[test]
fn mcp_inspect_read_prompt_context_and_reload_round_trip() {
    let workspace = tempfile::tempdir().unwrap();
    let config = command_config(workspace.path());
    let config_text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{config_text}\n[sandbox]\nmode = \"policy\"\nbackend = \"policy\"\n"),
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let command = mcp::fake_server_binary()
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    std::fs::write(
        home.path().join("mcp.toml"),
        format!(
            r#"
[servers.alpha]
command = "{command}"
context_resources = ["kl://notes"]
"#
        ),
    )
    .unwrap();
    let (mut core, _) = new_test_core(config, home.path());

    let inspect = core.mcp_inspect().unwrap();
    assert_eq!(inspect["servers"][0]["name"], "alpha");
    assert_eq!(inspect["servers"][0]["connected"], true);
    assert_eq!(inspect["servers"][0]["tool_count"], 1);
    assert_eq!(inspect["servers"][0]["resource_count"], 2);
    assert_eq!(inspect["servers"][0]["template_count"], 1);
    assert_eq!(inspect["servers"][0]["prompt_count"], 1);
    assert_eq!(inspect["tools"][0]["name"], "mcp__alpha__echo");
    assert_eq!(inspect["resources"][0]["uri"], "kl://notes");
    assert_eq!(inspect["templates"][0]["uri_template"], "kl://notes/{id}");
    assert_eq!(inspect["prompts"][0]["name"], "review");
    assert_eq!(inspect["subscriptions"][0]["server"], "alpha");
    assert_eq!(inspect["subscriptions"][0]["uri"], "kl://notes");
    assert_eq!(
        core.mcp_list().unwrap()["tools"][0]["name"],
        "mcp__alpha__echo"
    );

    let read = core
        .mcp_resource_read(json!({"server": "alpha", "uri": "kl://notes"}))
        .unwrap();
    assert_eq!(read["contents"][0]["text"], "Project note body");
    let prompt = core
        .mcp_prompt_get(json!({
            "server": "alpha",
            "name": "review",
            "arguments": {"target": "main.rs"}
        }))
        .unwrap();
    assert_eq!(prompt["messages"][0]["role"], "user");
    assert_eq!(prompt["messages"][0]["text"], "Review main.rs");
    assert_eq!(prompt["messages"][1]["text"], "Ready to review");

    let missing = core
        .mcp_resource_read(json!({"server": "missing", "uri": "kl://notes"}))
        .unwrap_err();
    assert_eq!(missing.code, error_codes::INVALID_PARAMS);
    let empty = core
        .mcp_prompt_get(json!({"server": "alpha", "name": " "}))
        .unwrap_err();
    assert_eq!(empty.code, error_codes::INVALID_PARAMS);

    let unsubscribed = core
        .mcp_resource_unsubscribe(json!({"server": "alpha", "uri": "kl://notes"}))
        .unwrap();
    assert_eq!(unsubscribed["subscribed"], false);
    assert_eq!(core.mcp_inspect().unwrap()["subscriptions"], json!([]));
    let subscribed = core
        .mcp_resource_subscribe(json!({"server": "alpha", "uri": "kl://notes"}))
        .unwrap();
    assert_eq!(subscribed["subscribed"], true);
    assert_eq!(
        core.mcp_inspect().unwrap()["subscriptions"][0]["uri"],
        "kl://notes"
    );
    let missing_subscription = core
        .mcp_resource_subscribe(json!({"server": "missing", "uri": "kl://notes"}))
        .unwrap_err();
    assert_eq!(missing_subscription.code, error_codes::INVALID_PARAMS);

    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let context = core
        .session_context(json!({"session_id": session_id}))
        .unwrap();
    assert!(context["sources"].as_array().unwrap().iter().any(|source| {
        source["kind"] == "mcp_resource"
            && source["label"] == "alpha · kl://notes"
            && source["truncated"] == false
    }));

    std::fs::write(home.path().join("mcp.toml"), "").unwrap();
    let reloaded = core.mcp_reload().unwrap();
    assert_eq!(reloaded["servers"], json!([]));
    assert_eq!(reloaded["tools"], json!([]));
    assert_eq!(core.mcp_list().unwrap()["tools"], json!([]));
    let context = core
        .session_context(json!({"session_id": session_id}))
        .unwrap();
    assert!(
        context["sources"]
            .as_array()
            .unwrap()
            .iter()
            .all(|source| source["kind"] != "mcp_resource")
    );
}

#[test]
fn mcp_resource_subscription_event_streams_without_rollout_writes() {
    let workspace = tempfile::tempdir().unwrap();
    let config = command_config(workspace.path());
    let config_text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{config_text}\n[sandbox]\nmode = \"policy\"\nbackend = \"policy\"\n"),
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let command = mcp::fake_server_binary()
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    std::fs::write(
        home.path().join("mcp.toml"),
        format!(
            r#"
[servers.alpha]
command = "{command}"
context_resources = ["kl://watch"]
"#
        ),
    )
    .unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.mcp_inspect().unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut event = None;
    while Instant::now() < deadline {
        if let Some(value) = output_lines(&buffer)
            .into_iter()
            .find(|value| value["method"] == "mcp.event")
        {
            event = Some(value);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let event = event.expect("mcp.event notification");
    assert_eq!(event["params"]["server"], "alpha");
    assert_eq!(event["params"]["kind"], "resource_updated");
    assert_eq!(event["params"]["uri"], "kl://watch");
    assert!(event["params"].get("session_id").is_none());
    assert!(
        output_lines(&buffer)
            .iter()
            .all(|value| value["method"] != "event")
    );
}

#[test]
fn mcp_resource_updated_refreshes_configured_context_resources() {
    let workspace = tempfile::tempdir().unwrap();
    let config = command_config(workspace.path());
    let config_text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{config_text}\n[sandbox]\nmode = \"policy\"\nbackend = \"policy\"\n"),
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let command = mcp::fake_server_binary()
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    std::fs::write(
        home.path().join("mcp.toml"),
        format!(
            r#"
[servers.alpha]
command = "{command}"
context_resources = ["kl://watch"]
"#
        ),
    )
    .unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.mcp_inspect().unwrap();
    assert_eq!(core.mcp.context_resources.len(), 1);
    assert_eq!(core.mcp.context_resources[0].text, "Project note body v1");
    assert_eq!(
        core.mcp.context_bindings.get("alpha").unwrap(),
        &vec!["kl://watch".to_owned()]
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let notified = output_lines(&buffer).into_iter().any(|value| {
            value["method"] == "mcp.event"
                && value["params"]["kind"] == "resource_updated"
                && value["params"]["uri"] == "kl://watch"
        });
        if notified {
            break;
        }
        assert!(Instant::now() < deadline, "expected resource_updated event");
        std::thread::sleep(Duration::from_millis(10));
    }

    core.dispatch(methods::MCP_INSPECT, json!({})).unwrap();
    assert_eq!(core.mcp.context_resources.len(), 1);
    assert_eq!(core.mcp.context_resources[0].text, "Project note body v2");
    assert!(!core.mcp.context_resources[0].truncated);

    core.dispatch(methods::MCP_INSPECT, json!({})).unwrap();
    assert_eq!(core.mcp.context_resources[0].text, "Project note body v2");
}

#[test]
fn mcp_list_changed_refreshes_catalogs_and_registers_new_tools() {
    let workspace = tempfile::tempdir().unwrap();
    let config = command_config(workspace.path());
    let config_text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{config_text}\n[sandbox]\nmode = \"policy\"\nbackend = \"policy\"\n"),
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let command = mcp::fake_server_binary()
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    std::fs::write(
        home.path().join("mcp.toml"),
        format!(
            r#"
[servers.alpha]
command = "{command}"
context_resources = ["kl://tools-watch", "kl://resources-watch", "kl://prompts-watch"]
"#
        ),
    )
    .unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.mcp_inspect().unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let notifications = output_lines(&buffer)
            .into_iter()
            .filter(|value| value["method"] == "mcp.event")
            .count();
        if notifications >= 3 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "expected three mcp.event notifications"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    let inspect = core.dispatch(methods::MCP_INSPECT, json!({})).unwrap();
    let tool_names = inspect["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect::<Vec<_>>();
    assert!(tool_names.contains(&"mcp__alpha__echo"));
    assert!(tool_names.contains(&"mcp__alpha__fresh"));
    assert_eq!(inspect["servers"][0]["tool_count"], 2);
    assert_eq!(inspect["servers"][0]["resource_count"], 3);
    assert_eq!(inspect["servers"][0]["template_count"], 1);
    assert_eq!(inspect["servers"][0]["prompt_count"], 2);
    assert!(inspect["servers"][0].get("error").is_none());
    assert!(
        inspect["resources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|resource| resource["uri"] == "kl://fresh")
    );
    assert!(
        inspect["prompts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|prompt| prompt["name"] == "fresh")
    );
    assert!(core.tools.names().contains(&"mcp__alpha__fresh".to_owned()));

    let listed = core.dispatch(methods::MCP_LIST, json!({})).unwrap();
    assert!(
        listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "mcp__alpha__fresh")
    );
    let repeated = core.dispatch(methods::MCP_INSPECT, json!({})).unwrap();
    assert_eq!(repeated["tools"].as_array().unwrap().len(), 2);
    assert_eq!(
        repeated["resources"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|resource| resource["uri"] == "kl://fresh")
            .count(),
        1
    );
}

#[test]
fn deep_mode_runs_five_stages_and_writes_the_workspace() {
    let temp = tempfile::tempdir().unwrap();
    let config = deep_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let workspace = temp.path().to_string_lossy().to_string();
    let created = core
        .session_create(json!({"workspace": workspace}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "write done to out.txt",
        "quality": "deep"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    let output = output_lines(&buffer);
    let completed = output
        .iter()
        .find(|value| value["params"]["event"]["type"] == "turn.completed")
        .expect("turn.completed event");
    assert_eq!(
        completed["params"]["event"]["data"]["status"], "completed",
        "{completed}"
    );
    let text = completed["params"]["event"]["data"]["text"]
        .as_str()
        .unwrap();
    assert!(text.contains("explorer -> planner -> implementer -> reviewer -> verifier"));
    assert!(text.contains("REVIEW out.txt:1"));
    assert!(text.contains("VERIFY out.txt:1"));
    assert_eq!(
        std::fs::read_to_string(temp.path().join("out.txt")).unwrap(),
        "done"
    );
}

#[test]
fn deep_prompts_include_index_context_only_for_explorer_and_planner() {
    let context = "3 files, 4 symbols.";
    let explorer = DeepStage::Explorer.prompt("task", Some(context));
    assert!(explorer.contains(context));
    assert!(explorer.contains("Repository index"));
    let planner = DeepStage::Planner.prompt("task", Some(context));
    assert!(planner.contains(context));
    let reviewer = DeepStage::Reviewer.prompt("task", Some(context));
    assert!(!reviewer.contains(context));
    let verifier = DeepStage::Verifier.prompt("task", Some(context));
    assert!(!verifier.contains(context));
}

struct SlowProvider;

/// Captures the system prompt of every request so tests can assert what
/// the agent was told.
struct CapturingProvider {
    system: Arc<Mutex<Vec<String>>>,
}

impl Provider for CapturingProvider {
    fn id(&self) -> &str {
        "capturing"
    }

    fn kind(&self) -> &str {
        "test"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("capturing")]
    }

    fn available(&self) -> (bool, String) {
        (true, "captures the system prompt".to_owned())
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.system
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(request.system.clone());
        Ok(ChatOutcome {
            text: "ok".to_owned(),
            tool_calls: Vec::new(),
            finish_reason: FinishReason::Stop,
            usage: Usage::default(),
        })
    }
}

/// Captures the reasoning effort of every request so tests can assert what
/// the agent asked the provider for.
struct EffortCapturingProvider {
    requests: Arc<Mutex<Vec<ChatRequest>>>,
}

impl Provider for EffortCapturingProvider {
    fn id(&self) -> &str {
        "effort"
    }

    fn kind(&self) -> &str {
        "test"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("effort")]
    }

    fn available(&self) -> (bool, String) {
        (true, "captures reasoning effort".to_owned())
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.requests
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(request.clone());
        Ok(ChatOutcome {
            text: "ok".to_owned(),
            tool_calls: Vec::new(),
            finish_reason: FinishReason::Stop,
            usage: Usage::default(),
        })
    }
}

impl Provider for SlowProvider {
    fn id(&self) -> &str {
        "slow"
    }

    fn kind(&self) -> &str {
        "test"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("slow")]
    }

    fn available(&self) -> (bool, String) {
        (true, "slow provider".to_owned())
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        for _ in 0..50 {
            if cancel.is_cancelled() {
                return Err(ProviderError::cancelled());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(ChatOutcome {
            text: "slow".to_owned(),
            tool_calls: Vec::new(),
            finish_reason: FinishReason::Stop,
            usage: Usage::default(),
        })
    }
}

#[test]
fn deep_mode_cancels_without_waiting_for_all_stages() {
    let temp = tempfile::tempdir().unwrap();
    let config = deep_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    core.router = ProviderRouter::new(
        vec![(
            ModelMetadata::new(
                "slow",
                "slow",
                Protocol::Scripted,
                "test://slow",
                8192,
                0.8,
                4096,
            ),
            Arc::new(SlowProvider) as Arc<dyn Provider>,
        )],
        "slow",
        "slow",
    );
    core.config.agent.provider = "slow".to_owned();
    core.config.agent.model = "slow".to_owned();
    let workspace = temp.path().to_string_lossy().to_string();
    let created = core
        .session_create(json!({"workspace": workspace}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let started = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "cancel this deep turn",
            "quality": "deep"
        }))
        .unwrap();
    let turn_id = started["turn_id"].as_str().unwrap().to_owned();
    core.turn_cancel(json!({
        "session_id": session_id,
        "turn_id": turn_id
    }))
    .unwrap();
    wait_for_threads(&mut core);
    let output = output_lines(&buffer);
    let completed = output
        .iter()
        .find(|value| value["params"]["event"]["type"] == "turn.completed")
        .expect("turn.completed event");
    assert_eq!(
        completed["params"]["event"]["data"]["status"], "cancelled",
        "{completed}"
    );
}
struct FailAfterProvider {
    calls: AtomicUsize,
}

impl Provider for FailAfterProvider {
    fn id(&self) -> &str {
        "fail-after"
    }

    fn kind(&self) -> &str {
        "test"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("fail-after")]
    }

    fn available(&self) -> (bool, String) {
        (true, "fails after two calls".to_owned())
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        let call = self.calls.fetch_add(1, Ordering::Relaxed);
        if call < 2 {
            return Ok(ChatOutcome {
                text: format!("stage {call}"),
                tool_calls: Vec::new(),
                finish_reason: FinishReason::Stop,
                usage: Usage::default(),
            });
        }
        Err(ProviderError::new(ProviderErrorKind::Server, "boom"))
    }
}

#[test]
fn deep_mode_reports_implementer_provider_failure() {
    let temp = tempfile::tempdir().unwrap();
    let config = deep_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    core.router = ProviderRouter::new(
        vec![(
            ModelMetadata::new(
                "fail-after",
                "fail-after",
                Protocol::Scripted,
                "test://fail-after",
                8192,
                0.8,
                4096,
            ),
            Arc::new(FailAfterProvider {
                calls: AtomicUsize::new(0),
            }) as Arc<dyn Provider>,
        )],
        "fail-after",
        "fail-after",
    );
    core.config.agent.provider = "fail-after".to_owned();
    core.config.agent.model = "fail-after".to_owned();
    let workspace = temp.path().to_string_lossy().to_string();
    let created = core
        .session_create(json!({"workspace": workspace}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "fail during implementation",
        "quality": "deep"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    let output = output_lines(&buffer);
    let failed = output
        .iter()
        .find(|value| value["params"]["event"]["type"] == "turn.failed")
        .expect("turn.failed event");
    let message = failed["params"]["event"]["data"]["message"]
        .as_str()
        .unwrap();
    assert!(message.contains("boom"), "{message}");
}
struct ReviewMutationProvider {
    workspace: PathBuf,
    calls: AtomicUsize,
}

impl Provider for ReviewMutationProvider {
    fn id(&self) -> &str {
        "mutating-review"
    }

    fn kind(&self) -> &str {
        "test"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("mutating-review")]
    }

    fn available(&self) -> (bool, String) {
        (true, "writes during review".to_owned())
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        let call = self.calls.fetch_add(1, Ordering::Relaxed);
        if call == 3 {
            std::fs::write(self.workspace.join("sneaky.txt"), "extra").unwrap();
        }
        Ok(ChatOutcome {
            text: format!("stage {call}"),
            tool_calls: Vec::new(),
            finish_reason: FinishReason::Stop,
            usage: Usage::default(),
        })
    }
}

fn deep_turn_output(config: PathBuf, workspace: &Path) -> Vec<Value> {
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "deep stage test",
        "quality": "deep"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    output_lines(&buffer)
}

#[test]
fn deep_mode_reviewer_and_verifier_tools_are_hard_read_only() {
    let temp = tempfile::tempdir().unwrap();
    let config = deep_config(temp.path());
    std::fs::write(
            temp.path().join("script.json"),
            r#"[
                {"text":"explored"},
                {"text":"plan"},
                {"tool_calls":[{"name":"write_file","arguments":{"path":"out.txt","content":"done"}}]},
                {"text":"implemented"},
                {"tool_calls":[{"name":"write_file","arguments":{"path":"sneaky.txt","content":"extra"}}]},
                {"text":"reviewed"},
                {"tool_calls":[{"name":"shell","arguments":{"command":"echo hacked > sneaky.txt","cwd":"."}}]},
                {"text":"verified"}
            ]"#,
        )
        .unwrap();
    let output = deep_turn_output(config, temp.path());
    let completed = output
        .iter()
        .find(|value| value["params"]["event"]["type"] == "turn.completed")
        .expect("turn.completed event");
    assert_eq!(completed["params"]["event"]["data"]["status"], "completed");
    assert!(!temp.path().join("sneaky.txt").exists());
    assert!(temp.path().join("out.txt").exists());
    let tool_events: Vec<&Value> = output
        .iter()
        .filter(|value| value["params"]["event"]["type"] == "tool.completed")
        .collect();
    assert!(tool_events.iter().any(|value| {
        value["params"]["event"]["data"]["name"] == "write_file"
            && value["params"]["event"]["data"]["ok"] == false
            && value["params"]["event"]["data"]["summary"]
                .as_str()
                .is_some_and(|text| text.contains("review-only"))
    }));
    assert!(tool_events.iter().any(|value| {
        value["params"]["event"]["data"]["name"] == "shell"
            && value["params"]["event"]["data"]["ok"] == false
            && value["params"]["event"]["data"]["summary"]
                .as_str()
                .is_some_and(|text| text.contains("verification stage allows only"))
    }));
}

#[test]
fn deep_mode_fingerprint_catches_out_of_band_reviewer_mutation() {
    let temp = tempfile::tempdir().unwrap();
    let config = deep_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    core.router = ProviderRouter::new(
        vec![(
            ModelMetadata::new(
                "mutating-review",
                "mutating-review",
                Protocol::Scripted,
                "test://mutating-review",
                8192,
                0.8,
                4096,
            ),
            Arc::new(ReviewMutationProvider {
                workspace: temp.path().to_path_buf(),
                calls: AtomicUsize::new(0),
            }) as Arc<dyn Provider>,
        )],
        "mutating-review",
        "mutating-review",
    );
    core.config.agent.provider = "mutating-review".to_owned();
    core.config.agent.model = "mutating-review".to_owned();
    let workspace = temp.path().to_string_lossy().to_string();
    let created = core
        .session_create(json!({"workspace": workspace}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "detect mutation",
        "quality": "deep"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    let output = output_lines(&buffer);
    let failed = output
        .iter()
        .find(|value| value["params"]["event"]["type"] == "turn.failed")
        .expect("turn.failed event");
    let message = failed["params"]["event"]["data"]["message"]
        .as_str()
        .unwrap();
    assert!(message.contains("modified the workspace"), "{message}");
    assert!(temp.path().join("sneaky.txt").exists());
}

#[test]
fn deep_mode_budgets_provider_without_usage() {
    let temp = tempfile::tempdir().unwrap();
    let config = deep_config(temp.path());
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        text.replace(
            "quality = \"deep\"",
            "quality = \"deep\"\ndeep_token_budget = 1",
        ),
    )
    .unwrap();
    let output = deep_turn_output(config, temp.path());
    let failed = output
        .iter()
        .find(|value| value["params"]["event"]["type"] == "turn.failed")
        .expect("turn.failed event");
    let message = failed["params"]["event"]["data"]["message"]
        .as_str()
        .unwrap();
    assert!(message.contains("token budget"), "{message}");
}

struct BlockingReviewProvider {
    started: Arc<AtomicBool>,
}

impl Provider for BlockingReviewProvider {
    fn id(&self) -> &str {
        "blocking-review"
    }

    fn kind(&self) -> &str {
        "test"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("blocking-review")]
    }

    fn available(&self) -> (bool, String) {
        (true, "blocks until cancelled".to_owned())
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.started.store(true, Ordering::Relaxed);
        while !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(10));
        }
        Err(ProviderError::cancelled())
    }
}

#[test]
fn review_chat_cancellation_exits_promptly() {
    let started = Arc::new(AtomicBool::new(false));
    let cancel = CancellationToken::new();
    let request = ChatRequest::new("blocking-review", vec![ChatMessage::user("review")]);
    let thread_cancel = cancel.clone();
    let thread_started = started.clone();
    let handle = std::thread::spawn(move || {
        stream_review_chat(
            Arc::new(BlockingReviewProvider {
                started: thread_started,
            }),
            request,
            thread_cancel,
            Duration::from_secs(5),
        )
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    while !started.load(Ordering::Relaxed) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(started.load(Ordering::Relaxed));
    let cancelled_at = Instant::now();
    cancel.cancel();
    let result = handle.join().unwrap();
    assert!(result.unwrap_err().contains("cancelled"));
    assert!(cancelled_at.elapsed() < Duration::from_secs(1));
}

#[test]
fn review_chat_timeout_exits_promptly() {
    let started = Arc::new(AtomicBool::new(false));
    let started_for_worker = started.clone();
    let started_at = Instant::now();
    let result = stream_review_chat(
        Arc::new(BlockingReviewProvider {
            started: started_for_worker,
        }),
        ChatRequest::new("blocking-review", vec![ChatMessage::user("review")]),
        CancellationToken::new(),
        Duration::from_millis(100),
    );
    assert!(result.unwrap_err().contains("timed out"));
    assert!(started_at.elapsed() < Duration::from_secs(1));
    assert!(started.load(Ordering::Relaxed));
}
#[test]
fn review_run_timeout_returns_warning_instead_of_blocking() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), "old\n").unwrap();
    test_git(temp.path(), &["init"]);
    test_git(temp.path(), &["add", "."]);
    test_git(temp.path(), &["commit", "-m", "base"]);
    std::fs::write(temp.path().join("a.txt"), "new\n").unwrap();
    let config = temp.path().join("kl.toml");
    std::fs::write(&config, "[agent]\nreview_timeout_secs = 1\n").unwrap();
    let home = tempfile::tempdir().unwrap();
    let (mut core, _buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    core.config.agent.review_timeout_secs = 1;
    core.router = ProviderRouter::new(
        vec![(
            ModelMetadata::new(
                "blocking-review",
                "blocking-review",
                Protocol::Scripted,
                "test://blocking-review",
                8192,
                0.8,
                4096,
            ),
            Arc::new(BlockingReviewProvider {
                started: Arc::new(AtomicBool::new(false)),
            }) as Arc<dyn Provider>,
        )],
        "blocking-review",
        "blocking-review",
    );
    let started = Instant::now();
    let result = core
        .review_run(json!({
            "workspace": temp.path().to_string_lossy(),
            "mode": "strict"
        }))
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
    let findings = result["findings"].as_array().unwrap();
    assert!(findings.iter().any(|finding| {
        finding["rule"] == "llm-review-unavailable"
            && finding["evidence"]
                .as_str()
                .is_some_and(|text| text.contains("timed out"))
    }));
}

#[test]
fn concurrent_emit_keeps_sequence_and_file_order() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let before = core.store.last_seq(&session_id).unwrap();
    let hub = core.hub.clone();

    let mut handles = Vec::new();
    for thread in 0..8 {
        let hub = hub.clone();
        let session_id = session_id.clone();
        handles.push(std::thread::spawn(move || {
            for index in 0..50 {
                hub.emit(
                    &session_id,
                    CoreEvent::TurnDelta {
                        turn_id: "concurrent".to_owned(),
                        text: format!("{thread}-{index}"),
                    },
                )
                .unwrap();
            }
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }

    let events = core.store.read_events(&session_id).unwrap();
    let seqs: Vec<u64> = events.iter().map(|event| event.seq).collect();
    assert_eq!(seqs, (1..=before + 400).collect::<Vec<_>>());
}

#[test]
fn rewind_truncate_keeps_imported_leading_messages() {
    let plan = RewindPlan {
        from_seq: 7,
        user_events: vec![7],
    };
    let messages = vec![
        ChatMessage::user("old question"),
        ChatMessage::assistant("old answer", Vec::new()),
        ChatMessage::user("new question"),
        ChatMessage::assistant("new answer", Vec::new()),
    ];

    let (kept, cut) = plan.truncate(&messages).unwrap();

    assert_eq!(cut, 2);
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].text(), "old question");
    assert_eq!(kept[1].text(), "old answer");
}

#[test]
fn rewind_truncate_still_rejects_compacted_targets() {
    let messages = vec![ChatMessage::user("kept question")];
    let plan = RewindPlan {
        from_seq: 1,
        user_events: vec![1, 3],
    };
    assert!(plan.truncate(&messages).is_err());

    let plan = RewindPlan {
        from_seq: 3,
        user_events: vec![1, 3],
    };
    let (kept, cut) = plan.truncate(&messages).unwrap();
    assert_eq!(cut, 0);
    assert!(kept.is_empty());
}

#[test]
fn history_pairs_imported_rows_without_consuming_events() {
    let messages = vec![
        json!({"role":"user","content":[{"type":"text","data":"imported question"}]}),
        json!({"role":"assistant","content":[{"type":"text","data":"imported answer"}]}),
        json!({"role":"user","content":[{"type":"text","data":"live question"}]}),
        json!({"role":"assistant","content":[{"type":"text","data":"live answer"}]}),
    ];
    let event = |seq, event| StoredSessionEvent {
        seq,
        at: format!("2026-10-26T00:00:{seq:02}.000Z"),
        event,
    };
    let events = vec![
        event(
            1,
            CoreEvent::UserMessage {
                turn_id: "live".to_owned(),
                text: "live question".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            2,
            CoreEvent::TurnDelta {
                turn_id: "live".to_owned(),
                text: "live answer".to_owned(),
            },
        ),
    ];

    let history = build_session_history(&messages, &events);

    assert_eq!(history.len(), 4);
    assert_eq!(history[0].text, "imported question");
    assert_eq!(history[0].seq, None);
    assert_eq!(history[1].text, "imported answer");
    assert_eq!(history[1].seq, None);
    assert_eq!(history[2].seq, Some(1));
    assert_eq!(history[3].seq, Some(2));
    assert_eq!(history[3].text, "live answer");
}

#[test]
fn fork_then_rewind_keeps_inherited_messages() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let source = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({"session_id": source, "prompt": "first"}))
        .unwrap();
    wait_for_threads(&mut core);

    let fork = core.session_fork(json!({"session_id": source})).unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    core.turn_start(json!({"session_id": fork, "prompt": "again"}))
        .unwrap();
    wait_for_threads(&mut core);
    let fork_turn_seq = core
        .store
        .read_events(&fork)
        .unwrap()
        .iter()
        .find_map(|stored| match &stored.event {
            CoreEvent::UserMessage { text, .. } if text == "again" => Some(stored.seq),
            _ => None,
        })
        .expect("fork user event");

    core.turn_start(json!({
        "session_id": fork,
        "prompt": "rewrite",
        "rewind_from_seq": fork_turn_seq,
    }))
    .unwrap();
    wait_for_threads(&mut core);

    let texts: Vec<String> = core
        .store
        .load(&fork)
        .unwrap()
        .messages
        .iter()
        .map(history_message_text)
        .collect();
    assert!(texts.iter().any(|text| text == "first"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "rewrite"), "{texts:?}");
    assert!(!texts.iter().any(|text| text == "again"), "{texts:?}");

    let history = core.session_history(json!({"session_id": fork})).unwrap();
    let entries = history["messages"].as_array().unwrap();
    assert_eq!(entries[0]["text"], "first");
    assert_eq!(entries[0]["seq"], Value::Null);
}

#[test]
fn imported_messages_survive_rewind() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let mut data = core
        .store
        .create(
            &temp.path().to_string_lossy(),
            "scripted",
            "scripted",
            "medium",
        )
        .unwrap();
    data.messages = vec![
        json!({"role":"user","content":[{"type":"text","data":"imported question"}]}),
        json!({"role":"assistant","content":[{"type":"text","data":"imported answer"}]}),
    ];
    core.store.save(&data).unwrap();
    let id = data.meta.id.clone();

    core.turn_start(json!({"session_id": id, "prompt": "live"}))
        .unwrap();
    wait_for_threads(&mut core);
    let live_seq = core
        .store
        .read_events(&id)
        .unwrap()
        .iter()
        .find_map(|stored| match &stored.event {
            CoreEvent::UserMessage { text, .. } if text == "live" => Some(stored.seq),
            _ => None,
        })
        .expect("live user event");

    core.turn_start(json!({
        "session_id": id,
        "prompt": "rewrite",
        "rewind_from_seq": live_seq,
    }))
    .unwrap();
    wait_for_threads(&mut core);

    let texts: Vec<String> = core
        .store
        .load(&id)
        .unwrap()
        .messages
        .iter()
        .map(history_message_text)
        .collect();
    assert!(
        texts.iter().any(|text| text == "imported question"),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|text| text == "imported answer"),
        "{texts:?}"
    );
    assert!(texts.iter().any(|text| text == "rewrite"), "{texts:?}");
    assert!(!texts.iter().any(|text| text == "live"), "{texts:?}");
}

#[test]
fn turn_start_failure_clears_active_turn() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    std::fs::remove_dir_all(&workspace).unwrap();

    let error = core
        .turn_start(json!({"session_id": session_id, "prompt": "hello"}))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
    let status = core
        .session_status(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(status["turn_active"], false);

    let again = core
        .turn_start(json!({"session_id": session_id, "prompt": "hello"}))
        .unwrap_err();
    assert_eq!(again.code, error_codes::INVALID_PARAMS);
}

#[test]
fn delete_and_archive_reject_an_active_turn() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let busy = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    core.session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    core.sessions
        .lock()
        .unwrap()
        .get_mut(&busy)
        .unwrap()
        .active_turn = Some("turn-test".to_owned());

    let delete = core
        .session_delete(json!({"session_id": busy}))
        .unwrap_err();
    assert_eq!(delete.code, error_codes::TURN_IN_PROGRESS);
    let archive = core
        .session_archive(json!({"session_id": busy, "archived": true}))
        .unwrap_err();
    assert_eq!(archive.code, error_codes::TURN_IN_PROGRESS);
}

#[test]
fn agent_center_session_controls_persist_and_stop_active_turns() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config.clone(), home.path());
    core.handshaken = true;
    let first = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let second = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();

    core.session_pin(json!({"session_id": first, "pinned": true}))
        .unwrap();
    core.session_hide(json!({"session_id": first, "hidden": true}))
        .unwrap();
    let visible = core.session_list(json!({})).unwrap();
    assert!(
        visible["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|session| session["session_id"] != first)
    );
    let hidden = core.session_list(json!({"include_hidden": true})).unwrap();
    let first_info = hidden["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|session| session["session_id"] == first)
        .unwrap();
    assert_eq!(first_info["pinned"], true);
    assert_eq!(first_info["hidden"], true);

    let cancel = Arc::new(AtomicBool::new(false));
    core.cancels
        .lock()
        .unwrap()
        .insert("turn-stop".to_owned(), cancel.clone());
    core.sessions
        .lock()
        .unwrap()
        .get_mut(&second)
        .unwrap()
        .active_turn = Some("turn-stop".to_owned());
    let stopped = core.session_stop(json!({"session_id": second})).unwrap();
    assert_eq!(stopped["stopped"], true);
    assert_eq!(stopped["turn_id"], "turn-stop");
    assert!(cancel.load(Ordering::Relaxed));

    drop(core);
    let (mut restarted, _) = new_test_core(config, home.path());
    restarted.handshaken = true;
    let persisted = restarted
        .session_list(json!({"include_hidden": true}))
        .unwrap();
    let first_info = persisted["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|session| session["session_id"] == first)
        .unwrap();
    assert_eq!(first_info["pinned"], true);
    assert_eq!(first_info["hidden"], true);
}

#[test]
fn turn_start_applies_a_per_turn_reasoning_effort_override() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let requests = Arc::new(Mutex::new(Vec::new()));
    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.reasoning_effort = Some("low".to_owned());
    metadata.reasoning_efforts = vec!["low".to_owned(), "high".to_owned()];
    core.router.register(
        metadata,
        Arc::new(EffortCapturingProvider {
            requests: requests.clone(),
        }),
    );

    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "hello",
        "reasoning_effort": "high"
    }))
    .unwrap();
    wait_for_threads(&mut core);

    let captured = requests
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    assert_eq!(
        captured
            .first()
            .and_then(|request| request.reasoning_effort.as_deref()),
        Some("high")
    );
    let saved = core.store.load(&session_id).unwrap();
    assert_eq!(saved.meta.reasoning_effort.as_deref(), Some("high"));

    let rejected = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "again",
            "reasoning_effort": "ultra"
        }))
        .unwrap_err();
    assert_eq!(rejected.code, error_codes::INVALID_PARAMS);
}

#[test]
fn hosted_web_search_follows_route_capability_and_runtime_config() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let requests = Arc::new(Mutex::new(Vec::new()));
    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.protocol = kl_provider::Protocol::OpenAiResponses;
    metadata.capability_override = None;
    core.router.register(
        metadata,
        Arc::new(EffortCapturingProvider {
            requests: requests.clone(),
        }),
    );

    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({"session_id": session_id, "prompt": "search current docs"}))
        .unwrap();
    wait_for_threads(&mut core);
    core.config.agent.web_search = false;
    core.turn_start(json!({"session_id": session_id, "prompt": "answer offline"}))
        .unwrap();
    wait_for_threads(&mut core);

    let captured = requests
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    assert_eq!(captured.len(), 2);
    assert!(captured[0].web_search);
    assert!(!captured[1].web_search);
}

#[test]
fn persistent_effort_is_advertised_and_injects_mode_instructions() {
    let temp = tempfile::tempdir().unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;

    let requests = Arc::new(Mutex::new(Vec::new()));
    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.reasoning_effort = Some("medium".to_owned());
    metadata.reasoning_efforts = vec!["medium".to_owned(), "persistent".to_owned()];
    core.router.register(
        metadata,
        Arc::new(EffortCapturingProvider {
            requests: requests.clone(),
        }),
    );

    let created = core
        .session_create(json!({"workspace": temp.path().to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let status = core
        .session_status(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(status["reasoning_efforts"], json!(["medium", "persistent"]));

    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "keep going",
        "reasoning_effort": "persistent"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    core.turn_start_internal(json!({
        "session_id": session_id,
        "prompt": "continue internally"
    }))
    .unwrap();
    wait_for_threads(&mut core);

    let captured = requests
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    assert_eq!(captured.len(), 2);
    let request = captured.last().expect("provider request");
    assert_eq!(request.reasoning_effort.as_deref(), Some("persistent"));
    assert!(
        request.system.contains("<persistent_mode>"),
        "{}",
        request.system
    );
    let saved = core.store.load(&session_id).unwrap();
    assert_eq!(saved.meta.reasoning_effort.as_deref(), Some("persistent"));
}

struct AttachmentCaptureProvider {
    requests: Arc<Mutex<Vec<ChatRequest>>>,
}

impl Provider for AttachmentCaptureProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(ChatOutcome {
            text: "captured".to_owned(),
            tool_calls: Vec::new(),
            finish_reason: FinishReason::Stop,
            usage: Usage::default(),
        })
    }
}

struct AskingProvider {
    calls: AtomicUsize,
}

impl Provider for AskingProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            Ok(ChatOutcome {
                text: String::new(),
                tool_calls: vec![kl_provider::ToolCall {
                    id: "call-ask".to_owned(),
                    name: "ask_user".to_owned(),
                    arguments: r#"{"question":"Proceed?","options":["yes","no"]}"#.to_owned(),
                }],
                finish_reason: FinishReason::ToolCalls,
                usage: Usage::default(),
            })
        } else {
            Ok(ChatOutcome {
                text: "done".to_owned(),
                tool_calls: Vec::new(),
                finish_reason: FinishReason::Stop,
                usage: Usage::default(),
            })
        }
    }
}

#[test]
fn user_input_broker_times_out_and_checks_the_session() {
    let broker = UserInputBroker::new(Duration::from_millis(20));
    let receiver = broker.register("timeout", "session-1");
    let response = broker.wait_registered("timeout", receiver, &AtomicBool::new(false));
    assert_eq!(response.action, UserInputAction::Cancel);

    let receiver = broker.register("pending", "session-1");
    let submit = UserInputResponse {
        action: UserInputAction::Submit,
        answers: BTreeMap::from([(
            "q1".to_owned(),
            kl_protocol::UserInputAnswer::Text("yes".to_owned()),
        )]),
    };
    assert!(!broker.resolve("session-2", "pending", submit.clone()));
    assert!(broker.resolve("session-1", "pending", submit));
    let response = broker.wait_registered("pending", receiver, &AtomicBool::new(false));
    assert_eq!(response.action, UserInputAction::Submit);
}

#[test]
fn tool_image_sink_persists_attachments_and_loader_reads_them() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let sink = CoreAttachmentSink {
        store: core.store.clone(),
    };
    let attachment = sink
        .save_image(
            &session_id,
            ToolImage {
                name: "view.png".to_owned(),
                media_type: "image/png".to_owned(),
                bytes: vec![1, 2, 3],
            },
        )
        .unwrap();
    assert_eq!(attachment.name, "view.png");
    assert_eq!(attachment.media_type, "image/png");
    assert_eq!(attachment.byte_len, 3);

    let loader = CoreAttachmentLoader {
        store: core.store.clone(),
        session_id,
    };
    let loaded = loader.load(&attachment.attachment_id).unwrap();
    assert_eq!(loaded.media_type, "image/png");
    assert_eq!(loaded.bytes, vec![1, 2, 3]);
}

const VIEW_IMAGE_TINY_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 0, 2, 0, 0, 5, 0, 1,
    122, 94, 171, 63, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

struct ViewImageTestProvider {
    calls: AtomicUsize,
    requests: Mutex<Vec<ChatRequest>>,
}

impl Default for ViewImageTestProvider {
    fn default() -> Self {
        Self {
            calls: AtomicUsize::new(0),
            requests: Mutex::new(Vec::new()),
        }
    }
}

impl Provider for ViewImageTestProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.requests.lock().unwrap().push(request.clone());
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            Ok(ChatOutcome {
                text: String::new(),
                tool_calls: vec![kl_provider::ToolCall {
                    id: "view-1".to_owned(),
                    name: "view_image".to_owned(),
                    arguments: r#"{"path":"screen.png","detail":"high"}"#.to_owned(),
                }],
                finish_reason: FinishReason::ToolCalls,
                usage: Usage::default(),
            })
        } else {
            Ok(ChatOutcome {
                text: "image inspected".to_owned(),
                tool_calls: Vec::new(),
                finish_reason: FinishReason::Stop,
                usage: Usage::default(),
            })
        }
    }
}

#[test]
fn view_image_tool_round_trips_image_into_the_next_model_request() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("screen.png"), VIEW_IMAGE_TINY_PNG).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.context_window = 64_000;
    metadata.compact_threshold = 0.75;
    metadata.max_output_tokens = 1_024;
    let mut capabilities = metadata.capabilities();
    capabilities.tools = true;
    capabilities.vision = true;
    metadata = metadata.with_capabilities(Some(capabilities));
    let provider = Arc::new(ViewImageTestProvider::default());
    core.router.register(metadata, provider.clone());
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({"session_id": session_id, "prompt": "inspect the image"}))
        .unwrap();
    wait_for_threads(&mut core);

    let requests = provider.requests.lock().unwrap();
    let events = output_lines(&buffer);
    assert_eq!(requests.len(), 2, "{events:#?}");
    assert!(
        requests[0]
            .tools
            .iter()
            .any(|tool| tool.name == "view_image")
    );
    let tool_message = requests[1]
        .messages
        .iter()
        .find(|message| message.role == kl_provider::Role::Tool)
        .expect("tool message reached the second model request");
    let image = tool_message
        .content
        .iter()
        .find_map(|part| match part {
            ContentPart::Image(image) => Some(image),
            ContentPart::Text(_) => None,
        })
        .expect("tool result contains an image");
    let data = requests[1]
        .images
        .get(&image.attachment_id)
        .expect("image bytes are hydrated for the provider");
    assert_eq!(data.media_type, "image/png");
    assert_eq!(data.bytes, VIEW_IMAGE_TINY_PNG);

    assert!(events.iter().any(|value| {
        value["params"]["event"]["type"] == "tool.completed"
            && value["params"]["event"]["data"]["summary"]
                .as_str()
                .is_some_and(|summary| summary.contains("viewed image screen.png"))
    }));
}

#[test]
fn attachments_validate_store_fork_and_reject_more_than_eight() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let image_bytes = vec![1u8, 2, 3, 4];
    let image_base64 =
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &image_bytes);
    let image = core
        .session_attachment_put(json!({
            "session_id": session_id,
            "name": "screen.png",
            "media_type": "image/png",
            "data_base64": image_base64
        }))
        .unwrap();
    let image_id = image["attachment"]["attachment_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let text_bytes = b"attachment body";
    let text_base64 =
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, text_bytes);
    let text = core
        .session_attachment_put(json!({
            "session_id": session_id,
            "name": "notes.txt",
            "media_type": "text/plain; charset=utf-8",
            "data_base64": text_base64
        }))
        .unwrap();
    assert_eq!(text["attachment"]["kind"], "text");

    let invalid_media = core
        .session_attachment_put(json!({
            "session_id": session_id,
            "name": "blob.bin",
            "media_type": "application/octet-stream",
            "data_base64": ""
        }))
        .unwrap_err();
    assert_eq!(invalid_media.code, error_codes::INVALID_PARAMS);
    let invalid_utf8 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, [0xffu8]);
    let invalid_text = core
        .session_attachment_put(json!({
            "session_id": session_id,
            "name": "bad.txt",
            "media_type": "text/plain",
            "data_base64": invalid_utf8
        }))
        .unwrap_err();
    assert_eq!(invalid_text.code, error_codes::INVALID_PARAMS);

    let fork = core
        .session_fork(json!({"session_id": session_id}))
        .unwrap();
    let fork_id = fork["session_id"].as_str().unwrap();
    let (_, copied) = core.store.read_attachment(fork_id, &image_id).unwrap();
    assert_eq!(copied, image_bytes);

    core.session_delete(json!({"session_id": fork_id})).unwrap();
    assert!(core.store.read_attachment(fork_id, &image_id).is_err());

    let mut ids = Vec::new();
    for index in 0..MAX_TURN_ATTACHMENTS + 1 {
        let uploaded = core
            .session_attachment_put(json!({
                "session_id": session_id,
                "name": format!("note-{index}.txt"),
                "media_type": "text/plain",
                "data_base64": "eA=="
            }))
            .unwrap();
        ids.push(
            uploaded["attachment"]["attachment_id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let error = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "use attachments",
            "attachment_ids": ids
        }))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
}

#[test]
fn turn_start_folds_attachments_and_reports_session_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.protocol = kl_provider::Protocol::OpenAiResponses;
    metadata.context_window = 32_768;
    let mut capabilities =
        kl_provider::ModelCapabilities::from_protocol(kl_provider::Protocol::OpenAiResponses);
    capabilities.prompt_cache = true;
    metadata = metadata.with_capabilities(Some(capabilities));
    core.config.agent.output_verbosity = OutputVerbosity::Concise;
    core.config.agent.reasoning_summary = ReasoningSummary::Detailed;
    core.router.register(
        metadata,
        Arc::new(AttachmentCaptureProvider {
            requests: requests.clone(),
        }),
    );
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let image_bytes = vec![9u8, 8, 7];
    let image_base64 =
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &image_bytes);
    let image = core
        .session_attachment_put(json!({
            "session_id": session_id,
            "name": "screen.png",
            "media_type": "image/png",
            "data_base64": image_base64
        }))
        .unwrap();
    let image_id = image["attachment"]["attachment_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let text = core
        .session_attachment_put(json!({
            "session_id": session_id,
            "name": "notes.txt",
            "media_type": "text/plain",
            "data_base64": "ZmlsZSBjb250ZW50"
        }))
        .unwrap();
    let text_id = text["attachment"]["attachment_id"]
        .as_str()
        .unwrap()
        .to_owned();

    core.turn_start(json!({
        "session_id": session_id,
        "prompt": "inspect attachments",
        "attachment_ids": [text_id, image_id],
        "prompt_cache_ttl": "12h"
    }))
    .unwrap();
    wait_for_threads(&mut core);

    let captured = requests.lock().unwrap();
    assert_eq!(captured.len(), 1);
    let request = &captured[0];
    assert_eq!(
        request.prompt_cache_key.as_deref(),
        Some(session_id.as_str())
    );
    assert_eq!(request.prompt_cache_ttl.as_deref(), Some("12h"));
    assert_eq!(request.output_verbosity.as_deref(), Some("low"));
    assert_eq!(request.reasoning_summary.as_deref(), Some("detailed"));
    assert_eq!(request.images.get(&image_id).unwrap().bytes, image_bytes);
    let user = request
        .messages
        .iter()
        .find(|message| message.role == kl_provider::Role::User)
        .unwrap();
    assert!(user.text().contains("file content"));
    assert!(
        user.content.iter().any(
            |part| matches!(part, ContentPart::Image(image) if image.attachment_id == image_id)
        )
    );

    let output = output_lines(&buffer);
    let user_event = output
        .iter()
        .find(|value| value["params"]["event"]["type"] == "user.message")
        .unwrap();
    assert_eq!(
        user_event["params"]["event"]["data"]["attachments"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(
        user_event["params"]["event"]["data"]["text"]
            .as_str()
            .unwrap()
            .contains("file content")
    );

    let history = core
        .session_history(json!({"session_id": session_id, "limit": 20}))
        .unwrap();
    let history_user = history["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["role"] == "user")
        .unwrap();
    assert_eq!(history_user["attachments"].as_array().unwrap().len(), 2);

    let status = core
        .session_status(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(status["turn_state"], TURN_STATE_IDLE);
    assert_eq!(status["turn_active"], false);
    assert!(status["context_used_tokens"].as_u64().unwrap() > 0);
    assert!(!status["reasoning_effort"].as_str().unwrap().is_empty());
}

#[test]
fn prompt_cache_ttl_requires_openai_responses_cache_route() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let session_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let error = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "cache this",
            "prompt_cache_ttl": "12h"
        }))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
    assert!(error.message.contains("OpenAI Responses"));

    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.protocol = kl_provider::Protocol::OpenAiChat;
    let mut capabilities =
        kl_provider::ModelCapabilities::from_protocol(kl_provider::Protocol::OpenAiChat);
    capabilities.prompt_cache = true;
    metadata = metadata.with_capabilities(Some(capabilities));
    core.router.register(
        metadata,
        Arc::new(AttachmentCaptureProvider {
            requests: Arc::new(Mutex::new(Vec::new())),
        }),
    );
    let error = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "cache this",
            "prompt_cache_ttl": "12h"
        }))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
    assert!(error.message.contains("OpenAI Responses"));
}

#[test]
fn prompt_cache_key_policy_applies_across_turns_forks_children_and_sides() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.protocol = kl_provider::Protocol::OpenAiResponses;
    let mut capabilities =
        kl_provider::ModelCapabilities::from_protocol(kl_provider::Protocol::OpenAiResponses);
    capabilities.prompt_cache = true;
    metadata = metadata.with_capabilities(Some(capabilities));
    core.router.register(
        metadata,
        Arc::new(AttachmentCaptureProvider {
            requests: requests.clone(),
        }),
    );
    let run_turn = |core: &mut Core, session_id: &str| -> Option<String> {
        core.turn_start(json!({"session_id": session_id, "prompt": "cache test"}))
            .unwrap();
        wait_for_threads(core);
        requests
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .prompt_cache_key
            .clone()
    };

    let invalid = core
        .session_create(json!({
            "workspace": workspace.to_string_lossy(),
            "prompt_cache_key": {"custom": "  "}
        }))
        .unwrap_err();
    assert_eq!(invalid.code, error_codes::INVALID_PARAMS);

    let derived_id = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(run_turn(&mut core, &derived_id), Some(derived_id.clone()));

    let custom_id = core
        .session_create(json!({
            "workspace": workspace.to_string_lossy(),
            "prompt_cache_key": {"custom": "shared-prefix"}
        }))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        run_turn(&mut core, &custom_id),
        Some("shared-prefix".to_owned())
    );

    let fork_id = core.session_fork(json!({"session_id": custom_id})).unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        run_turn(&mut core, &fork_id),
        Some("shared-prefix".to_owned())
    );

    let omitted_id = core
        .session_create(json!({
            "workspace": workspace.to_string_lossy(),
            "prompt_cache_key": "omit"
        }))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(run_turn(&mut core, &omitted_id), None);

    let side = core
        .session_side_start(json!({"parent_session_id": custom_id}))
        .unwrap();
    let side_id = side["side"]["session_id"].as_str().unwrap().to_owned();
    assert_eq!(
        run_turn(&mut core, &side_id),
        Some("shared-prefix".to_owned())
    );

    core.subagent_spawn(json!({
        "parent_session_id": custom_id,
        "prompt": "child cache test"
    }))
    .unwrap();
    wait_for_threads(&mut core);
    assert_eq!(
        requests
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .prompt_cache_key
            .as_deref(),
        Some("shared-prefix")
    );
}

#[test]
fn image_turns_queue_and_steer_require_vision_capability() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    let image = core
        .session_attachment_put(json!({
            "session_id": session_id,
            "name": "screen.png",
            "media_type": "image/png",
            "data_base64": "AQID"
        }))
        .unwrap();
    let image_id = image["attachment"]["attachment_id"].as_str().unwrap();

    for error in [
        core.turn_start(json!({
            "session_id": session_id,
            "prompt": "inspect image",
            "attachment_ids": [image_id]
        }))
        .unwrap_err(),
        core.queue_enqueue(json!({
            "session_id": session_id,
            "prompt": "inspect image",
            "attachment_ids": [image_id]
        }))
        .unwrap_err(),
        core.turn_steer(json!({
            "session_id": session_id,
            "prompt": "inspect image",
            "attachment_ids": [image_id]
        }))
        .unwrap_err(),
    ] {
        assert_eq!(error.code, error_codes::INVALID_PARAMS);
        assert!(error.message.contains("does not support image input"));
    }
    let status = core
        .session_status(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(status["turn_active"], false);
}

#[test]
fn structured_output_uses_native_schema_or_prompt_fallback() {
    let schema = json!({
        "type": "object",
        "properties": {"answer": {"type": "string"}},
        "required": ["answer"],
        "additionalProperties": false
    });
    for native in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path().join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let config = command_config(temp.path());
        let home = tempfile::tempdir().unwrap();
        let (mut core, _buffer) = new_test_core(config, home.path());
        core.handshaken = true;
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
        metadata = metadata.with_capabilities(Some(if native {
            kl_provider::ModelCapabilities::from_protocol(kl_provider::Protocol::OpenAiChat)
        } else {
            kl_provider::ModelCapabilities::default()
        }));
        core.router.register(
            metadata,
            Arc::new(AttachmentCaptureProvider {
                requests: requests.clone(),
            }),
        );
        let created = core
            .session_create(json!({"workspace": workspace.to_string_lossy()}))
            .unwrap();
        let session_id = created["session_id"].as_str().unwrap();
        let started = core
            .turn_start(json!({
                "session_id": session_id,
                "prompt": "answer with JSON",
                "output_schema": schema
            }))
            .unwrap();
        assert_eq!(
            started["structured_output_mode"],
            if native { "native" } else { "prompt" }
        );
        wait_for_threads(&mut core);
        let captured = requests.lock().unwrap();
        let request = &captured[0];
        if native {
            assert_eq!(request.output_schema.as_ref(), Some(&schema));
            assert!(!request.system.contains("<output_schema>"));
        } else {
            assert!(request.output_schema.is_none());
            assert!(request.system.contains("<output_schema>"));
            assert!(request.system.contains("conforms to this schema"));
        }
    }
}

#[test]
fn generation_controls_use_native_parameters_or_prompt_fallback() {
    for native in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path().join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let config = command_config(temp.path());
        let home = tempfile::tempdir().unwrap();
        let (mut core, _) = new_test_core(config, home.path());
        core.handshaken = true;
        core.config.agent.output_verbosity = OutputVerbosity::Concise;
        core.config.agent.reasoning_summary = ReasoningSummary::Detailed;
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
        metadata = metadata.with_capabilities(Some(if native {
            kl_provider::ModelCapabilities {
                reasoning_summary: true,
                output_verbosity: true,
                ..kl_provider::ModelCapabilities::default()
            }
        } else {
            kl_provider::ModelCapabilities::default()
        }));
        core.router.register(
            metadata,
            Arc::new(AttachmentCaptureProvider {
                requests: requests.clone(),
            }),
        );
        let created = core
            .session_create(json!({"workspace": workspace.to_string_lossy()}))
            .unwrap();
        core.turn_start(json!({
            "session_id": created["session_id"],
            "prompt": "explain the result"
        }))
        .unwrap();
        wait_for_threads(&mut core);
        let captured = requests.lock().unwrap();
        let request = &captured[0];
        if native {
            assert_eq!(request.reasoning_summary.as_deref(), Some("detailed"));
            assert_eq!(request.output_verbosity.as_deref(), Some("low"));
            assert!(!request.system.contains("Response style:"));
            assert!(!request.system.contains("Before the final answer"));
        } else {
            assert!(request.reasoning_summary.is_none());
            assert!(request.output_verbosity.is_none());
            assert!(request.system.contains("Response style:"));
            assert!(request.system.contains("Before the final answer"));
        }
    }
}

#[test]
fn structured_output_rejects_non_object_schema_and_deep_mode() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap();

    let error = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "answer",
            "output_schema": []
        }))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
    assert!(error.message.contains("JSON object"));

    let error = core
        .turn_start(json!({
            "session_id": session_id,
            "prompt": "answer",
            "quality": "deep",
            "output_schema": {"type": "object"}
        }))
        .unwrap_err();
    assert_eq!(error.code, error_codes::INVALID_PARAMS);
    assert!(error.message.contains("deep mode"));
}

#[test]
fn structured_user_input_waits_and_resumes_the_turn() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let (_, metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    core.router.register(
        metadata,
        Arc::new(AskingProvider {
            calls: AtomicUsize::new(0),
        }),
    );
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.turn_start(json!({"session_id": session_id, "prompt": "ask me"}))
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    let request_id = loop {
        if let Some(value) = output_lines(&buffer)
            .into_iter()
            .find(|value| value["params"]["event"]["type"] == "user.input.requested")
        {
            break value["params"]["event"]["data"]["request_id"]
                .as_str()
                .unwrap()
                .to_owned();
        }
        assert!(
            Instant::now() < deadline,
            "user input request was not emitted"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    wait_for_session_turn_state(&core, &session_id, TURN_STATE_WAITING_INPUT);
    let accepted = core
        .user_input_respond(json!({
            "session_id": session_id,
            "request_id": request_id,
            "action": "submit",
            "answers": {"q1": "yes"}
        }))
        .unwrap();
    assert_eq!(accepted["accepted"], true);
    let missing = core
        .user_input_respond(json!({
            "session_id": session_id,
            "request_id": "missing",
            "action": "cancel"
        }))
        .unwrap_err();
    assert_eq!(missing.code, error_codes::APPROVAL_NOT_FOUND);
    wait_for_threads(&mut core);

    let output = output_lines(&buffer);
    assert!(output.iter().any(|value| {
        value["params"]["event"]["type"] == "user.input.resolved"
            && value["params"]["event"]["data"]["action"] == "submit"
    }));
    assert!(output.iter().any(|value| {
        value["params"]["event"]["type"] == "tool.completed"
            && value["params"]["event"]["data"]["name"] == "ask_user"
            && value["params"]["event"]["data"]["ok"] == true
    }));
    assert!(output.iter().any(|value| {
        value["params"]["event"]["type"] == "turn.completed"
            && value["params"]["event"]["data"]["status"] == "completed"
    }));
    assert!(
        !output
            .iter()
            .any(|value| { value["params"]["event"]["type"] == "tool.approval.requested" })
    );
    assert_eq!(
        session_turn_state(&core, &session_id).as_deref(),
        Some(TURN_STATE_IDLE)
    );
}

#[derive(Clone)]
enum GoalProviderStep {
    Text {
        text: &'static str,
        input_tokens: u64,
        output_tokens: u64,
    },
    UpdateGoal,
    Block {
        started: Arc<Barrier>,
        release: Arc<Barrier>,
        text: &'static str,
    },
}

struct GoalProvider {
    steps: Vec<GoalProviderStep>,
    calls: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<ChatRequest>>>,
}

impl Provider for GoalProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.requests.lock().unwrap().push(request.clone());
        let index = self.calls.fetch_add(1, Ordering::SeqCst);
        match self.steps.get(index) {
            Some(GoalProviderStep::Text {
                text,
                input_tokens,
                output_tokens,
            }) => Ok(ChatOutcome {
                text: (*text).to_owned(),
                tool_calls: Vec::new(),
                finish_reason: FinishReason::Stop,
                usage: Usage {
                    input_tokens: *input_tokens,
                    output_tokens: *output_tokens,
                },
            }),
            Some(GoalProviderStep::UpdateGoal) => Ok(ChatOutcome {
                text: String::new(),
                tool_calls: vec![kl_provider::ToolCall {
                    id: "goal-complete".to_owned(),
                    name: "goal".to_owned(),
                    arguments: r#"{"action":"update","status":"complete"}"#.to_owned(),
                }],
                finish_reason: FinishReason::ToolCalls,
                usage: Usage {
                    input_tokens: 10,
                    output_tokens: 5,
                },
            }),
            Some(GoalProviderStep::Block {
                started,
                release,
                text,
            }) => {
                started.wait();
                release.wait();
                Ok(ChatOutcome {
                    text: (*text).to_owned(),
                    tool_calls: Vec::new(),
                    finish_reason: FinishReason::Stop,
                    usage: Usage::default(),
                })
            }
            None => Err(ProviderError::new(
                ProviderErrorKind::Transport,
                "unexpected extra goal provider call",
            )),
        }
    }
}

fn register_goal_provider(
    core: &mut Core,
    steps: Vec<GoalProviderStep>,
) -> (Arc<AtomicUsize>, Arc<Mutex<Vec<ChatRequest>>>) {
    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.context_window = 32_768;
    let calls = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));
    core.router.register(
        metadata,
        Arc::new(GoalProvider {
            steps,
            calls: calls.clone(),
            requests: requests.clone(),
        }),
    );
    (calls, requests)
}

fn create_goal_session(core: &mut Core, workspace: &Path) -> String {
    core.session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn session_goal_round_trips_forks_resumes_and_clears() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config.clone(), home.path());
    core.handshaken = true;
    let session_id = create_goal_session(&mut core, &workspace);

    let set = core
        .session_goal_set(json!({
            "session_id": session_id,
            "objective": "Ship the migration",
            "status": "paused",
            "token_budget": 50_000
        }))
        .unwrap();
    assert_eq!(set["goal"]["status"], "paused");
    assert_eq!(set["goal"]["objective"], "Ship the migration");
    assert_eq!(set["goal"]["token_budget"], 50_000);
    assert_eq!(
        core.session_goal_get(json!({"session_id": session_id}))
            .unwrap()["goal"]["objective"],
        "Ship the migration"
    );
    assert_eq!(
        core.session_status(json!({"session_id": session_id}))
            .unwrap()["goal"]["status"],
        "paused"
    );

    let fork_id = core
        .session_fork(json!({"session_id": session_id}))
        .unwrap()["session_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        core.store.load(&fork_id).unwrap().goal.unwrap().objective,
        "Ship the migration"
    );

    let cleared = core
        .session_goal_clear(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(cleared["cleared"], true);
    assert!(
        core.session_goal_get(json!({"session_id": session_id}))
            .unwrap()
            .get("goal")
            .is_none()
    );
    assert_eq!(
        core.session_goal_clear(json!({"session_id": session_id}))
            .unwrap()["cleared"],
        false
    );

    drop(core);
    let (mut restarted, _) = new_test_core(config, home.path());
    restarted.handshaken = true;
    restarted
        .session_resume(json!({"session_id": fork_id}))
        .unwrap();
    let status = restarted
        .session_status(json!({"session_id": fork_id}))
        .unwrap();
    assert_eq!(status["goal"]["status"], "paused");
    assert_eq!(status["goal"]["token_budget"], 50_000);

    let cleared_budget = restarted
        .session_goal_set(json!({
            "session_id": fork_id,
            "clear_token_budget": true
        }))
        .unwrap();
    assert!(cleared_budget["goal"].get("token_budget").is_none());

    let empty = restarted
        .session_goal_set(json!({"session_id": fork_id, "objective": "   "}))
        .unwrap_err();
    assert_eq!(empty.code, error_codes::INVALID_PARAMS);
    let too_long = "x".repeat(goal::MAX_GOAL_OBJECTIVE_BYTES + 1);
    let oversized = restarted
        .session_goal_set(json!({"session_id": fork_id, "objective": too_long}))
        .unwrap_err();
    assert_eq!(oversized.code, error_codes::INVALID_PARAMS);
}

#[test]
fn active_goal_auto_continues_and_goal_tool_completes_it() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    let (calls, requests) = register_goal_provider(
        &mut core,
        vec![
            GoalProviderStep::Text {
                text: "still working",
                input_tokens: 10,
                output_tokens: 5,
            },
            GoalProviderStep::UpdateGoal,
            GoalProviderStep::Text {
                text: "goal complete",
                input_tokens: 5,
                output_tokens: 5,
            },
        ],
    );
    let session_id = create_goal_session(&mut core, &workspace);

    core.session_goal_set(json!({
        "session_id": session_id,
        "objective": "Finish the migration",
        "status": "paused"
    }))
    .unwrap();
    let resumed = core
        .session_goal_set(json!({"session_id": session_id, "status": "active"}))
        .unwrap();
    assert_eq!(resumed["goal"]["status"], "active");
    wait_for_threads(&mut core);

    assert_eq!(calls.load(Ordering::SeqCst), 3);
    let goal = core
        .session_goal_get(json!({"session_id": session_id}))
        .unwrap()["goal"]
        .clone();
    assert_eq!(goal["status"], "complete");
    assert_eq!(goal["tokens_used"], 40);

    let events = output_lines(&buffer);
    assert!(
        events
            .iter()
            .all(|value| value["params"]["event"]["type"] != "user.message")
    );
    assert!(events.iter().any(|value| {
        value["params"]["event"]["type"] == "goal.updated"
            && value["params"]["event"]["data"]["goal"]["status"] == "complete"
    }));

    let history = core
        .session_history(json!({"session_id": session_id}))
        .unwrap();
    let messages = history["messages"].as_array().unwrap();
    assert!(messages.iter().all(|message| message["role"] != "user"));
    assert!(
        messages
            .iter()
            .any(|message| message["text"] == "still working")
    );
    assert!(
        messages
            .iter()
            .any(|message| message["text"] == "goal complete")
    );
    assert!(
        !history
            .to_string()
            .contains("Continue working toward the active goal")
    );

    let saved = core.store.load(&session_id).unwrap();
    let internal_users: Vec<_> = saved
        .messages
        .iter()
        .filter(|message| message["internal"] == true)
        .collect();
    assert_eq!(internal_users.len(), 2);
    assert!(internal_users.iter().all(|message| {
        message["role"] == "user"
            && message["content"][0]["data"]
                .as_str()
                .is_some_and(|text| text.starts_with("Continue working toward the active goal"))
    }));
    assert!(saved.meta.task.is_none());
    assert!(saved.meta.prompt.is_none());

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].messages.iter().any(|message| {
        message.role == kl_provider::Role::User
            && message.internal
            && message
                .text()
                .contains("Continue working toward the active goal")
    }));
}

#[test]
fn goal_token_budget_stops_continuation() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let (calls, _) = register_goal_provider(
        &mut core,
        vec![GoalProviderStep::Text {
            text: "over budget",
            input_tokens: 60,
            output_tokens: 50,
        }],
    );
    let session_id = create_goal_session(&mut core, &workspace);

    core.session_goal_set(json!({
        "session_id": session_id,
        "objective": "Stay within budget",
        "status": "paused",
        "token_budget": 100
    }))
    .unwrap();
    let resumed = core
        .session_goal_set(json!({"session_id": session_id, "status": "active"}))
        .unwrap();
    assert_eq!(resumed["goal"]["status"], "active");
    wait_for_threads(&mut core);

    let goal = core
        .session_goal_get(json!({"session_id": session_id}))
        .unwrap()["goal"]
        .clone();
    assert_eq!(goal["status"], "budget_limited");
    assert_eq!(goal["tokens_used"], 110);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let edited = core
        .session_goal_set(json!({
            "session_id": session_id,
            "objective": "Edited objective",
            "status": "paused"
        }))
        .unwrap();
    assert_eq!(edited["goal"]["objective"], "Edited objective");
    assert_eq!(edited["goal"]["token_budget"], 100);
    assert_eq!(edited["goal"]["tokens_used"], 110);
    assert_eq!(
        edited["goal"]["created_at_unix_ms"],
        goal["created_at_unix_ms"]
    );
    assert_eq!(
        edited["goal"]["time_used_seconds"],
        goal["time_used_seconds"]
    );

    let replay = core
        .session_goal_set(json!({"session_id": session_id, "status": "active"}))
        .unwrap();
    assert_eq!(replay["goal"]["status"], "budget_limited");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(core.threads.is_empty());
}

#[test]
fn cancelling_an_active_goal_turn_pauses_the_goal() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let started = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let (calls, _) = register_goal_provider(
        &mut core,
        vec![GoalProviderStep::Block {
            started: started.clone(),
            release: release.clone(),
            text: "late",
        }],
    );
    let session_id = create_goal_session(&mut core, &workspace);

    core.session_goal_set(json!({
        "session_id": session_id,
        "objective": "Cancel me",
        "status": "paused"
    }))
    .unwrap();
    core.session_goal_set(json!({"session_id": session_id, "status": "active"}))
        .unwrap();
    started.wait();
    let turn_id = core
        .sessions
        .lock()
        .unwrap()
        .get(&session_id)
        .and_then(|state| state.active_turn.clone())
        .expect("active goal turn");
    let cancelled = core
        .turn_cancel(json!({"session_id": session_id, "turn_id": turn_id}))
        .unwrap();
    assert_eq!(cancelled["cancelled"], true);
    release.wait();
    wait_for_threads(&mut core);

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let goal = core
        .session_goal_get(json!({"session_id": session_id}))
        .unwrap()["goal"]
        .clone();
    assert_eq!(goal["status"], "paused");
}

#[test]
fn clearing_a_goal_stops_continuation_after_the_active_turn() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let started = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let (calls, _) = register_goal_provider(
        &mut core,
        vec![GoalProviderStep::Block {
            started: started.clone(),
            release: release.clone(),
            text: "only once",
        }],
    );
    let session_id = create_goal_session(&mut core, &workspace);

    core.session_goal_set(json!({
        "session_id": session_id,
        "objective": "Clear while working",
        "status": "paused"
    }))
    .unwrap();
    core.session_goal_set(json!({"session_id": session_id, "status": "active"}))
        .unwrap();
    started.wait();
    let cleared = core
        .session_goal_clear(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(cleared["cleared"], true);
    release.wait();
    wait_for_threads(&mut core);

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(
        core.session_goal_get(json!({"session_id": session_id}))
            .unwrap()
            .get("goal")
            .is_none()
    );
}

#[test]
fn writable_probe_does_not_overwrite_an_existing_file() {
    let temp = tempfile::tempdir().unwrap();
    let existing = temp.path().join(".write-probe");
    std::fs::write(&existing, "keep").unwrap();

    let check = check_writable_dir(temp.path(), "writable");

    assert!(check.ok, "{}", check.detail);
    assert_eq!(std::fs::read_to_string(existing).unwrap(), "keep");
}

#[test]
fn process_rpc_manages_background_pty_and_cleans_by_session() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, buffer) = new_test_core(config, home.path());
    core.handshaken = true;
    core.sandbox = Arc::new(SandboxManager::policy_only());
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    let denied = core
        .process_spawn(json!({"session_id": session_id, "command": "echo denied"}))
        .unwrap_err();
    assert_eq!(denied.code, error_codes::POLICY_DENIED);
    core.permissions_set(json!({"approval_mode": "dontAsk"}))
        .unwrap();

    let command = if cfg!(windows) { "findstr ." } else { "cat" };
    let spawned = core
        .process_spawn(json!({"session_id": session_id, "command": command}))
        .unwrap();
    let id = spawned["process"]["id"].as_str().unwrap().to_owned();
    assert_eq!(spawned["process"]["status"], "running");
    assert!(spawned["process"]["pty"].as_bool().unwrap());

    let resized = core
        .process_resize(json!({"process_id": id, "rows": 40, "cols": 120}))
        .unwrap();
    assert_eq!(resized["process"]["status"], "running");
    let written = core
        .process_write(json!({"process_id": id, "input": "core-echo\n"}))
        .unwrap();
    assert_eq!(written["process"]["id"], id);

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut cursor = 0_u64;
    let mut output = String::new();
    loop {
        let read = core
            .process_read(json!({"process_id": id, "cursor": cursor, "limit": 8192}))
            .unwrap();
        cursor = read["next_cursor"].as_u64().unwrap_or(cursor);
        output.push_str(read["output"].as_str().unwrap_or_default());
        if output.contains("core-echo") {
            break;
        }
        assert!(Instant::now() < deadline, "process output: {output:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let tail = core
        .process_read(json!({"process_id": id, "tail": true, "limit": 8192}))
        .unwrap();
    assert!(
        tail["output"]
            .as_str()
            .unwrap_or_default()
            .contains("core-echo")
    );
    let event_deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let bytes = buffer
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let found = String::from_utf8_lossy(&bytes).lines().any(|line| {
            serde_json::from_str::<Value>(line).is_ok_and(|value| {
                value["method"] == "process.event"
                    && value["params"]["session_id"] == session_id
                    && value["params"]["process"]["id"] == id
            })
        });
        if found {
            break;
        }
        assert!(Instant::now() < event_deadline, "process event not emitted");
        std::thread::sleep(Duration::from_millis(20));
    }

    let listed = core
        .process_list(json!({"session_id": session_id, "include_finished": true}))
        .unwrap();
    assert_eq!(listed["processes"].as_array().unwrap().len(), 1);
    assert_eq!(listed["processes"][0]["id"], id);
    let other = core
        .process_list(json!({"session_id": "session-2", "include_finished": true}))
        .unwrap();
    assert!(other["processes"].as_array().unwrap().is_empty());

    let stopped = core.process_terminate(json!({"process_id": id})).unwrap();
    assert_eq!(stopped["process"]["status"], "stopped");
    let cleaned = core
        .process_clean(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(cleaned["stopped"], 0);
    assert_eq!(cleaned["removed"], 1);
    assert_eq!(
        core.process_clean(json!({})).unwrap_err().code,
        error_codes::INVALID_PARAMS
    );
    assert_eq!(
        core.process_clean(json!({"session_id": " "}))
            .unwrap_err()
            .code,
        error_codes::INVALID_PARAMS
    );
    assert_eq!(
        core.process_read(json!({"process_id": "job-404"}))
            .unwrap_err()
            .code,
        error_codes::INVALID_PARAMS
    );

    let sleeper = if cfg!(windows) {
        "ping 127.0.0.1 -n 30 > nul"
    } else {
        "sleep 30"
    };
    let spawned = core
        .process_spawn(json!({"session_id": session_id, "command": sleeper}))
        .unwrap();
    let sleeper_id = spawned["process"]["id"].as_str().unwrap().to_owned();
    let cleaned = core
        .process_clean(json!({"session_id": session_id}))
        .unwrap();
    assert_eq!(cleaned["stopped"], 1);
    assert_eq!(cleaned["removed"], 1);
    assert_eq!(
        core.process_read(json!({"process_id": sleeper_id}))
            .unwrap_err()
            .code,
        error_codes::INVALID_PARAMS
    );
}

#[test]
fn managed_job_tool_uses_core_process_registry() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    core.sandbox = Arc::new(SandboxManager::policy_only());
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();
    core.permissions_set(json!({"approval_mode": "dontAsk"}))
        .unwrap();

    let tool = core.tools.get("job").unwrap();
    let policy = PolicyEngine::new(&workspace, core.effective_policy_config()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = ToolContext {
        policy: &policy,
        cancel: &cancel,
        sandbox: core.sandbox.clone(),
        timeout: Duration::from_secs(20),
        max_output_bytes: 64 * 1024,
        turn_id: "turn-1",
        call_id: "call-1",
        session_id: &session_id,
        prompt_cache_key: None,
        input: None,
        permissions: None,
    };
    let command = if cfg!(windows) {
        "echo core-job"
    } else {
        "printf core-job"
    };
    let started = tool
        .execute(&context, &json!({"action": "start", "command": command}))
        .unwrap();
    assert!(
        started.output.contains("\"job_id\":\"job-1\""),
        "{}",
        started.output
    );
    let listed = core
        .process_list(json!({"session_id": session_id, "include_finished": true}))
        .unwrap();
    assert_eq!(listed["processes"][0]["id"], "job-1");

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let status = tool
            .execute(&context, &json!({"action": "status", "job_id": "job-1"}))
            .unwrap();
        if status.output.contains("\"state\":\"exited\"") {
            assert!(status.output.contains("core-job"), "{}", status.output);
            break;
        }
        assert!(Instant::now() < deadline, "{}", status.output);
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = core.process_clean(json!({"session_id": session_id}));
}

struct CoreDeferredEchoTool {
    executions: Arc<AtomicUsize>,
}

impl Tool for CoreDeferredEchoTool {
    fn name(&self) -> &str {
        "deferred_echo"
    }

    fn description(&self) -> &str {
        "Echo text through a deferred dynamic capability."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"text": {"type": "string"}},
            "required": ["text"]
        })
    }

    fn defer_loading(&self) -> bool {
        true
    }

    fn policy_request(&self, _args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: kl_policy::Action::Read,
            resource: ".".to_owned(),
        })
    }

    fn execute(&self, _context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        self.executions.fetch_add(1, Ordering::SeqCst);
        let text = args.get("text").and_then(Value::as_str).unwrap_or_default();
        Ok(ToolOutcome::ok("echoed", format!("echo:{text}")))
    }
}

struct CoreDeferredLoopProvider {
    calls: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Provider for CoreDeferredLoopProvider {
    fn id(&self) -> &str {
        "scripted"
    }

    fn kind(&self) -> &str {
        "scripted"
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo::new("scripted")]
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.requests
            .lock()
            .unwrap()
            .push(request.tools.iter().map(|tool| tool.name.clone()).collect());
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let (text, tool_calls, finish_reason) = match call {
            1 => (
                String::new(),
                vec![kl_provider::ToolCall {
                    id: "search-1".to_owned(),
                    name: TOOL_SEARCH_NAME.to_owned(),
                    arguments: json!({"query": "deferred echo"}).to_string(),
                }],
                FinishReason::ToolCalls,
            ),
            2 => (
                String::new(),
                vec![kl_provider::ToolCall {
                    id: "echo-1".to_owned(),
                    name: "deferred_echo".to_owned(),
                    arguments: json!({"text": "hello"}).to_string(),
                }],
                FinishReason::ToolCalls,
            ),
            3 => ("first turn done".to_owned(), Vec::new(), FinishReason::Stop),
            _ => (
                "second turn done".to_owned(),
                Vec::new(),
                FinishReason::Stop,
            ),
        };
        Ok(ChatOutcome {
            text,
            tool_calls,
            finish_reason,
            usage: Usage::default(),
        })
    }
}

#[test]
fn deferred_tool_activation_persists_across_session_reload() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let config = command_config(temp.path());
    let config_text = std::fs::read_to_string(&config)
        .unwrap()
        .replace("max_iterations = 2", "max_iterations = 4");
    std::fs::write(&config, config_text).unwrap();
    let home = tempfile::tempdir().unwrap();
    let (mut core, _) = new_test_core(config, home.path());
    core.handshaken = true;
    let executions = Arc::new(AtomicUsize::new(0));
    core.tools.register(Arc::new(CoreDeferredEchoTool {
        executions: executions.clone(),
    }));
    let calls = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (_, mut metadata) = core.router.get(Some("scripted"), Some("scripted")).unwrap();
    metadata.context_window = 16_384;
    core.router.register(
        metadata,
        Arc::new(CoreDeferredLoopProvider {
            calls: calls.clone(),
            requests: requests.clone(),
        }),
    );
    let created = core
        .session_create(json!({"workspace": workspace.to_string_lossy()}))
        .unwrap();
    let session_id = created["session_id"].as_str().unwrap().to_owned();

    core.turn_start(json!({"session_id": session_id, "prompt": "use deferred echo"}))
        .unwrap();
    wait_for_threads(&mut core);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_eq!(executions.load(Ordering::SeqCst), 1);
    assert_eq!(
        core.store.load(&session_id).unwrap().discovered_tools,
        vec!["deferred_echo".to_owned()]
    );
    {
        let requests = requests.lock().unwrap();
        assert!(requests[0].contains(&TOOL_SEARCH_NAME.to_owned()));
        assert!(!requests[0].contains(&"deferred_echo".to_owned()));
        assert!(requests[1].contains(&"deferred_echo".to_owned()));
    }

    core.sessions.lock().unwrap().remove(&session_id);
    core.session_resume(json!({"session_id": session_id}))
        .unwrap();
    core.turn_start(json!({"session_id": session_id, "prompt": "use it again"}))
        .unwrap();
    wait_for_threads(&mut core);
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    assert_eq!(executions.load(Ordering::SeqCst), 1);
    let requests = requests.lock().unwrap();
    assert!(requests[3].contains(&"deferred_echo".to_owned()));
    assert!(requests[3].contains(&TOOL_SEARCH_NAME.to_owned()));
}

#[test]
fn message_board_tools_are_deferred_and_hidden_from_side_sessions() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(temp.path().join("script.json"), "[]").unwrap();
    let config = temp.path().join("kl.toml");
    std::fs::write(
        &config,
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
"#,
    )
    .unwrap();
    let (core, _) = new_test_core(config, temp.path());
    for name in crate::message_board::TOOL_NAMES {
        assert!(core.tools.is_deferred(name), "{name} should be deferred");
    }
    assert!(core.tools.has_deferred());
    assert_eq!(core.tools.search_deferred("message board", 20).total, 11);
    assert!(
        core.tools
            .search_deferred("create channel", 20)
            .tools
            .iter()
            .any(|tool| tool.name == "create_channel")
    );
    assert!(
        core.tools_for_session("side-1", false, true)
            .get("create_channel")
            .is_none()
    );
    assert!(
        core.tools_for_session("child-1", true, false)
            .get("create_channel")
            .is_some()
    );
}
