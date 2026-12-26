use super::*;

#[test]
fn generation_wire_values_map_from_config_names() {
    assert_eq!(OutputVerbosity::Default.wire_value(), None);
    assert_eq!(OutputVerbosity::Concise.wire_value(), Some("low"));
    assert_eq!(OutputVerbosity::Detailed.wire_value(), Some("high"));
    assert_eq!(ReasoningSummary::Auto.wire_value(), Some("auto"));
    assert_eq!(ReasoningSummary::Off.wire_value(), None);
    assert_eq!(ReasoningSummary::Detailed.wire_value(), Some("detailed"));
}

#[test]
fn prompt_cache_ttl_wire_values_round_trip() {
    for (ttl, wire) in [
        (PromptCacheTtl::ThirtyMinutes, "30m"),
        (PromptCacheTtl::TwelveHours, "12h"),
    ] {
        assert_eq!(ttl.wire_value(), wire);
        let encoded = serde_json::to_value(ttl).unwrap();
        assert_eq!(encoded, serde_json::json!(wire));
        assert_eq!(
            serde_json::from_value::<PromptCacheTtl>(encoded).unwrap(),
            ttl
        );
    }
}

#[test]
fn prompt_cache_key_policy_round_trips_and_resolves() {
    let derived = PromptCacheKeyPolicy::SessionDerived;
    assert_eq!(
        serde_json::to_value(&derived).unwrap(),
        serde_json::json!("session_derived")
    );
    assert_eq!(derived.resolve("session-1").as_deref(), Some("session-1"));

    let omitted = PromptCacheKeyPolicy::Omit;
    assert_eq!(
        serde_json::to_value(&omitted).unwrap(),
        serde_json::json!("omit")
    );
    assert_eq!(omitted.resolve("session-1"), None);

    let custom = PromptCacheKeyPolicy::Custom("shared-prefix".to_owned());
    let encoded = serde_json::to_value(&custom).unwrap();
    assert_eq!(encoded, serde_json::json!({"custom": "shared-prefix"}));
    assert_eq!(
        serde_json::from_value::<PromptCacheKeyPolicy>(encoded).unwrap(),
        custom
    );
    assert_eq!(
        custom.resolve("session-1").as_deref(),
        Some("shared-prefix")
    );

    let params: SessionCreateParams = serde_json::from_value(serde_json::json!({
        "workspace": ".",
        "prompt_cache_key": "omit"
    }))
    .unwrap();
    assert_eq!(params.prompt_cache_key, Some(PromptCacheKeyPolicy::Omit));
}

#[test]
fn permission_profiles_accept_legacy_and_canonical_filesystem_shapes() {
    let legacy: RequestPermissionProfile = serde_json::from_value(serde_json::json!({
        "network": {"enabled": true},
        "file_system": {"read": ["src/lib.rs"], "write": ["out"]}
    }))
    .unwrap();
    assert_eq!(legacy.file_system.as_ref().unwrap().entries.len(), 2);
    let legacy_value = serde_json::to_value(&legacy).unwrap();
    assert_eq!(legacy_value["file_system"]["read"][0], "src/lib.rs");
    assert_eq!(legacy_value["file_system"]["write"][0], "out");

    let canonical: RequestPermissionProfile = serde_json::from_value(serde_json::json!({
        "file_system": {
            "entries": [
                {
                    "path": {"type": "special", "value": {"kind": "project_roots", "subpath": "out"}},
                    "access": "write"
                },
                {
                    "path": {"type": "glob_pattern", "pattern": "**/*.secret"},
                    "access": "deny"
                }
            ],
            "glob_scan_max_depth": 2
        }
    }))
    .unwrap();
    assert_eq!(canonical.file_system.as_ref().unwrap().entries.len(), 2);
    assert_eq!(
        canonical.file_system.as_ref().unwrap().glob_scan_max_depth,
        Some(2)
    );
    let canonical_value = serde_json::to_value(&canonical).unwrap();
    assert_eq!(
        canonical_value["file_system"]["entries"][0]["access"],
        "write"
    );

    assert!(
        serde_json::from_value::<RequestPermissionProfile>(serde_json::json!({
            "file_system": {"unknown": []}
        }))
        .is_err()
    );
}

#[test]
fn permissions_events_round_trip() {
    let requested = RequestPermissionProfile {
        network: Some(NetworkPermissions {
            enabled: Some(true),
        }),
        file_system: Some(FileSystemPermissions {
            entries: vec![FileSystemSandboxEntry {
                path: FileSystemPath::Special {
                    value: FileSystemSpecialPath::ProjectRoots {
                        subpath: Some("out".to_owned()),
                    },
                },
                access: FileSystemAccessMode::Write,
                missing_path_behavior: None,
            }],
            glob_scan_max_depth: None,
        }),
    };
    let event = CoreEvent::PermissionsRequested {
        turn_id: "turn-1".to_owned(),
        call_id: "call-1".to_owned(),
        request_id: "turn-1:call-1:permissions".to_owned(),
        environment_id: Some("local".to_owned()),
        started_at_ms: 42,
        reason: Some("write output".to_owned()),
        permissions: requested.clone(),
        cwd: "D:/kl".to_owned(),
    };
    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(encoded["type"], "permissions.requested");
    assert_eq!(serde_json::from_value::<CoreEvent>(encoded).unwrap(), event);

    let resolved = CoreEvent::PermissionsResolved {
        turn_id: "turn-1".to_owned(),
        call_id: "call-1".to_owned(),
        request_id: "turn-1:call-1:permissions".to_owned(),
        permissions: requested,
        scope: PermissionGrantScope::Session,
    };
    let encoded = serde_json::to_value(&resolved).unwrap();
    assert_eq!(encoded["type"], "permissions.resolved");
    assert_eq!(
        serde_json::from_value::<CoreEvent>(encoded).unwrap(),
        resolved
    );
}

#[test]
fn provider_model_upsert_round_trips() {
    let params: ProviderModelUpsertParams = serde_json::from_value(serde_json::json!({
        "provider": "local",
        "model": {
            "id": "gpt-5",
            "protocol": "openai-responses",
            "context_window": 128000,
            "compact_threshold": 0.8,
            "max_output_tokens": 8192
        }
    }))
    .unwrap();
    assert_eq!(params.provider, "local");
    assert_eq!(params.model.id, "gpt-5");
    assert!(params.model.enabled);

    let result = ProviderModelUpsertResult {
        provider: "local".to_owned(),
        model: "gpt-5".to_owned(),
        created: true,
        path: "providers/local.toml".to_owned(),
        models: 2,
    };
    let encoded = serde_json::to_value(&result).unwrap();
    assert_eq!(
        serde_json::from_value::<ProviderModelUpsertResult>(encoded).unwrap(),
        result
    );
}

#[test]
fn negotiation_prefers_highest_common_version() {
    assert_eq!(negotiate(&[1]), Some(1));
    assert_eq!(negotiate(&[0, 1, 99]), Some(1));
    assert_eq!(negotiate(&[]), None);
    assert_eq!(negotiate(&[99]), None);
}

#[test]
fn user_message_event_round_trips() {
    let event = CoreEvent::UserMessage {
        turn_id: "turn-1".to_owned(),
        text: "fix it".to_owned(),
        attachments: Vec::new(),
    };
    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(encoded["type"], "user.message");
    let decoded: CoreEvent = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn typed_session_item_round_trips_with_stable_metadata() {
    let item = SessionItem {
        item_id: "item_1_user_message".to_owned(),
        session_id: "session-1".to_owned(),
        turn_id: Some("turn-1".to_owned()),
        seq: Some(1),
        status: SessionItemStatus::Completed,
        created_at: Some("2026-12-18T00:00:00Z".to_owned()),
        updated_at: Some("2026-12-18T00:00:00Z".to_owned()),
        revision: 1,
        payload: exec::TurnItemDetails::UserMessage(exec::UserMessageItem {
            text: "fix it".to_owned(),
            attachments: Vec::new(),
        }),
    };
    let encoded = serde_json::to_value(&item).unwrap();
    assert_eq!(encoded["payload"]["type"], "user_message");
    assert_eq!(encoded["payload"]["text"], "fix it");
    assert_eq!(encoded["status"], "completed");
    assert_eq!(encoded["revision"], 1);
    assert_eq!(
        serde_json::from_value::<SessionItem>(encoded).unwrap(),
        item
    );
    assert_eq!(methods::SESSION_ITEM_LIST, "session.item.list");
    assert_eq!(methods::SESSION_ITEM_READ, "session.item.read");
}

#[test]
fn session_item_list_params_default_to_a_bounded_page() {
    let params: SessionItemListParams =
        serde_json::from_value(serde_json::json!({"session_id": "session-1"})).unwrap();
    assert_eq!(params.limit, 50);
    assert_eq!(params.cursor, None);
}

#[test]
fn turn_start_agent_is_optional_and_round_trips() {
    let legacy: TurnStartParams = serde_json::from_value(serde_json::json!({
        "session_id": "session-1",
        "prompt": "fix it"
    }))
    .unwrap();
    assert_eq!(legacy.agent, None);
    assert_eq!(legacy.output_schema, None);
    assert_eq!(legacy.prompt_cache_ttl, None);

    let schema = serde_json::json!({
        "type": "object",
        "properties": {"answer": {"type": "string"}},
        "required": ["answer"]
    });
    let params = TurnStartParams {
        session_id: "session-1".to_owned(),
        prompt: "fix it".to_owned(),
        provider: None,
        model: None,
        quality: None,
        agent: Some("plan".to_owned()),
        rewind_from_seq: None,
        reasoning_effort: None,
        attachment_ids: Vec::new(),
        output_schema: Some(schema.clone()),
        prompt_cache_ttl: Some(PromptCacheTtl::TwelveHours),
    };
    let encoded = serde_json::to_value(&params).unwrap();
    assert_eq!(encoded["agent"], "plan");
    assert_eq!(encoded["output_schema"], schema);
    assert_eq!(encoded["prompt_cache_ttl"], "12h");
    let decoded: TurnStartParams = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, params);

    let result = TurnStartResult {
        turn_id: "turn-1".to_owned(),
        provider: "local".to_owned(),
        model: "chat".to_owned(),
        structured_output_mode: Some(StructuredOutputMode::Native),
    };
    assert_eq!(
        serde_json::to_value(result).unwrap()["structured_output_mode"],
        "native"
    );
}

#[test]
fn attachment_and_user_input_types_round_trip() {
    let attachment = AttachmentRef {
        attachment_id: "attachment-1".to_owned(),
        kind: AttachmentKind::Image,
        name: "screen.png".to_owned(),
        media_type: "image/png".to_owned(),
        byte_len: 12,
    };
    let encoded = serde_json::to_value(&attachment).unwrap();
    assert_eq!(encoded["kind"], "image");
    assert_eq!(
        serde_json::from_value::<AttachmentRef>(encoded).unwrap(),
        attachment
    );

    let submit: UserInputRespondParams = serde_json::from_value(json!({
        "session_id": "session-1",
        "request_id": "request-1",
        "action": "submit",
        "answers": {"name": "Ada", "confirm": true, "tags": ["one", "two"]}
    }))
    .unwrap();
    assert_eq!(submit.action, UserInputAction::Submit);
    assert_eq!(submit.answers.len(), 3);
    assert_eq!(methods::SESSION_ATTACHMENT_PUT, "session.attachment.put");
    assert_eq!(methods::USER_INPUT_RESPOND, "user.input.respond");
}

#[test]
fn event_round_trips() {
    let event = CoreEvent::ToolCompleted {
        turn_id: "turn-1".to_owned(),
        call_id: "call-1".to_owned(),
        name: "read_file".to_owned(),
        ok: true,
        summary: "read 3 lines".to_owned(),
        output: None,
        diff: None,
    };
    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(encoded["type"], "tool.completed");
    let decoded: CoreEvent = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, event);

    let search = CoreEvent::WebSearch {
        turn_id: "turn-1".to_owned(),
        call_id: "ws-1".to_owned(),
        status: crate::exec::WebSearchStatus::Completed,
        query: Some("rust news".to_owned()),
    };
    let encoded = serde_json::to_value(&search).unwrap();
    assert_eq!(encoded["type"], "web_search");
    assert_eq!(encoded["data"]["status"], "completed");
    let decoded: CoreEvent = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, search);
}

#[test]
fn event_notifications_carry_item_projection_additively() {
    let mut notification = EventNotification::new(
        "session-1",
        7,
        CoreEvent::TurnDelta {
            turn_id: "turn-1".to_owned(),
            text: "hello".to_owned(),
        },
    );
    assert!(
        serde_json::to_value(&notification)
            .unwrap()
            .get("params")
            .and_then(|params| params.get("items"))
            .is_none()
    );
    notification.params.items.push(exec::ItemEvent::Updated {
        item: exec::TurnItem {
            id: "item_agent".to_owned(),
            details: exec::TurnItemDetails::AgentMessage(exec::AgentMessageItem {
                text: "hello".to_owned(),
            }),
        },
    });
    let encoded = serde_json::to_value(&notification).unwrap();
    assert_eq!(encoded["params"]["items"][0]["type"], "item.updated");
    assert_eq!(
        encoded["params"]["items"][0]["item"]["type"],
        "agent_message"
    );
    assert_eq!(
        serde_json::from_value::<EventNotification>(encoded).unwrap(),
        notification
    );

    let legacy = serde_json::from_value::<EventNotification>(json!({
        "jsonrpc": "2.0",
        "kl_protocol": 1,
        "method": "event",
        "params": {
            "session_id": "session-1",
            "seq": 1,
            "event": {"type": "turn.started", "data": {"turn_id": "turn-1"}}
        }
    }))
    .unwrap();
    assert!(legacy.params.items.is_empty());
}

fn fixture(name: &str) -> serde_json::Value {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let current = std::env::current_dir().unwrap();
    let path = manifest
        .ancestors()
        .chain(current.ancestors())
        .map(|directory| directory.join("schemas/protocol/v1/fixtures").join(name))
        .find(|candidate| candidate.exists())
        .unwrap_or_else(|| panic!("could not find protocol fixture {name}"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    serde_json::from_str(&text).expect("fixture must be valid JSON")
}

#[test]
fn r3_methods_and_error_codes_are_stable() {
    assert_eq!(methods::SERVER_INFO, "server.info");
    assert_eq!(methods::SESSION_ATTACH, "session.attach");
    assert_eq!(methods::SESSION_DETACH, "session.detach");
    assert_eq!(methods::SESSION_LEASE, "session.lease");
    assert_eq!(methods::SESSION_SEARCH, "session.search");
    assert_eq!(methods::SESSION_CONTEXT, "session.context");
    assert_eq!(methods::SESSION_NEW_CONTEXT, "session.new_context");
    assert_eq!(methods::SESSION_CD, "session.cd");
    assert_eq!(methods::SESSION_RECAP, "session.recap");
    assert_eq!(methods::SKILL_SET_ENABLED, "skill.set_enabled");
    assert_eq!(methods::HOOK_LIST, "hook.list");
    assert_eq!(methods::MCP_INSPECT, "mcp.inspect");
    assert_eq!(methods::MCP_RELOAD, "mcp.reload");
    assert_eq!(methods::MCP_RESOURCE_READ, "mcp.resource.read");
    assert_eq!(methods::MCP_PROMPT_GET, "mcp.prompt.get");
    assert_eq!(methods::SUBAGENT_SPAWN, "subagent.spawn");
    assert_eq!(methods::SUBAGENT_LIST, "subagent.list");
    assert_eq!(methods::SUBAGENT_GET, "subagent.get");
    assert_eq!(methods::SUBAGENT_MESSAGE, "subagent.message");
    assert_eq!(methods::SUBAGENT_WAIT, "subagent.wait");
    assert_eq!(methods::SUBAGENT_INTERRUPT, "subagent.interrupt");
    assert_eq!(methods::SUBAGENT_CLOSE, "subagent.close");
    assert_eq!(methods::SUBAGENT_RESUME, "subagent.resume");
    assert_eq!(methods::SESSION_PIN, "session.pin");
    assert_eq!(methods::SESSION_HIDE, "session.hide");
    assert_eq!(methods::SESSION_STOP, "session.stop");
    assert_eq!(methods::WORKSPACE_DIFF, "workspace.diff");
    assert_eq!(methods::WORKSPACE_WORKTREE, "workspace.worktree");
    assert_eq!(methods::WORKSPACE_TRUST, "workspace.trust");
    assert_eq!(methods::WORKSPACE_TRUST_GET, "workspace.trust.get");
    assert_eq!(methods::TURN_STEER, "turn.steer");
    assert_eq!(methods::QUEUE_LIST, "queue.list");
    assert_eq!(methods::QUEUE_ENQUEUE, "queue.enqueue");
    assert_eq!(methods::QUEUE_REMOVE, "queue.remove");
    assert_eq!(methods::QUEUE_RUN_NEXT, "queue.run_next");
    assert_eq!(error_codes::SESSION_BUSY, -32008);
    assert_eq!(error_codes::LEASE_REQUIRED, -32009);
}

#[test]
fn workspace_trust_types_round_trip() {
    let params: WorkspaceTrustParams =
        serde_json::from_value(json!({"workspace": "D:/work"})).unwrap();
    assert_eq!(params.workspace.as_deref(), Some("D:/work"));
    let result = WorkspaceTrustResult {
        workspace: "D:/work/nested".to_owned(),
        project_root: "D:/work".to_owned(),
        trusted: true,
    };
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!({
            "workspace": "D:/work/nested",
            "project_root": "D:/work",
            "trusted": true
        })
    );
    let status = WorkspaceTrustGetResult {
        workspace: "D:/work/nested".to_owned(),
        project_root: "D:/work".to_owned(),
        state: ProjectTrustState::Untrusted,
    };
    assert_eq!(
        serde_json::to_value(status).unwrap()["state"],
        json!("untrusted")
    );
}

#[test]
fn session_recap_types_round_trip() {
    let params: SessionRecapParams =
        serde_json::from_value(json!({"session_id": "session-1"})).unwrap();
    assert_eq!(params.session_id.as_deref(), Some("session-1"));

    let result = SessionRecapResult {
        summary: "Implemented the fix and verified tests.".to_owned(),
        messages: 4,
        provider: "scripted".to_owned(),
        model: "scripted".to_owned(),
    };
    let encoded = serde_json::to_value(&result).unwrap();
    assert_eq!(encoded["messages"], 4);
    assert_eq!(
        serde_json::from_value::<SessionRecapResult>(encoded).unwrap(),
        result
    );
}

#[test]
fn legacy_provider_model_summary_defaults_capabilities() {
    let summary: ProviderModelSummary = serde_json::from_value(json!({
        "provider": "local",
        "model": "legacy",
        "protocol": "openai-chat",
        "url": "https://example.test/chat",
        "context_window": 8192,
        "compact_threshold": 0.8,
        "max_output_tokens": 1024,
        "enabled": true,
        "key_configured": true,
        "available": true,
        "detail": "configured"
    }))
    .unwrap();
    assert!(summary.capabilities.is_empty());
    let encoded = serde_json::to_value(summary).unwrap();
    assert!(encoded.get("capabilities").is_none());
}

#[test]
fn session_context_types_round_trip() {
    let params: SessionContextParams =
        serde_json::from_value(json!({"session_id": "session-1"})).unwrap();
    assert_eq!(params.session_id.as_deref(), Some("session-1"));
    let result = SessionContextResult {
        session_id: "session-1".to_owned(),
        workspace: "D:/work".to_owned(),
        provider: "scripted".to_owned(),
        model: "scripted".to_owned(),
        context_window: 8192,
        compact_threshold: 0.8,
        max_output_tokens: 1024,
        effective_context_budget_tokens: 6553,
        context_used_tokens: 120,
        context_remaining_tokens: 6433,
        window_messages: 2,
        history_messages: 6,
        context_start: 4,
        sources: vec![ContextSource {
            kind: ContextSourceKind::Memory,
            label: "notes.md".to_owned(),
            path: None,
            bytes: 42,
            truncated: false,
        }],
    };
    let encoded = serde_json::to_value(&result).unwrap();
    assert_eq!(encoded["sources"][0]["kind"], "memory");
    assert_eq!(
        serde_json::from_value::<SessionContextResult>(encoded).unwrap(),
        result
    );

    let new_context = SessionNewContextResult {
        session_id: "session-1".to_owned(),
        window_messages_before: 2,
        window_messages_after: 0,
        preserved_messages: 6,
        context_start: 6,
    };
    let encoded = serde_json::to_value(&new_context).unwrap();
    assert_eq!(
        serde_json::from_value::<SessionNewContextResult>(encoded).unwrap(),
        new_context
    );
}

#[test]
fn context_events_round_trip() {
    for event in [
        CoreEvent::ContextSources {
            turn_id: "turn-1".to_owned(),
            sources: vec![ContextSource {
                kind: ContextSourceKind::Skills,
                label: "1 enabled skill(s)".to_owned(),
                path: None,
                bytes: 18,
                truncated: false,
            }],
            used_tokens: 12,
            remaining_tokens: 100,
        },
        CoreEvent::ContextWindowReset {
            turn_id: Some("turn-1".to_owned()),
            window_messages_before: 4,
            window_messages_after: 0,
            preserved_messages: 4,
            context_start: 4,
        },
    ] {
        let encoded = serde_json::to_value(&event).unwrap();
        assert_eq!(serde_json::from_value::<CoreEvent>(encoded).unwrap(), event);
    }
}

#[test]
fn hook_list_types_round_trip_and_context_hook_kind_is_stable() {
    let params: HookListParams = serde_json::from_value(json!({"event": "session_start"})).unwrap();
    assert_eq!(params.event.as_deref(), Some("session_start"));
    let result = HookListResult {
        hooks: vec![HookInfo {
            event: "session_start".to_owned(),
            index: 0,
            command: "echo hook".to_owned(),
        }],
    };
    let encoded = serde_json::to_value(&result).unwrap();
    assert_eq!(encoded["hooks"][0]["event"], "session_start");
    assert_eq!(
        serde_json::from_value::<HookListResult>(encoded).unwrap(),
        result
    );
    assert_eq!(ContextSourceKind::Hook.as_str(), "hook");
}

#[test]
fn mcp_extended_types_round_trip_and_context_resource_kind_is_stable() {
    let inspect = McpInspectResult {
        servers: vec![McpServerInfo {
            name: "alpha".to_owned(),
            enabled: true,
            connected: true,
            error: None,
            capabilities: vec!["prompts".to_owned(), "resources".to_owned()],
            tool_count: 1,
            resource_count: 1,
            template_count: 1,
            prompt_count: 1,
        }],
        tools: vec![McpToolInfo {
            name: "mcp__alpha__echo".to_owned(),
            description: "Echo".to_owned(),
            source: "mcp".to_owned(),
        }],
        resources: vec![McpResourceInfo {
            server: "alpha".to_owned(),
            uri: "kl://notes".to_owned(),
            name: "Notes".to_owned(),
            description: "Project notes".to_owned(),
            mime_type: Some("text/plain".to_owned()),
        }],
        templates: vec![McpResourceTemplateInfo {
            server: "alpha".to_owned(),
            uri_template: "kl://file/{path}".to_owned(),
            name: "File".to_owned(),
            description: String::new(),
            mime_type: None,
        }],
        prompts: vec![McpPromptInfo {
            server: "alpha".to_owned(),
            name: "review".to_owned(),
            description: "Review a target".to_owned(),
            arguments: vec![McpPromptArgumentInfo {
                name: "target".to_owned(),
                description: "Target".to_owned(),
                required: true,
            }],
        }],
        subscriptions: vec![McpResourceSubscriptionInfo {
            server: "alpha".to_owned(),
            uri: "kl://notes".to_owned(),
        }],
    };
    let encoded = serde_json::to_value(&inspect).unwrap();
    assert_eq!(
        serde_json::from_value::<McpInspectResult>(encoded).unwrap(),
        inspect
    );

    let read = McpResourceReadResult {
        server: "alpha".to_owned(),
        uri: "kl://notes".to_owned(),
        contents: vec![McpResourceContentInfo {
            uri: "kl://notes".to_owned(),
            mime_type: Some("text/plain".to_owned()),
            text: Some("hello".to_owned()),
            blob: None,
            truncated: false,
        }],
    };
    assert_eq!(
        serde_json::from_value::<McpResourceReadResult>(serde_json::to_value(&read).unwrap())
            .unwrap(),
        read
    );

    let prompt = McpPromptGetResult {
        server: "alpha".to_owned(),
        name: "review".to_owned(),
        description: Some("Review a target".to_owned()),
        messages: vec![McpPromptMessage {
            role: "user".to_owned(),
            text: "Review src/lib.rs".to_owned(),
        }],
    };
    assert_eq!(
        serde_json::from_value::<McpPromptGetResult>(serde_json::to_value(&prompt).unwrap())
            .unwrap(),
        prompt
    );

    let subscribe = McpResourceSubscribeResult {
        server: "alpha".to_owned(),
        uri: "kl://notes".to_owned(),
        subscribed: true,
    };
    assert_eq!(
        serde_json::from_value::<McpResourceSubscribeResult>(
            serde_json::to_value(&subscribe).unwrap()
        )
        .unwrap(),
        subscribe
    );
    assert_eq!(methods::MCP_RESOURCE_SUBSCRIBE, "mcp.resource.subscribe");
    assert_eq!(
        methods::MCP_RESOURCE_UNSUBSCRIBE,
        "mcp.resource.unsubscribe"
    );

    let event = McpEventNotification::new(McpEventParams {
        server: "alpha".to_owned(),
        kind: McpEventKind::ResourceUpdated,
        uri: Some("kl://notes".to_owned()),
    });
    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(encoded["method"], "mcp.event");
    assert_eq!(encoded["params"]["kind"], "resource_updated");
    assert_eq!(
        serde_json::from_value::<McpEventNotification>(encoded).unwrap(),
        event
    );
    assert_eq!(ContextSourceKind::McpResource.as_str(), "mcp_resource");
}

#[test]
fn session_search_types_round_trip_and_default_archived_filter() {
    let params: SessionSearchParams = serde_json::from_value(json!({
        "query": "needle",
        "session_id": "session-1",
        "workspace": "D:/work",
        "cursor": 20,
        "limit": 10
    }))
    .unwrap();
    assert_eq!(params.query, "needle");
    assert!(!params.archived);
    assert_eq!(params.cursor, Some(20));
    assert_eq!(params.limit, Some(10));

    let result = SessionSearchResult {
        matches: vec![SessionSearchMatch {
            session_id: "session-1".to_owned(),
            title: Some("Fix parser".to_owned()),
            workspace: "D:/work".to_owned(),
            role: "assistant".to_owned(),
            message_index: 4,
            snippet: "... fix Needle ...".to_owned(),
            match_start: 8,
            match_end: 14,
        }],
        next_cursor: Some(10),
    };
    let encoded = serde_json::to_value(&result).unwrap();
    assert_eq!(encoded["matches"][0]["match_start"].as_u64(), Some(8));
    assert_eq!(
        serde_json::from_value::<SessionSearchResult>(encoded).unwrap(),
        result
    );
}

#[test]
fn skill_enable_types_round_trip() {
    let params: SkillSetEnabledParams = serde_json::from_value(json!({
        "session_id": "session-1",
        "name": "skill-creator",
        "enabled": false
    }))
    .unwrap();
    assert!(!params.enabled);
    let result = SkillSetEnabledResult {
        name: params.name,
        enabled: params.enabled,
    };
    assert_eq!(
        serde_json::from_value::<SkillSetEnabledResult>(serde_json::to_value(&result).unwrap())
            .unwrap(),
        result
    );
}

#[test]
fn session_attach_params_allow_a_missing_after_seq() {
    let params: SessionAttachParams =
        serde_json::from_value(json!({ "session_id": "session-1" })).unwrap();
    assert_eq!(params.session_id, "session-1");
    assert_eq!(params.after_seq, None);

    let params: SessionAttachParams =
        serde_json::from_value(json!({ "session_id": "session-1", "after_seq": 4 })).unwrap();
    assert_eq!(params.after_seq, Some(4));
}

#[test]
fn session_attach_result_replays_event_records() {
    let result: SessionAttachResult = serde_json::from_value(json!({
        "session_id": "session-1",
        "replay": [
            {
                "session_id": "session-1",
                "seq": 3,
                "event": { "type": "turn.started", "data": { "turn_id": "turn-1" } }
            }
        ],
        "last_seq": 3,
        "lease_held": true
    }))
    .unwrap();
    assert_eq!(result.replay.len(), 1);
    assert_eq!(result.replay[0].seq, 3);
    assert_eq!(
        result.replay[0].event,
        CoreEvent::TurnStarted {
            turn_id: "turn-1".to_owned()
        }
    );
    assert_eq!(result.last_seq, 3);
    assert!(result.lease_held);
}

#[test]
fn shared_fixtures_match_the_r3_contracts() {
    let server_info: ServerInfoResult =
        serde_json::from_value(fixture("server_info_result.json")["result"].clone()).unwrap();
    assert_eq!(server_info.server_name, "kl-core");
    assert_eq!(server_info.protocol_version, PROTOCOL_VERSION);
    assert_eq!(server_info.transport, "stdio");

    let attach: SessionAttachResult =
        serde_json::from_value(fixture("session_attach_result.json")["result"].clone()).unwrap();
    assert_eq!(attach.session_id, "session-1");
    assert_eq!(attach.replay.len(), 1);
    assert_eq!(attach.last_seq, 3);
    assert!(attach.lease_held);

    let detach: SessionDetachResult =
        serde_json::from_value(fixture("session_detach_result.json")["result"].clone()).unwrap();
    assert!(detach.detached);

    let lease: SessionLeaseResult =
        serde_json::from_value(fixture("session_lease_result.json")["result"].clone()).unwrap();
    assert_eq!(lease.session_id, "session-1");
    assert_eq!(lease.expires_at_unix_ms, 1760000060000);
}

#[test]
fn memory_methods_are_stable() {
    assert_eq!(methods::MEMORY_LIST, "memory.list");
    assert_eq!(methods::MEMORY_READ, "memory.read");
    assert_eq!(methods::MEMORY_WRITE, "memory.write");
    assert_eq!(methods::MEMORY_DELETE, "memory.delete");
}

#[test]
fn memory_params_use_snake_case_and_optional_scope() {
    let params: MemoryListParams =
        serde_json::from_value(json!({ "session_id": "session-1" })).unwrap();
    assert_eq!(params.session_id, "session-1");
    assert_eq!(params.scope, None);

    let params: MemoryReadParams = serde_json::from_value(json!({
        "session_id": "session-1",
        "name": "notes.md",
        "scope": "user"
    }))
    .unwrap();
    assert_eq!(params.session_id, "session-1");
    assert_eq!(params.name, "notes.md");
    assert_eq!(params.scope.as_deref(), Some("user"));

    let params: MemoryWriteParams = serde_json::from_value(json!({
        "session_id": "session-1",
        "name": "notes.md",
        "content": "# hello"
    }))
    .unwrap();
    assert_eq!(params.session_id, "session-1");
    assert_eq!(params.content, "# hello");
    assert_eq!(params.scope, None);
}

#[test]
fn shared_fixtures_match_the_memory_contracts() {
    let list: MemoryListResult =
        serde_json::from_value(fixture("memory_list_result.json")["result"].clone()).unwrap();
    assert_eq!(list.entries.len(), 1);
    assert_eq!(list.entries[0].name, "notes.md");
    assert_eq!(list.entries[0].scope, "workspace");
    assert_eq!(list.entries[0].size_bytes, 7);

    let read: MemoryReadResult =
        serde_json::from_value(fixture("memory_read_result.json")["result"].clone()).unwrap();
    assert_eq!(read.name, "notes.md");
    assert_eq!(read.scope, "workspace");
    assert_eq!(read.content, "# hello\n");

    let write: MemoryWriteResult =
        serde_json::from_value(fixture("memory_write_result.json")["result"].clone()).unwrap();
    assert_eq!(write.name, "notes.md");
    assert_eq!(write.scope, "workspace");
    assert_eq!(write.size_bytes, 7);

    let delete: MemoryDeleteResult =
        serde_json::from_value(fixture("memory_delete_result.json")["result"].clone()).unwrap();
    assert_eq!(delete.name, "notes.md");
    assert_eq!(delete.scope, "workspace");
    assert!(delete.deleted);
}

#[test]
fn session_goal_types_round_trip() {
    let goal = SessionGoal {
        objective: "ship the migration".to_owned(),
        status: GoalStatus::Active,
        token_budget: Some(20_000),
        tokens_used: 120,
        time_used_seconds: 5,
        created_at_unix_ms: 1_760_000_000_000,
        updated_at_unix_ms: 1_760_000_005_000,
    };
    let params = SessionGoalSetParams {
        session_id: Some("session-1".to_owned()),
        objective: Some(goal.objective.clone()),
        status: Some(GoalStatus::Active),
        token_budget: goal.token_budget,
        clear_token_budget: false,
    };
    let encoded = serde_json::to_value(&params).unwrap();
    assert_eq!(encoded["status"], "active");
    assert_eq!(
        serde_json::from_value::<SessionGoalSetParams>(encoded).unwrap(),
        params
    );
    assert_eq!(
        serde_json::from_value::<SessionGoal>(serde_json::to_value(&goal).unwrap()).unwrap(),
        goal
    );
    let result = SessionGoalSetResult { goal };
    let encoded = serde_json::to_value(&result).unwrap();
    assert_eq!(encoded["goal"]["token_budget"], 20_000);
    let event = CoreEvent::GoalUpdated {
        goal: Some(result.goal),
    };
    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(encoded["type"], "goal.updated");
    assert_eq!(serde_json::from_value::<CoreEvent>(encoded).unwrap(), event);
}

#[test]
fn goal_status_parses_aliases_and_rejects_unknown_values() {
    assert_eq!(GoalStatus::parse("active"), Some(GoalStatus::Active));
    assert_eq!(
        GoalStatus::parse("USAGE-LIMITED"),
        Some(GoalStatus::UsageLimited)
    );
    assert_eq!(
        GoalStatus::parse("budget limited"),
        Some(GoalStatus::BudgetLimited)
    );
    assert_eq!(GoalStatus::parse("done"), Some(GoalStatus::Complete));
    assert_eq!(GoalStatus::parse("mystery"), None);
}

#[test]
fn persistent_reasoning_effort_round_trips() {
    assert_eq!(
        ReasoningEffort::parse("PERSISTENT"),
        Some(ReasoningEffort::Persistent)
    );
    assert_eq!(ReasoningEffort::Persistent.as_str(), "persistent");
    assert_eq!(
        serde_json::from_value::<ReasoningEffort>(serde_json::json!("persistent")).unwrap(),
        ReasoningEffort::Persistent
    );
}

#[test]
fn process_types_round_trip_and_serialize_status() {
    let process = ProcessInfo {
        id: "job-1".to_owned(),
        session_id: "session-1".to_owned(),
        command: "cargo test".to_owned(),
        workspace: "D:\\workspace".to_owned(),
        pid: Some(42),
        status: ProcessStatus::Running,
        exit_code: None,
        pty: true,
        started_at_unix_ms: 1_760_000_000_000,
        output_truncated: false,
    };
    let encoded = serde_json::to_value(&process).unwrap();
    assert_eq!(encoded["status"], "running");
    assert_eq!(encoded["pid"], 42);
    assert_eq!(
        serde_json::from_value::<ProcessInfo>(encoded).unwrap(),
        process
    );

    let read = ProcessReadResult {
        process,
        output: "ready\n".to_owned(),
        next_cursor: 6,
        truncated: false,
    };
    let encoded = serde_json::to_value(&read).unwrap();
    assert_eq!(encoded["output"], "ready\n");
    assert_eq!(encoded["next_cursor"], 6);
    assert_eq!(
        serde_json::from_value::<ProcessReadResult>(encoded).unwrap(),
        read
    );
    let read_params = ProcessReadParams {
        process_id: "job-1".to_owned(),
        cursor: 0,
        limit: Some(8192),
        tail: true,
    };
    let encoded = serde_json::to_value(&read_params).unwrap();
    assert_eq!(encoded["tail"], true);
    assert_eq!(
        serde_json::from_value::<ProcessReadParams>(encoded).unwrap(),
        read_params
    );
    let event = ProcessEventNotification::new(ProcessEventParams {
        session_id: "session-1".to_owned(),
        process: read.process.clone(),
        start_cursor: 0,
        next_cursor: 6,
        output: "ready\n".to_owned(),
        truncated: false,
    });
    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(encoded["method"], PROCESS_EVENT_METHOD);
    assert_eq!(encoded["params"]["process"]["id"], "job-1");
    assert_eq!(
        serde_json::from_value::<ProcessEventNotification>(encoded).unwrap(),
        event
    );

    let clean = ProcessCleanParams {
        session_id: "session-1".to_owned(),
    };
    let encoded = serde_json::to_value(&clean).unwrap();
    assert_eq!(encoded["session_id"], "session-1");
    assert_eq!(
        serde_json::from_value::<ProcessCleanParams>(encoded).unwrap(),
        clean
    );
    assert!(serde_json::from_value::<ProcessCleanParams>(json!({})).is_err());
}

#[test]
fn subagent_types_round_trip_and_default_session_kind() {
    let info = SubagentInfo {
        session_id: "child-1".to_owned(),
        parent_session_id: "parent-1".to_owned(),
        name: Some("scout".to_owned()),
        task: Some("inspect".to_owned()),
        last_message: Some("done".to_owned()),
        status: SubagentStatus::Completed,
        active_turn_id: None,
        message_count: 2,
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        updated_at: "2026-01-01T00:00:01Z".to_owned(),
    };
    let encoded = serde_json::to_value(&info).unwrap();
    assert_eq!(encoded["status"], "completed");
    assert_eq!(
        serde_json::from_value::<SubagentInfo>(encoded).unwrap(),
        info
    );

    let params = SubagentSpawnParams {
        parent_session_id: Some("parent-1".to_owned()),
        prompt: "inspect".to_owned(),
        name: Some("scout".to_owned()),
    };
    assert_eq!(
        serde_json::from_value::<SubagentSpawnParams>(serde_json::to_value(&params).unwrap())
            .unwrap(),
        params
    );
    let wait = SubagentWaitParams {
        session_id: "child-1".to_owned(),
        timeout_ms: 50,
    };
    assert_eq!(
        serde_json::from_value::<SubagentWaitParams>(serde_json::to_value(&wait).unwrap()).unwrap(),
        wait
    );
    assert_eq!(SessionKind::default(), SessionKind::Main);
    assert_eq!(SessionKind::Side.as_str(), "side");
    let side = SessionSideStartParams {
        parent_session_id: Some("parent-1".to_owned()),
        reuse: true,
    };
    assert_eq!(
        serde_json::from_value::<SessionSideStartParams>(serde_json::to_value(&side).unwrap())
            .unwrap(),
        side
    );
    assert_eq!(SubagentStatus::WaitingInput.as_str(), "waiting_input");
}

#[test]
fn agent_center_session_controls_round_trip() {
    let list = SessionListParams {
        include_hidden: true,
        ..SessionListParams::default()
    };
    let encoded = serde_json::to_value(&list).unwrap();
    assert_eq!(encoded["include_hidden"], true);
    assert_eq!(
        serde_json::from_value::<SessionListParams>(encoded).unwrap(),
        list
    );

    let pin = SessionPinParams {
        session_id: "session-1".to_owned(),
        pinned: true,
    };
    assert_eq!(
        serde_json::from_value::<SessionPinParams>(serde_json::to_value(&pin).unwrap()).unwrap(),
        pin
    );
    let hide = SessionHideParams {
        session_id: "session-1".to_owned(),
        hidden: true,
    };
    assert_eq!(
        serde_json::from_value::<SessionHideParams>(serde_json::to_value(&hide).unwrap()).unwrap(),
        hide
    );
    let stop = SessionStopResult {
        session_id: "session-1".to_owned(),
        stopped: true,
        turn_id: Some("turn-1".to_owned()),
    };
    assert_eq!(
        serde_json::from_value::<SessionStopResult>(serde_json::to_value(&stop).unwrap()).unwrap(),
        stop
    );
}

#[test]
fn hook_prompt_event_and_item_round_trip() {
    let fragments = vec![exec::HookPromptFragment {
        text: "guardrail context".to_owned(),
        hook_run_id: "pre_tool-1".to_owned(),
    }];
    let event = CoreEvent::HookPrompt {
        turn_id: Some("turn-1".to_owned()),
        fragments: fragments.clone(),
    };
    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(encoded["type"], "hook.prompt");
    assert_eq!(encoded["data"]["fragments"][0]["hook_run_id"], "pre_tool-1");
    assert_eq!(serde_json::from_value::<CoreEvent>(encoded).unwrap(), event);

    let item = exec::hook_prompt_item("item_7_hook_prompt".to_owned(), &fragments);
    let encoded = serde_json::to_value(&item).unwrap();
    assert_eq!(encoded["type"], "hook_prompt");
    assert_eq!(encoded["fragments"][0]["text"], "guardrail context");
    assert_eq!(
        serde_json::from_value::<exec::TurnItem>(encoded).unwrap(),
        item
    );
}

#[test]
fn approval_prefix_decision_and_event_round_trip() {
    assert_eq!(
        serde_json::to_value(ApprovalDecision::AllowPrefix).unwrap(),
        serde_json::json!("allow_prefix")
    );
    let event = CoreEvent::ToolApprovalRequested {
        turn_id: "turn-1".to_owned(),
        call_id: "call-1".to_owned(),
        approval_id: "approval-1".to_owned(),
        name: "shell".to_owned(),
        action: "shell".to_owned(),
        resource: "cargo test".to_owned(),
        resources: vec!["cargo test".to_owned()],
        args: serde_json::json!({"command": "cargo test"}),
        reason: "requires approval".to_owned(),
        proposed_execpolicy_amendment: Some(vec!["cargo".to_owned(), "test".to_owned()]),
    };
    let value = serde_json::to_value(&event).unwrap();
    assert_eq!(
        value["data"]["proposed_execpolicy_amendment"],
        serde_json::json!(["cargo", "test"])
    );
    assert_eq!(
        value["data"]["resources"],
        serde_json::json!(["cargo test"])
    );
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<CoreEvent>(value.clone()).unwrap()).unwrap(),
        serde_json::to_value(event).unwrap()
    );
    let mut legacy = value;
    legacy["data"].as_object_mut().unwrap().remove("resources");
    let legacy = serde_json::from_value::<CoreEvent>(legacy).unwrap();
    assert!(matches!(
        legacy,
        CoreEvent::ToolApprovalRequested { resources, .. } if resources.is_empty()
    ));
}
