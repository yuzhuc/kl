//! Shared wire fixtures are consumed by the Rust core and the client crates
//! tests. A failure here means the two sides have drifted.

use kl_protocol::{
    AgentConfigResult, AgentConfigSetParams, ApprovalMode, AttachmentKind, CoreEvent,
    EventNotification, HandshakeParams, HandshakeResult, IncomingMessage, OutputVerbosity,
    PermissionsResult, PermissionsSetParams, PersonalStyle, PingParams, PingResult,
    ProviderListResult, ReasoningEffort, RequestId, ReviewResult, ReviewRunParams,
    SessionAttachmentPutParams, SessionAttachmentPutResult, SessionCompactParams,
    SessionCompactResult, SessionHistoryParams, SessionHistoryResult, SessionStatusParams,
    SessionStatusResult, ToneLevel, UserInputAction, UserInputAnswer, UserInputRespondParams,
    UserInputRespondResult, WorkspaceInitParams, WorkspaceInitResult, error_codes, methods,
};
use serde_json::Value;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/protocol/v1/fixtures")
}

fn read(name: &str) -> Value {
    let path = fixtures().join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    serde_json::from_str(&text).expect("fixture must be valid JSON")
}

#[test]
fn handshake_request_matches_shared_contract() {
    let value = read("handshake_request.json");
    let message: IncomingMessage = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(message.jsonrpc, "2.0");
    assert_eq!(message.kl_protocol, Some(1));
    assert_eq!(message.id, Some(RequestId::Number(1)));
    assert_eq!(message.method.as_deref(), Some(methods::HANDSHAKE));

    let params: HandshakeParams = serde_json::from_value(message.params).unwrap();
    assert_eq!(params.client_name, "kl-tui");
    assert_eq!(params.protocol_versions, vec![1]);
    assert_eq!(
        serde_json::to_value(params).unwrap()["client_version"],
        value["params"]["client_version"]
    );
}

#[test]
fn handshake_response_matches_shared_contract() {
    let value = read("handshake_response.json");
    let result: HandshakeResult = serde_json::from_value(value["result"].clone()).unwrap();
    assert_eq!(result.server_name, "kl-core");
    assert_eq!(result.protocol_version, 1);
    assert_eq!(result.min_protocol_version, 1);
    assert!(result.features.iter().any(|feature| feature == "events"));
}

#[test]
fn ping_messages_match_shared_contract() {
    let request = read("ping_request.json");
    let message: IncomingMessage = serde_json::from_value(request).unwrap();
    assert_eq!(message.kl_protocol, Some(1));
    assert_eq!(message.method.as_deref(), Some(methods::PING));
    let params: PingParams = serde_json::from_value(message.params).unwrap();
    assert_eq!(params.nonce.as_deref(), Some("contract-test"));

    let response = read("ping_response.json");
    let result: PingResult = serde_json::from_value(response["result"].clone()).unwrap();
    assert!(result.pong);
    assert_eq!(result.nonce.as_deref(), Some("contract-test"));
}

#[test]
fn shutdown_messages_match_shared_contract() {
    let request = read("shutdown_request.json");
    let message: IncomingMessage = serde_json::from_value(request).unwrap();
    assert_eq!(message.kl_protocol, Some(1));
    assert_eq!(message.method.as_deref(), Some(methods::SHUTDOWN));
    assert!(message.params.is_null());

    let response = read("shutdown_result.json");
    assert_eq!(response["result"]["stopping"], true);
}

#[test]
fn event_notification_matches_shared_contract() {
    let value = read("event_turn_started.json");
    let notification: EventNotification = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(notification.method, methods::EVENT);
    assert_eq!(notification.kl_protocol, 1);
    assert_eq!(notification.params.seq, 1);
    assert_eq!(
        notification.params.event,
        CoreEvent::TurnStarted {
            turn_id: "turn-1".to_owned()
        }
    );
    assert_eq!(serde_json::to_value(notification).unwrap(), value);
}

#[test]
fn user_message_event_matches_shared_contract() {
    let value = read("event_user_message.json");
    let notification: EventNotification = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(notification.method, methods::EVENT);
    assert_eq!(notification.kl_protocol, 1);
    assert_eq!(
        notification.params.event,
        CoreEvent::UserMessage {
            turn_id: "turn-1".to_owned(),
            text: "fix it".to_owned(),
            attachments: Vec::new(),
        }
    );
    assert_eq!(serde_json::to_value(notification).unwrap(), value);
}

#[test]
fn attachment_fixtures_match_shared_contract() {
    let request = read("session_attachment_put_request.json");
    let message: IncomingMessage = serde_json::from_value(request).unwrap();
    assert_eq!(
        message.method.as_deref(),
        Some(methods::SESSION_ATTACHMENT_PUT)
    );
    let params: SessionAttachmentPutParams = serde_json::from_value(message.params).unwrap();
    assert_eq!(params.name, "screen.png");
    assert_eq!(params.media_type, "image/png");

    let response = read("session_attachment_put_result.json");
    let result: SessionAttachmentPutResult =
        serde_json::from_value(response["result"].clone()).unwrap();
    assert_eq!(result.attachment.kind, AttachmentKind::Image);
    assert_eq!(result.attachment.byte_len, 8);
}

#[test]
fn user_input_fixtures_match_shared_contract() {
    let request = read("user_input_respond_request.json");
    let message: IncomingMessage = serde_json::from_value(request).unwrap();
    assert_eq!(message.method.as_deref(), Some(methods::USER_INPUT_RESPOND));
    let params: UserInputRespondParams = serde_json::from_value(message.params).unwrap();
    assert_eq!(params.action, UserInputAction::Submit);
    assert_eq!(
        params.answers.get("name"),
        Some(&UserInputAnswer::Text("Ada".to_owned()))
    );
    assert_eq!(
        params.answers.get("confirm"),
        Some(&UserInputAnswer::Boolean(true))
    );

    let response = read("user_input_respond_result.json");
    let result: UserInputRespondResult =
        serde_json::from_value(response["result"].clone()).unwrap();
    assert!(result.accepted);

    let requested = read("event_user_input_requested.json");
    let notification: EventNotification = serde_json::from_value(requested).unwrap();
    assert!(matches!(
        notification.params.event,
        CoreEvent::UserInputRequested { source, .. } if source == "ask_user"
    ));
    let resolved = read("event_user_input_resolved.json");
    let notification: EventNotification = serde_json::from_value(resolved).unwrap();
    assert!(matches!(
        notification.params.event,
        CoreEvent::UserInputResolved {
            action: UserInputAction::Submit,
            ..
        }
    ));
}

#[test]
fn provider_list_result_matches_shared_contract() {
    let value = read("provider_list_result.json");
    let result: ProviderListResult = serde_json::from_value(value["result"].clone()).unwrap();
    assert_eq!(result.active_provider, "opencode");
    assert_eq!(result.active_model, "gpt-5-responses");
    assert_eq!(result.models.len(), 3);
    assert_eq!(result.models[0].protocol, "openai-chat");
    assert_eq!(result.models[0].name, "GPT-5 Chat");
    assert!(result.models[0].enabled);
    assert!(result.models[0].key_configured);
    assert_eq!(
        result.models[0].capabilities,
        [
            "tools",
            "parallel_tools",
            "vision",
            "prompt_cache",
            "structured_output",
            "reasoning_effort",
            "output_verbosity"
        ]
    );
    assert_eq!(result.models[1].protocol, "anthropic");
    assert_eq!(
        result.models[1].capabilities,
        ["tools", "parallel_tools", "vision"]
    );
    assert_eq!(result.models[2].protocol, "openai-responses");
    assert!(
        result.models[2]
            .capabilities
            .contains(&"prompt_cache".to_owned())
    );
    assert!(
        result.models[2]
            .capabilities
            .contains(&"structured_output".to_owned())
    );
    assert!(
        result.models[2]
            .capabilities
            .contains(&"reasoning_summary".to_owned())
    );
    assert!(
        result.models[2]
            .capabilities
            .contains(&"output_verbosity".to_owned())
    );
    assert_eq!(
        result.models[2].url,
        "https://gateway.example/custom/responses"
    );
}

#[test]
fn review_params_accept_instructions_and_full_files() {
    let params: ReviewRunParams = serde_json::from_value(serde_json::json!({
        "workspace": ".",
        "mode": "strict",
        "instructions": "check unsafe blocks",
        "full_files": true
    }))
    .unwrap();
    assert_eq!(params.mode.as_deref(), Some("strict"));
    assert_eq!(params.instructions.as_deref(), Some("check unsafe blocks"));
    assert!(params.full_files);
    assert!(!params.strict);
}

#[test]
fn review_result_matches_shared_contract() {
    let value = read("review_result.json");
    let result: ReviewResult = serde_json::from_value(value["result"].clone()).unwrap();
    assert_eq!(result.mode, "strict");
    assert_eq!(result.changed_files, 1);
    assert_eq!(result.findings.len(), 2);
    assert_eq!(result.findings[0].rule, "secret-openai");
    assert_eq!(result.findings[0].file, "src/a.rs");
    assert_eq!(result.findings[0].line, 3);
    assert!(result.findings[1].low_confidence);
    assert!((result.findings[0].confidence - 0.99).abs() < 0.001);
}

#[test]
fn version_mismatch_error_uses_stable_code() {
    let value = read("error_version_mismatch.json");
    assert_eq!(value["error"]["code"], error_codes::VERSION_MISMATCH);
    assert_eq!(value["jsonrpc"], "2.0");
}

#[test]
fn session_history_messages_match_shared_contract() {
    let request = read("session_history_request.json");
    let message: IncomingMessage = serde_json::from_value(request).unwrap();
    assert_eq!(message.method.as_deref(), Some(methods::SESSION_HISTORY));
    let params: SessionHistoryParams = serde_json::from_value(message.params).unwrap();
    assert_eq!(params.session_id, "session-1");
    assert_eq!(params.limit, 20);

    let response = read("session_history_result.json");
    let result: SessionHistoryResult = serde_json::from_value(response["result"].clone()).unwrap();
    assert_eq!(result.session_id, "session-1");
    assert_eq!(result.messages.len(), 3);
    assert_eq!(result.messages[0].role, "user");
    assert_eq!(result.messages[0].text, "fix it");
    assert_eq!(result.messages[0].seq, Some(2));
    assert!(result.messages[0].timestamp.is_some());
    assert_eq!(result.messages[1].role, "tool");
    let tool = result.messages[1].tool.as_ref().unwrap();
    assert_eq!(tool.name, "shell");
    assert!(tool.ok);
    assert_eq!(tool.summary, "exit 0 in 5 ms");
    assert_eq!(tool.output.as_deref(), Some("line1\nline2\n"));
    assert_eq!(tool.diff.as_deref(), Some("+new"));
    assert_eq!(result.messages[2].role, "assistant");
    assert_eq!(result.messages[2].text, "done");
    assert_eq!(
        result.messages[2].reasoning.as_deref(),
        Some("Check the files.")
    );

    let serialized = serde_json::to_string(&response).unwrap();
    for forbidden in ["args", "api_key"] {
        assert!(
            !serialized.contains(&format!("\"{forbidden}\"")),
            "history leaked {forbidden}: {serialized}"
        );
    }
}

#[test]
fn command_support_messages_match_shared_contract() {
    let status_request = read("session_status_request.json");
    let message: IncomingMessage = serde_json::from_value(status_request).unwrap();
    assert_eq!(message.method.as_deref(), Some(methods::SESSION_STATUS));
    let params: SessionStatusParams = serde_json::from_value(message.params).unwrap();
    assert_eq!(params.session_id.as_deref(), Some("session-1"));
    let status_result: SessionStatusResult =
        serde_json::from_value(read("session_status_result.json")["result"].clone()).unwrap();
    assert_eq!(status_result.provider, "opencode");
    assert_eq!(status_result.approval_mode, ApprovalMode::Ask);
    assert!(!status_result.turn_active);

    let get_request: IncomingMessage =
        serde_json::from_value(read("permissions_get_request.json")).unwrap();
    assert_eq!(
        get_request.method.as_deref(),
        Some(methods::PERMISSIONS_GET)
    );
    let permissions_result: PermissionsResult =
        serde_json::from_value(read("permissions_result.json")["result"].clone()).unwrap();
    assert_eq!(permissions_result.approval_mode, ApprovalMode::Auto);
    assert!(!permissions_result.sandbox.strict);

    let set_request: IncomingMessage =
        serde_json::from_value(read("permissions_set_request.json")).unwrap();
    assert_eq!(
        set_request.method.as_deref(),
        Some(methods::PERMISSIONS_SET)
    );
    let set_params: PermissionsSetParams = serde_json::from_value(set_request.params).unwrap();
    assert_eq!(set_params.approval_mode, ApprovalMode::Auto);
    let set_result: PermissionsResult =
        serde_json::from_value(read("permissions_set_result.json")["result"].clone()).unwrap();
    assert_eq!(set_result.approval_mode, ApprovalMode::Auto);

    let compact_request: IncomingMessage =
        serde_json::from_value(read("session_compact_request.json")).unwrap();
    assert_eq!(
        compact_request.method.as_deref(),
        Some(methods::SESSION_COMPACT)
    );
    let compact_params: SessionCompactParams =
        serde_json::from_value(compact_request.params).unwrap();
    assert_eq!(compact_params.session_id.as_deref(), Some("session-1"));
    let compact_result: SessionCompactResult =
        serde_json::from_value(read("session_compact_result.json")["result"].clone()).unwrap();
    assert_eq!(compact_result.omitted_messages, 6);
    assert!(compact_result.estimated_tokens > 0);

    let init_request: IncomingMessage =
        serde_json::from_value(read("workspace_init_request.json")).unwrap();
    assert_eq!(
        init_request.method.as_deref(),
        Some(methods::WORKSPACE_INIT)
    );
    let init_params: WorkspaceInitParams = serde_json::from_value(init_request.params).unwrap();
    assert_eq!(init_params.path.as_deref(), Some("."));
    let init_result: WorkspaceInitResult =
        serde_json::from_value(read("workspace_init_result.json")["result"].clone()).unwrap();
    assert!(init_result.created);

    let agent_get: IncomingMessage =
        serde_json::from_value(read("agent_config_get_request.json")).unwrap();
    assert_eq!(agent_get.method.as_deref(), Some(methods::AGENT_CONFIG_GET));
    let agent_result: AgentConfigResult =
        serde_json::from_value(read("agent_config_result.json")["result"].clone()).unwrap();
    assert_eq!(agent_result.reasoning_effort, ReasoningEffort::High);

    let agent_set: IncomingMessage =
        serde_json::from_value(read("agent_config_set_request.json")).unwrap();
    assert_eq!(agent_set.method.as_deref(), Some(methods::AGENT_CONFIG_SET));
    let agent_params: AgentConfigSetParams = serde_json::from_value(agent_set.params).unwrap();
    assert_eq!(agent_params.reasoning_effort, Some(ReasoningEffort::High));
    assert_eq!(agent_params.web_search, Some(false));
    assert_eq!(
        agent_params.output_verbosity,
        Some(OutputVerbosity::Concise)
    );
    assert_eq!(
        agent_params.personal_style,
        Some(PersonalStyle::Professional)
    );
    assert_eq!(agent_params.warmth, Some(ToneLevel::Low));
    assert_eq!(agent_params.quick_answers, Some(false));
    let agent_set_result: AgentConfigResult =
        serde_json::from_value(read("agent_config_set_result.json")["result"].clone()).unwrap();
    assert_eq!(agent_set_result.reasoning_effort, ReasoningEffort::High);
    assert!(!agent_set_result.web_search);
    assert!(agent_set_result.network_access);
    assert_eq!(agent_result.personal_style, PersonalStyle::Default);
    assert_eq!(agent_result.warmth, ToneLevel::Default);
    assert!(agent_result.quick_answers);

    for value in [
        read("session_status_result.json"),
        read("permissions_result.json"),
        read("session_compact_result.json"),
        read("workspace_init_result.json"),
        read("agent_config_result.json"),
    ] {
        let serialized = value.to_string();
        assert!(!serialized.contains("api_key"));
        assert!(!serialized.contains("api_key_env"));
    }
}

#[test]
fn method_schema_is_valid_json_with_command_definitions() {
    let path = fixtures().join("../methods.schema.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    let schema: Value = serde_json::from_str(&text).unwrap();
    for definition in [
        "sessionStatusParams",
        "sessionStatusResult",
        "permissionsResult",
        "sessionCompactResult",
        "workspaceInitResult",
        "agentConfigResult",
        "sessionAttachmentPutParams",
        "sessionAttachmentPutResult",
        "userInputRespondParams",
        "userInputRespondResult",
        "queuedTurn",
        "queueListParams",
        "queueListResult",
        "queueEnqueueParams",
        "queueEnqueueResult",
        "queueRemoveParams",
        "queueRemoveResult",
        "queueRunNextParams",
        "queueRunNextResult",
        "turnSteerParams",
        "turnSteerResult",
        "processStatus",
        "processInfo",
        "processListParams",
        "processListResult",
        "processSpawnParams",
        "processSpawnResult",
        "processReadParams",
        "processReadResult",
        "processWriteParams",
        "processWriteResult",
        "processResizeParams",
        "processResizeResult",
        "processTerminateParams",
        "processTerminateResult",
        "processCleanParams",
        "processCleanResult",
    ] {
        assert!(
            schema["$defs"].get(definition).is_some(),
            "missing schema definition: {definition}"
        );
    }
}
