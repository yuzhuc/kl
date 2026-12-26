use super::*;
use std::io::Cursor;

#[test]
fn parses_model_ids_from_common_gateway_shapes() {
    let openai = serde_json::json!({
        "data": [{"id": "gpt-5"}, {"id": "gpt-5"}, {"id": " "}]
    });
    assert_eq!(parse_model_ids(&openai), vec!["gpt-5"]);

    let gateway = serde_json::json!({
        "models": ["deepseek-chat", {"id": "deepseek-reasoner"}, {"name": "other"}]
    });
    assert_eq!(
        parse_model_ids(&gateway),
        vec!["deepseek-chat", "deepseek-reasoner", "other"]
    );
    assert!(parse_model_ids(&serde_json::json!({"object": "list"})).is_empty());
}

struct TestAdapter(Protocol);

impl ProtocolAdapter for TestAdapter {
    fn protocol(&self) -> Protocol {
        self.0
    }

    fn stream_chat(
        &self,
        _request: &ChatRequest,
        _cancel: &CancellationToken,
        _on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        Err(ProviderError::invalid("test adapter is not called"))
    }
}

fn route(
    provider: &str,
    model: &str,
    protocol: Protocol,
    url: &str,
) -> (ModelMetadata, Arc<dyn Provider>) {
    let metadata = ModelMetadata::new(provider, model, protocol, url, 1000, 0.5, 100);
    let bound = BoundProvider::new(metadata.clone(), Arc::new(TestAdapter(protocol)));
    (metadata, Arc::new(bound) as Arc<dyn Provider>)
}

#[test]
fn sse_joins_multiline_data() {
    let stream = "event: message\n: comment\ndata: {\"a\":\ndata: 1}\n\n";
    let mut payloads = Vec::new();
    read_sse(
        Cursor::new(stream),
        &CancellationToken::new(),
        &mut |data| {
            payloads.push(data.to_owned());
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(payloads, vec!["{\"a\":\n1}"]);
}

#[test]
fn read_sse_checks_cancellation() {
    let token = CancellationToken::new();
    token.cancel();
    let result = read_sse(Cursor::new("data: {}\n\n"), &token, &mut |_| Ok(()));
    assert_eq!(result.unwrap_err().kind, ProviderErrorKind::Cancelled);
}

#[test]
fn chat_message_text_concatenates_parts() {
    let message = ChatMessage::assistant_with_text("hello", Vec::new());
    assert_eq!(message.text(), "hello");
}

#[test]
fn chat_bodies_serialize_image_attachments_for_each_protocol() {
    let mut request = ChatRequest::new(
        "model",
        vec![ChatMessage::user_with_content(vec![
            ContentPart::Text("describe this".to_owned()),
            ContentPart::Image(ImageAttachment {
                attachment_id: "image-1".to_owned(),
                name: "screen.png".to_owned(),
                media_type: "image/png".to_owned(),
                byte_len: 3,
            }),
        ])],
    );
    request.set_image("image-1", "image/png", vec![1, 2, 3]);

    let openai = crate::openai::openai_body(&request);
    assert_eq!(openai["messages"][0]["content"][1]["type"], "image_url");
    assert_eq!(
        openai["messages"][0]["content"][1]["image_url"]["url"],
        "data:image/png;base64,AQID"
    );

    let responses = crate::responses::responses_body(&request);
    assert_eq!(responses["input"][0]["content"][1]["type"], "input_image");
    assert_eq!(
        responses["input"][0]["content"][1]["image_url"],
        "data:image/png;base64,AQID"
    );

    let anthropic = crate::anthropic::anthropic_body(&request);
    assert_eq!(anthropic["messages"][0]["content"][1]["type"], "image");
    assert_eq!(
        anthropic["messages"][0]["content"][1]["source"]["data"],
        "AQID"
    );
}

#[test]
fn tool_result_images_serialize_for_each_protocol() {
    let mut request = ChatRequest::new(
        "model",
        vec![ChatMessage::tool_with_images(
            "call-1",
            "viewed image",
            vec![ImageAttachment {
                attachment_id: "image-1".to_owned(),
                name: "screen.png".to_owned(),
                media_type: "image/png".to_owned(),
                byte_len: 3,
            }],
        )],
    );
    request.set_image("image-1", "image/png", vec![1, 2, 3]);

    let openai = crate::openai::openai_body(&request);
    assert_eq!(openai["messages"].as_array().unwrap().len(), 2);
    assert_eq!(openai["messages"][0]["role"], "tool");
    assert_eq!(openai["messages"][0]["content"], "viewed image");
    assert_eq!(openai["messages"][1]["role"], "user");
    assert_eq!(openai["messages"][1]["content"][1]["type"], "image_url");
    assert_eq!(
        openai["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/png;base64,AQID"
    );

    let responses = crate::responses::responses_body(&request);
    assert_eq!(responses["input"][0]["type"], "function_call_output");
    assert_eq!(responses["input"][0]["output"][0]["type"], "input_text");
    assert_eq!(responses["input"][0]["output"][1]["type"], "input_image");
    assert_eq!(
        responses["input"][0]["output"][1]["image_url"],
        "data:image/png;base64,AQID"
    );

    let anthropic = crate::anthropic::anthropic_body(&request);
    let tool_result = &anthropic["messages"][0]["content"][0];
    assert_eq!(tool_result["type"], "tool_result");
    assert_eq!(tool_result["content"][0]["type"], "text");
    assert_eq!(tool_result["content"][1]["type"], "image");
    assert_eq!(tool_result["content"][1]["source"]["data"], "AQID");
}

#[test]
fn routes_by_provider_and_model_to_bound_protocol() {
    let router = ProviderRouter::new(
        vec![
            route(
                "opencode",
                "gpt-5-chat",
                Protocol::OpenAiChat,
                "https://gateway.example/v1/chat/completions",
            ),
            route(
                "opencode",
                "claude-native",
                Protocol::Anthropic,
                "https://gateway.example/v1/messages",
            ),
            route(
                "opencode",
                "gpt-5-responses",
                Protocol::OpenAiResponses,
                "https://gateway.example/custom/responses",
            ),
        ],
        "opencode",
        "gpt-5-responses",
    );

    let (provider, metadata) = router
        .get(Some("opencode"), Some("gpt-5-responses"))
        .unwrap();
    assert_eq!(provider.kind(), "openai-responses");
    assert_eq!(metadata.protocol, Protocol::OpenAiResponses);
    assert_eq!(metadata.url, "https://gateway.example/custom/responses");
    let listed = router.list();
    assert_eq!(listed.len(), 3);
    let chat = listed
        .iter()
        .find(|model| model.model == "gpt-5-chat")
        .unwrap();
    assert_eq!(
        chat.capabilities,
        [
            "tools",
            "parallel_tools",
            "vision",
            "structured_output",
            "reasoning_effort",
            "output_verbosity"
        ]
    );
    let anthropic = listed
        .iter()
        .find(|model| model.model == "claude-native")
        .unwrap();
    assert_eq!(
        anthropic.capabilities,
        ["tools", "parallel_tools", "vision"]
    );
}

#[test]
fn capabilities_combine_protocol_catalog_and_explicit_overrides() {
    let catalog = crate::lookup_model("opencode", "gpt-5-chat").unwrap();
    let metadata = route(
        "opencode",
        "gpt-5-chat",
        Protocol::OpenAiChat,
        "https://gateway.example/v1/chat/completions",
    )
    .0
    .with_catalog(Some(catalog));
    assert_eq!(
        metadata.capabilities().names(),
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

    let responses = route(
        "opencode",
        "gpt-5-responses",
        Protocol::OpenAiResponses,
        "https://gateway.example/custom/responses",
    )
    .0
    .with_catalog(Some(catalog));
    assert_eq!(
        responses.capabilities().names(),
        [
            "tools",
            "parallel_tools",
            "vision",
            "prompt_cache",
            "structured_output",
            "reasoning_effort",
            "reasoning_summary",
            "output_verbosity",
            "search_tool"
        ]
    );

    let overridden = metadata.with_capabilities(Some(ModelCapabilities {
        tools: true,
        vision: false,
        output_verbosity: true,
        ..ModelCapabilities::default()
    }));
    assert_eq!(
        overridden.capabilities().names(),
        ["tools", "output_verbosity"]
    );

    let scripted = ModelMetadata::new(
        "scripted",
        "scripted",
        Protocol::Scripted,
        "offline://scripted",
        8192,
        0.8,
        4096,
    );
    assert_eq!(scripted.capabilities().names(), ["tools", "parallel_tools"]);
}

#[test]
fn disabled_models_are_listed_but_not_selectable() {
    let (_, disabled_provider) = route(
        "opencode",
        "gpt-5-chat",
        Protocol::OpenAiChat,
        "https://gateway.example/v1/chat/completions",
    );
    let disabled_metadata = ModelMetadata::new(
        "opencode",
        "gpt-5-chat",
        Protocol::OpenAiChat,
        "https://gateway.example/v1/chat/completions",
        1000,
        0.5,
        100,
    )
    .with_enabled(false);
    let router = ProviderRouter::new(
        vec![
            (disabled_metadata, disabled_provider),
            route(
                "opencode",
                "claude-native",
                Protocol::Anthropic,
                "https://gateway.example/v1/messages",
            ),
        ],
        "opencode",
        "gpt-5-chat",
    );

    assert!(router.get(Some("opencode"), Some("gpt-5-chat")).is_err());
    let (_, metadata) = router.get(Some("opencode"), None).unwrap();
    assert_eq!(metadata.model, "claude-native");
    let listed = router.list();
    assert!(
        !listed
            .iter()
            .find(|model| model.model == "gpt-5-chat")
            .unwrap()
            .enabled
    );
}

#[test]
fn structured_output_uses_native_schema_for_openai_protocols() {
    let schema = serde_json::json!({
        "type": "object",
        "properties": {"answer": {"type": "string"}},
        "required": ["answer"],
        "additionalProperties": false
    });
    let mut request = ChatRequest::new("model", vec![ChatMessage::user("hi")]);
    request.output_schema = Some(schema.clone());

    let chat = crate::openai::openai_body(&request);
    assert_eq!(chat["response_format"]["type"], "json_schema");
    assert_eq!(
        chat["response_format"]["json_schema"]["name"],
        "kl_output_schema"
    );
    assert_eq!(chat["response_format"]["json_schema"]["strict"], true);
    assert_eq!(chat["response_format"]["json_schema"]["schema"], schema);

    let responses = crate::responses::responses_body(&request);
    assert_eq!(responses["text"]["format"]["type"], "json_schema");
    assert_eq!(responses["text"]["format"]["name"], "kl_output_schema");
    assert_eq!(responses["text"]["format"]["strict"], true);
    assert_eq!(responses["text"]["format"]["schema"], schema);

    let error = AnthropicAdapter::new("https://example.test/messages", Some("key".to_owned()))
        .stream_chat(&request, &CancellationToken::new(), &mut |_| {})
        .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("structured output"));
}

#[test]
fn chat_bodies_include_reasoning_only_when_set() {
    let mut request = ChatRequest::new("model", vec![ChatMessage::user("hi")]);
    assert!(
        crate::openai::openai_body(&request)
            .get("reasoning_effort")
            .is_none()
    );
    assert!(
        crate::responses::responses_body(&request)
            .get("reasoning")
            .is_none()
    );

    request.reasoning_effort = Some("high".to_owned());
    assert_eq!(
        crate::openai::openai_body(&request)["reasoning_effort"],
        "high"
    );
    assert_eq!(
        crate::responses::responses_body(&request)["reasoning"]["effort"],
        "high"
    );

    request.reasoning_effort = Some("persistent".to_owned());
    assert_eq!(
        crate::openai::openai_body(&request)["reasoning_effort"],
        "disabled"
    );
    assert_eq!(
        crate::responses::responses_body(&request)["reasoning"]["effort"],
        "disabled"
    );
}

#[test]
fn prompt_cache_key_is_serialized_for_openai_and_rejected_by_anthropic() {
    let mut request = ChatRequest::new("model", vec![ChatMessage::user("hi")]);
    assert!(
        crate::openai::openai_body(&request)
            .get("prompt_cache_key")
            .is_none()
    );
    assert!(
        crate::responses::responses_body(&request)
            .get("prompt_cache_key")
            .is_none()
    );

    request.prompt_cache_key = Some("session-123".to_owned());
    assert_eq!(
        crate::openai::openai_body(&request)["prompt_cache_key"],
        "session-123"
    );
    assert_eq!(
        crate::responses::responses_body(&request)["prompt_cache_key"],
        "session-123"
    );

    let error = AnthropicAdapter::new("https://example.test/messages", Some("key".to_owned()))
        .stream_chat(&request, &CancellationToken::new(), &mut |_| {})
        .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("prompt cache"));
}

#[test]
fn prompt_cache_ttl_is_serialized_for_responses_and_rejected_elsewhere() {
    let mut request = ChatRequest::new("model", vec![ChatMessage::user("hi")]);
    assert!(
        crate::responses::responses_body(&request)
            .get("prompt_cache_options")
            .is_none()
    );

    request.prompt_cache_ttl = Some("12h".to_owned());
    assert_eq!(
        crate::responses::responses_body(&request)["prompt_cache_options"],
        serde_json::json!({"ttl": "12h"})
    );
    assert!(
        crate::openai::openai_body(&request)
            .get("prompt_cache_options")
            .is_none()
    );

    let error = OpenAiChatAdapter::new(
        "https://example.test/chat/completions",
        Some("key".to_owned()),
    )
    .stream_chat(&request, &CancellationToken::new(), &mut |_| {})
    .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("prompt cache TTL"));

    let error = AnthropicAdapter::new("https://example.test/messages", Some("key".to_owned()))
        .stream_chat(&request, &CancellationToken::new(), &mut |_| {})
        .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("prompt cache TTL"));
}

#[test]
fn reasoning_summary_and_verbosity_use_openai_wire_shapes() {
    let mut request = ChatRequest::new("model", vec![ChatMessage::user("hi")]);
    assert!(
        crate::responses::responses_body(&request)
            .get("reasoning")
            .is_none()
    );
    assert!(
        crate::responses::responses_body(&request)
            .get("text")
            .is_none()
    );
    assert!(
        crate::openai::openai_body(&request)
            .get("verbosity")
            .is_none()
    );

    request.reasoning_effort = Some("high".to_owned());
    request.reasoning_summary = Some("detailed".to_owned());
    request.output_verbosity = Some("low".to_owned());
    request.output_schema = Some(serde_json::json!({"type": "object"}));

    let responses = crate::responses::responses_body(&request);
    assert_eq!(responses["reasoning"]["effort"], "high");
    assert_eq!(responses["reasoning"]["summary"], "detailed");
    assert_eq!(responses["text"]["verbosity"], "low");
    assert_eq!(responses["text"]["format"]["type"], "json_schema");

    let chat = crate::openai::openai_body(&request);
    assert_eq!(chat["verbosity"], "low");
    assert!(chat.get("reasoning").is_none());

    let error = OpenAiChatAdapter::new(
        "https://example.test/chat/completions",
        Some("key".to_owned()),
    )
    .stream_chat(&request, &CancellationToken::new(), &mut |_| {})
    .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("reasoning summaries"));

    request.output_schema = None;
    let error = AnthropicAdapter::new("https://example.test/messages", Some("key".to_owned()))
        .stream_chat(&request, &CancellationToken::new(), &mut |_| {})
        .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("verbosity"));
}

#[test]
fn hosted_web_search_is_responses_only_and_uses_native_tool_shape() {
    let mut request = ChatRequest::new("model", vec![ChatMessage::user("search the web")]);
    assert!(
        crate::responses::responses_body(&request)
            .get("tools")
            .is_none()
    );

    request.web_search = true;
    let body = crate::responses::responses_body(&request);
    assert_eq!(
        body["tools"],
        serde_json::json!([{"type": "web_search", "external_web_access": true}])
    );

    let error = OpenAiChatAdapter::new(
        "https://example.test/chat/completions",
        Some("key".to_owned()),
    )
    .stream_chat(&request, &CancellationToken::new(), &mut |_| {})
    .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("hosted web search"));

    let error = AnthropicAdapter::new("https://example.test/messages", Some("key".to_owned()))
        .stream_chat(&request, &CancellationToken::new(), &mut |_| {})
        .unwrap_err();
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("hosted web search"));
}

#[test]
fn responses_stream_projects_hosted_web_search_items_and_keeps_answer_text() {
    let stream = concat!(
        r#"data: {"type":"response.output_item.added","output_index":0,"item":{"type":"web_search_call","id":"ws-1","status":"in_progress"}}"#,
        "\n\n",
        r#"data: {"type":"response.output_item.done","output_index":0,"item":{"type":"web_search_call","id":"ws-1","status":"completed","action":{"type":"search","query":"rust news"}}}"#,
        "\n\n",
        r#"data: {"type":"response.output_text.delta","delta":"Current news"}"#,
        "\n\n",
        r#"data: {"type":"response.completed","response":{"usage":{"input_tokens":3,"output_tokens":2}}}"#,
        "\n\n",
    );
    let mut searches = Vec::new();
    let outcome = OpenAiResponsesAdapter::new("https://example.test/responses", None)
        .parse_stream(
            Cursor::new(stream),
            &CancellationToken::new(),
            &mut |event| {
                if let ChatEvent::WebSearch {
                    call_id,
                    status,
                    query,
                } = event
                {
                    searches.push((call_id, status, query));
                }
            },
        )
        .unwrap();
    assert_eq!(outcome.text, "Current news");
    assert!(outcome.tool_calls.is_empty());
    assert_eq!(outcome.finish_reason, FinishReason::Stop);
    assert_eq!(
        searches,
        [
            ("ws-1".to_owned(), "in_progress".to_owned(), None),
            (
                "ws-1".to_owned(),
                "completed".to_owned(),
                Some("rust news".to_owned())
            ),
        ]
    );
}

#[test]
fn disabled_provider_has_no_routes_and_reports_a_config_error() {
    let router = ProviderRouter::new(
        vec![route(
            "opencode",
            "gpt-5-chat",
            Protocol::OpenAiChat,
            "https://gateway.example/v1/chat/completions",
        )],
        "opencode",
        "gpt-5-chat",
    );
    router.disable_provider("opencode");

    assert!(router.list().is_empty());
    let error = match router.get(Some("opencode"), Some("gpt-5-chat")) {
        Ok(_) => panic!("disabled provider route unexpectedly resolved"),
        Err(error) => error,
    };
    assert_eq!(error.kind, ProviderErrorKind::Config);
    assert!(error.message.contains("disabled"));
}

#[test]
fn protocol_names_are_stable() {
    assert_eq!(Protocol::OpenAiChat.as_str(), "openai-chat");
    assert_eq!(Protocol::Anthropic.as_str(), "anthropic");
    assert_eq!(Protocol::OpenAiResponses.as_str(), "openai-responses");
}
