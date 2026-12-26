//! Provider-neutral chat request/response types, per-model routing and the
//! three native protocol adapters. The agent never branches on provider names
//! or wire protocols.

mod anthropic;
mod catalog;
mod openai;
mod responses;
mod scripted;

pub use anthropic::AnthropicAdapter;
pub use catalog::{ModelCatalogEntry, lookup as lookup_model};
pub use openai::OpenAiChatAdapter;
pub use responses::OpenAiResponsesAdapter;
pub use scripted::ScriptedProvider;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct CancellationToken {
    flag: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_arc(flag: Arc<AtomicBool>) -> Self {
        Self { flag }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Protocol {
    #[serde(rename = "openai-chat")]
    OpenAiChat,
    #[serde(rename = "anthropic")]
    Anthropic,
    #[serde(rename = "openai-responses")]
    OpenAiResponses,
    #[serde(rename = "scripted")]
    Scripted,
    #[serde(rename = "plugin")]
    Plugin,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAiChat => "openai-chat",
            Self::Anthropic => "anthropic",
            Self::OpenAiResponses => "openai-responses",
            Self::Scripted => "scripted",
            Self::Plugin => "plugin",
        }
    }

    pub fn is_native(self) -> bool {
        matches!(
            self,
            Self::OpenAiChat | Self::Anthropic | Self::OpenAiResponses
        )
    }
}

pub(crate) fn wire_reasoning_effort(effort: &str) -> &str {
    if effort.eq_ignore_ascii_case("persistent") {
        "disabled"
    } else {
        effort
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelCapabilities {
    pub tools: bool,
    pub parallel_tools: bool,
    pub vision: bool,
    pub image_detail_original: bool,
    pub prompt_cache: bool,
    pub structured_output: bool,
    pub reasoning_effort: bool,
    pub reasoning_summary: bool,
    pub output_verbosity: bool,
    pub audio: bool,
    pub realtime: bool,
    pub code_mode: bool,
    pub search_tool: bool,
}

impl ModelCapabilities {
    /// Capabilities provided by the native protocol adapters before model catalog
    /// metadata or an explicit model override narrows them.
    pub fn from_protocol(protocol: Protocol) -> Self {
        let native = matches!(
            protocol,
            Protocol::OpenAiChat | Protocol::Anthropic | Protocol::OpenAiResponses
        );
        let tools = native || matches!(protocol, Protocol::Scripted | Protocol::Plugin);
        Self {
            tools,
            parallel_tools: tools,
            vision: native,
            structured_output: matches!(protocol, Protocol::OpenAiChat | Protocol::OpenAiResponses),
            reasoning_effort: matches!(protocol, Protocol::OpenAiChat | Protocol::OpenAiResponses),
            reasoning_summary: matches!(protocol, Protocol::OpenAiResponses),
            output_verbosity: matches!(protocol, Protocol::OpenAiChat | Protocol::OpenAiResponses),
            search_tool: matches!(protocol, Protocol::OpenAiResponses),
            ..Self::default()
        }
    }

    pub fn names(&self) -> Vec<String> {
        let entries = [
            (self.tools, "tools"),
            (self.parallel_tools, "parallel_tools"),
            (self.vision, "vision"),
            (self.image_detail_original, "image_detail_original"),
            (self.prompt_cache, "prompt_cache"),
            (self.structured_output, "structured_output"),
            (self.reasoning_effort, "reasoning_effort"),
            (self.reasoning_summary, "reasoning_summary"),
            (self.output_verbosity, "output_verbosity"),
            (self.audio, "audio"),
            (self.realtime, "realtime"),
            (self.code_mode, "code_mode"),
            (self.search_tool, "search_tool"),
        ];
        entries
            .into_iter()
            .filter(|(enabled, _)| *enabled)
            .map(|(_, name)| name.to_owned())
            .collect()
    }

    fn normalized(mut self) -> Self {
        if !self.tools {
            self.parallel_tools = false;
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelMetadata {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub name: String,
    pub protocol: Protocol,
    pub url: String,
    pub context_window: u32,
    pub compact_threshold: f32,
    pub max_output_tokens: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasoning_efforts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<ModelCatalogEntry>,
    #[serde(
        default,
        rename = "capabilities",
        skip_serializing_if = "Option::is_none"
    )]
    pub capability_override: Option<ModelCapabilities>,
}

impl ModelMetadata {
    pub fn new(
        provider: impl Into<String>,
        model: impl Into<String>,
        protocol: Protocol,
        url: impl Into<String>,
        context_window: u32,
        compact_threshold: f32,
        max_output_tokens: u32,
    ) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
            name: String::new(),
            protocol,
            url: url.into(),
            context_window,
            compact_threshold,
            max_output_tokens,
            enabled: true,
            reasoning_effort: None,
            reasoning_efforts: Vec::new(),
            catalog: None,
            capability_override: None,
        }
    }

    pub fn with_name(mut self, name: String) -> Self {
        self.name = name;
        self
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn with_reasoning_effort(mut self, reasoning_effort: Option<String>) -> Self {
        self.reasoning_effort = reasoning_effort;
        self
    }

    pub fn with_reasoning_efforts(mut self, reasoning_efforts: Vec<String>) -> Self {
        self.reasoning_efforts = reasoning_efforts;
        self
    }

    pub fn with_catalog(mut self, catalog: Option<ModelCatalogEntry>) -> Self {
        self.catalog = catalog;
        self
    }

    pub fn with_capabilities(mut self, capabilities: Option<ModelCapabilities>) -> Self {
        self.capability_override = capabilities;
        self
    }

    pub fn capabilities(&self) -> ModelCapabilities {
        if let Some(capabilities) = self.capability_override {
            return capabilities.normalized();
        }
        let mut capabilities = ModelCapabilities::from_protocol(self.protocol);
        if let Some(catalog) = self.catalog {
            capabilities.tools &= catalog.supports_tools;
            capabilities.vision &= catalog.supports_vision;
            capabilities.prompt_cache = catalog.supports_cache;
            capabilities.reasoning_summary &= catalog.supports_reasoning_summary;
            capabilities.output_verbosity &= catalog.supports_verbosity;
        }
        capabilities.normalized()
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageAttachment {
    pub attachment_id: String,
    pub name: String,
    pub media_type: String,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageData {
    pub media_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ContentPart {
    #[serde(rename = "text")]
    Text(String),
    #[serde(rename = "image")]
    Image(ImageAttachment),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// Raw JSON string emitted by the model.
    pub arguments: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    #[serde(default)]
    pub content: Vec<ContentPart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    /// Internal model context such as goal continuation prompts. It stays in
    /// model history but is omitted from user-visible transcript projection.
    #[serde(default, skip_serializing_if = "is_false")]
    pub internal: bool,
}

impl ChatMessage {
    pub fn system(text: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: vec![ContentPart::Text(text.into())],
            tool_call_id: None,
            tool_calls: Vec::new(),
            internal: false,
        }
    }

    pub fn user(text: impl Into<String>) -> Self {
        Self::user_with_content(vec![ContentPart::Text(text.into())])
    }

    pub fn internal_user(text: impl Into<String>) -> Self {
        let mut message = Self::user(text);
        message.internal = true;
        message
    }

    pub fn user_with_content(content: Vec<ContentPart>) -> Self {
        Self {
            role: Role::User,
            content,
            tool_call_id: None,
            tool_calls: Vec::new(),
            internal: false,
        }
    }

    pub fn assistant(text: impl Into<String>, tool_calls: Vec<ToolCall>) -> Self {
        Self::assistant_with_text(text, tool_calls)
    }

    pub fn assistant_with_text(text: impl Into<String>, tool_calls: Vec<ToolCall>) -> Self {
        let text = text.into();
        Self {
            role: Role::Assistant,
            content: if text.is_empty() {
                Vec::new()
            } else {
                vec![ContentPart::Text(text)]
            },
            tool_call_id: None,
            tool_calls,
            internal: false,
        }
    }

    pub fn tool(call_id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            role: Role::Tool,
            content: vec![ContentPart::Text(text.into())],
            tool_call_id: Some(call_id.into()),
            tool_calls: Vec::new(),
            internal: false,
        }
    }

    pub fn tool_with_images(
        call_id: impl Into<String>,
        text: impl Into<String>,
        images: Vec<ImageAttachment>,
    ) -> Self {
        let mut content = vec![ContentPart::Text(text.into())];
        content.extend(images.into_iter().map(ContentPart::Image));
        Self {
            role: Role::Tool,
            content,
            tool_call_id: Some(call_id.into()),
            tool_calls: Vec::new(),
            internal: false,
        }
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        if !text.is_empty() {
            self.content = vec![ContentPart::Text(text)];
        }
        self
    }

    pub fn text(&self) -> String {
        self.content
            .iter()
            .map(|part| match part {
                ContentPart::Text(text) => text.as_str(),
                ContentPart::Image(_) => "",
            })
            .collect::<Vec<_>>()
            .join("")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolDefinition>,
    pub max_tokens: u32,
    pub temperature: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_verbosity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_ttl: Option<String>,
    #[serde(default)]
    pub web_search: bool,
    #[serde(skip)]
    pub images: BTreeMap<String, ImageData>,
}

impl ChatRequest {
    pub fn new(model: impl Into<String>, messages: Vec<ChatMessage>) -> Self {
        Self {
            model: model.into(),
            system: String::new(),
            messages,
            tools: Vec::new(),
            max_tokens: 4096,
            temperature: 0.2,
            reasoning_effort: None,
            output_schema: None,
            reasoning_summary: None,
            output_verbosity: None,
            prompt_cache_key: None,
            prompt_cache_ttl: None,
            web_search: false,
            images: BTreeMap::new(),
        }
    }

    pub fn set_image(
        &mut self,
        attachment_id: impl Into<String>,
        media_type: impl Into<String>,
        bytes: Vec<u8>,
    ) {
        self.images.insert(
            attachment_id.into(),
            ImageData {
                media_type: media_type.into(),
                bytes,
            },
        );
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    ToolCalls,
    Length,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ChatEvent {
    #[serde(rename = "text_delta")]
    TextDelta(String),
    #[serde(rename = "reasoning_delta")]
    ReasoningDelta(String),
    #[serde(rename = "web_search")]
    WebSearch {
        call_id: String,
        status: String,
        query: Option<String>,
    },
    #[serde(rename = "tool_call_delta")]
    ToolCallDelta {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments: Option<String>,
    },
    #[serde(rename = "usage")]
    Usage(Usage),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatOutcome {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: FinishReason,
    pub usage: Usage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub context_window: Option<u32>,
    pub max_output: Option<u32>,
}

impl ModelInfo {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            context_window: None,
            max_output: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderErrorKind {
    Config,
    Auth,
    RateLimit,
    Timeout,
    Transport,
    InvalidResponse,
    Server,
    Cancelled,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{kind:?}: {message}")]
pub struct ProviderError {
    pub kind: ProviderErrorKind,
    pub message: String,
    pub status: Option<u16>,
    pub retryable: bool,
}

impl ProviderError {
    pub fn new(kind: ProviderErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            status: None,
            retryable: matches!(
                kind,
                ProviderErrorKind::RateLimit
                    | ProviderErrorKind::Timeout
                    | ProviderErrorKind::Transport
                    | ProviderErrorKind::Server
            ),
        }
    }

    pub fn config(message: impl Into<String>) -> Self {
        Self::new(ProviderErrorKind::Config, message)
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ProviderErrorKind::InvalidResponse, message)
    }

    pub fn cancelled() -> Self {
        Self::new(ProviderErrorKind::Cancelled, "provider stream cancelled")
    }
}

pub trait ProtocolAdapter: Send + Sync {
    fn protocol(&self) -> Protocol;
    fn available(&self) -> (bool, String) {
        (true, "configured".to_owned())
    }
    fn stream_chat(
        &self,
        request: &ChatRequest,
        cancel: &CancellationToken,
        on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError>;
}

/// A provider bound to one configured model and one native protocol adapter.
pub struct BoundProvider {
    metadata: ModelMetadata,
    adapter: Arc<dyn ProtocolAdapter>,
}

impl BoundProvider {
    pub fn new(metadata: ModelMetadata, adapter: Arc<dyn ProtocolAdapter>) -> Self {
        Self { metadata, adapter }
    }

    pub fn metadata(&self) -> &ModelMetadata {
        &self.metadata
    }
}

impl Provider for BoundProvider {
    fn id(&self) -> &str {
        &self.metadata.provider
    }

    fn kind(&self) -> &str {
        self.metadata.protocol.as_str()
    }

    fn models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo {
            id: self.metadata.model.clone(),
            context_window: Some(self.metadata.context_window),
            max_output: Some(self.metadata.max_output_tokens),
        }]
    }

    fn available(&self) -> (bool, String) {
        self.adapter.available()
    }

    fn stream_chat(
        &self,
        request: &ChatRequest,
        cancel: &CancellationToken,
        on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError> {
        self.adapter.stream_chat(request, cancel, on_event)
    }
}

pub trait Provider: Send + Sync {
    fn id(&self) -> &str;
    fn kind(&self) -> &str;
    fn models(&self) -> Vec<ModelInfo>;
    fn available(&self) -> (bool, String) {
        (true, "configured".to_owned())
    }
    fn begin_turn(&self) {}
    fn stream_chat(
        &self,
        request: &ChatRequest,
        cancel: &CancellationToken,
        on_event: &mut dyn FnMut(ChatEvent),
    ) -> Result<ChatOutcome, ProviderError>;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderModelInfo {
    pub provider: String,
    pub model: String,
    pub name: String,
    pub protocol: Protocol,
    pub url: String,
    pub context_window: u32,
    pub compact_threshold: f32,
    pub max_output_tokens: u32,
    pub enabled: bool,
    pub reasoning_effort: Option<String>,
    pub reasoning_efforts: Vec<String>,
    pub capabilities: Vec<String>,
    pub key_configured: bool,
    pub available: bool,
    pub detail: String,
}

struct RouteEntry {
    metadata: ModelMetadata,
    provider: Arc<dyn Provider>,
}

#[derive(Clone)]
pub struct ProviderRouter {
    routes: Arc<RwLock<Vec<RouteEntry>>>,
    disabled: Arc<RwLock<HashSet<String>>>,
    default_provider: String,
    default_model: String,
}

impl ProviderRouter {
    pub fn new(
        routes: Vec<(ModelMetadata, Arc<dyn Provider>)>,
        default_provider: impl Into<String>,
        default_model: impl Into<String>,
    ) -> Self {
        let router = Self {
            routes: Arc::new(RwLock::new(Vec::new())),
            disabled: Arc::new(RwLock::new(HashSet::new())),
            default_provider: default_provider.into(),
            default_model: default_model.into(),
        };
        for (metadata, provider) in routes {
            router.register(metadata, provider);
        }
        router
    }

    pub fn default_provider(&self) -> &str {
        &self.default_provider
    }

    pub fn default_model(&self) -> &str {
        &self.default_model
    }

    pub fn register(&self, metadata: ModelMetadata, provider: Arc<dyn Provider>) {
        let mut routes = self
            .routes
            .write()
            .unwrap_or_else(|error| error.into_inner());
        routes.retain(|route| {
            !(route.metadata.provider == metadata.provider
                && route.metadata.model == metadata.model)
        });
        routes.push(RouteEntry { metadata, provider });
        routes.sort_by(|left, right| {
            left.metadata
                .provider
                .cmp(&right.metadata.provider)
                .then_with(|| left.metadata.model.cmp(&right.metadata.model))
        });
    }

    pub fn remove_provider(&self, provider_id: &str) -> bool {
        let mut routes = self
            .routes
            .write()
            .unwrap_or_else(|error| error.into_inner());
        let before = routes.len();
        routes.retain(|route| route.metadata.provider != provider_id);
        routes.len() != before
    }

    pub fn disable_provider(&self, provider_id: &str) {
        self.remove_provider(provider_id);
        self.disabled
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .insert(provider_id.to_owned());
    }

    pub fn enable_provider(&self, provider_id: &str) {
        self.disabled
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .remove(provider_id);
    }

    pub fn get(
        &self,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> Result<(Arc<dyn Provider>, ModelMetadata), ProviderError> {
        let provider_id = provider
            .filter(|id| !id.is_empty())
            .unwrap_or(&self.default_provider);
        if provider_id.is_empty() {
            return Err(ProviderError::config(
                "no provider selected; set [agent].provider or pass --provider",
            ));
        }
        if self
            .disabled
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .contains(provider_id)
        {
            return Err(ProviderError::config(format!(
                "provider `{provider_id}` is disabled in config.toml"
            )));
        }

        let routes = self
            .routes
            .read()
            .unwrap_or_else(|error| error.into_inner());
        let provider_routes: Vec<&RouteEntry> = routes
            .iter()
            .filter(|route| route.metadata.provider == provider_id)
            .collect();
        if provider_routes.is_empty() {
            return Err(ProviderError::config(format!(
                "unknown provider `{provider_id}`"
            )));
        }

        let enabled_routes: Vec<&RouteEntry> = provider_routes
            .iter()
            .copied()
            .filter(|route| route.metadata.enabled)
            .collect();
        if enabled_routes.is_empty() {
            return Err(ProviderError::config(format!(
                "provider `{provider_id}` has no enabled models"
            )));
        }

        let requested_model = model
            .filter(|model| !model.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                (provider_id == self.default_provider
                    && !self.default_model.is_empty()
                    && enabled_routes
                        .iter()
                        .any(|route| route.metadata.model == self.default_model))
                .then(|| self.default_model.clone())
            })
            .or_else(|| {
                enabled_routes
                    .first()
                    .map(|route| route.metadata.model.clone())
            })
            .unwrap_or_default();

        if let Some(route) = provider_routes
            .iter()
            .find(|route| route.metadata.model == requested_model)
        {
            if !route.metadata.enabled {
                return Err(ProviderError::config(format!(
                    "model `{requested_model}` is disabled for provider `{provider_id}`"
                )));
            }
            return Ok((route.provider.clone(), route.metadata.clone()));
        }

        let available = enabled_routes
            .iter()
            .map(|route| route.metadata.model.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Err(ProviderError::config(format!(
            "unknown model `{requested_model}` for provider `{provider_id}`; available models: {available}"
        )))
    }

    pub fn list(&self) -> Vec<ProviderModelInfo> {
        self.routes
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .map(|route| {
                let (available, detail) = route.provider.available();
                ProviderModelInfo {
                    provider: route.metadata.provider.clone(),
                    model: route.metadata.model.clone(),
                    name: route.metadata.name.clone(),
                    protocol: route.metadata.protocol,
                    url: route.metadata.url.clone(),
                    context_window: route.metadata.context_window,
                    compact_threshold: route.metadata.compact_threshold,
                    max_output_tokens: route.metadata.max_output_tokens,
                    enabled: route.metadata.enabled,
                    reasoning_effort: route.metadata.reasoning_effort.clone(),
                    reasoning_efforts: route.metadata.reasoning_efforts.clone(),
                    capabilities: route.metadata.capabilities().names(),
                    key_configured: available,
                    available,
                    detail,
                }
            })
            .collect()
    }

    pub fn mark_disabled(&self, provider_id: &str) {
        self.disabled
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .insert(provider_id.to_owned());
    }
}

/// Parse a Server-Sent Events stream and pass each `data:` payload to the
/// callback. Multi-line data fields are joined with `\n` per the SSE spec.
pub fn read_sse<R: BufRead>(
    mut reader: R,
    cancel: &CancellationToken,
    on_data: &mut dyn FnMut(&str) -> Result<(), ProviderError>,
) -> Result<(), ProviderError> {
    let started = Instant::now();
    let mut line = String::new();
    let mut data = String::new();
    loop {
        if cancel.is_cancelled() {
            return Err(ProviderError::cancelled());
        }
        if started.elapsed() > Duration::from_secs(300) {
            return Err(ProviderError::new(
                ProviderErrorKind::Timeout,
                "provider stream idle timeout",
            ));
        }
        line.clear();
        let read = match reader.read_line(&mut line) {
            Ok(read) => read,
            Err(error) if is_timeout_error(&error) => {
                if cancel.is_cancelled() {
                    return Err(ProviderError::cancelled());
                }
                continue;
            }
            Err(error) => {
                return Err(ProviderError::new(
                    ProviderErrorKind::Transport,
                    error.to_string(),
                ));
            }
        };
        if read == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if !data.is_empty() {
                on_data(&data)?;
                data.clear();
            }
            continue;
        }
        if trimmed.starts_with(':') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("data:") {
            let value = rest.strip_prefix(' ').unwrap_or(rest);
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value);
        }
    }
    if cancel.is_cancelled() {
        return Err(ProviderError::cancelled());
    }
    if !data.is_empty() {
        on_data(&data)?;
    }
    Ok(())
}

/// Fetches an OpenAI-compatible model list from `url`.
pub fn fetch_model_ids(
    url: &str,
    api_key: Option<&str>,
    protocol: Protocol,
) -> Result<Vec<String>, ProviderError> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(10))
        .timeout_write(Duration::from_secs(10))
        .build();
    let mut request = agent.get(url).set("accept", "application/json");
    if let Some(key) = api_key.filter(|key| !key.trim().is_empty()) {
        request = if protocol == Protocol::Anthropic {
            request
                .set("x-api-key", key)
                .set("anthropic-version", "2023-06-01")
        } else {
            request.set("authorization", &format!("Bearer {key}"))
        };
    }

    let response = match request.call() {
        Ok(response) => response,
        Err(ureq::Error::Status(status, response)) => {
            let text = response.into_string().unwrap_or_default();
            return Err(normalize_http_error(status, &text));
        }
        Err(ureq::Error::Transport(error)) => {
            let message = error.to_string();
            let kind = if message.to_ascii_lowercase().contains("timed out") {
                ProviderErrorKind::Timeout
            } else {
                ProviderErrorKind::Transport
            };
            return Err(ProviderError::new(kind, message));
        }
    };

    let value: Value = serde_json::from_reader(response.into_reader())
        .map_err(|error| ProviderError::invalid(format!("bad model list JSON: {error}")))?;
    Ok(parse_model_ids(&value))
}

/// Reads IDs from OpenAI (`data`) and common gateway (`models`) response shapes.
pub fn parse_model_ids(value: &Value) -> Vec<String> {
    let array = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.get("models").and_then(Value::as_array))
        .or_else(|| value.as_array());
    let Some(array) = array else {
        return Vec::new();
    };

    let mut models = Vec::new();
    for item in array {
        let id = item
            .as_str()
            .or_else(|| item.get("id").and_then(Value::as_str))
            .or_else(|| item.get("name").and_then(Value::as_str))
            .unwrap_or_default()
            .trim();
        if !id.is_empty() {
            models.push(id.to_owned());
        }
    }

    let mut seen = HashSet::new();
    models.retain(|id| seen.insert(id.to_ascii_lowercase()));
    models
}

pub(crate) fn http_post_stream(
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
) -> Result<Box<dyn Read + Send + Sync>, ProviderError> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_millis(500))
        .timeout_write(Duration::from_secs(60))
        .build();
    let mut request = agent
        .post(url)
        .set("content-type", "application/json")
        .set("accept", "text/event-stream");
    for (name, value) in headers {
        request = request.set(name, value);
    }
    let payload = serde_json::to_string(body).map_err(|error| {
        ProviderError::invalid(format!("cannot encode provider request: {error}"))
    })?;
    match request.send_string(&payload) {
        Ok(response) => Ok(response.into_reader()),
        Err(ureq::Error::Status(status, response)) => {
            let text = response.into_string().unwrap_or_default();
            Err(normalize_http_error(status, &text))
        }
        Err(ureq::Error::Transport(error)) => {
            let message = error.to_string();
            let kind = if message.to_lowercase().contains("timed out")
                || message.to_lowercase().contains("timeout")
            {
                ProviderErrorKind::Timeout
            } else {
                ProviderErrorKind::Transport
            };
            Err(ProviderError::new(kind, message))
        }
    }
}

fn is_timeout_error(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    ) || error.to_string().to_ascii_lowercase().contains("timed out")
}
fn normalize_http_error(status: u16, body: &str) -> ProviderError {
    let kind = match status {
        401 | 403 => ProviderErrorKind::Auth,
        429 => ProviderErrorKind::RateLimit,
        500..=599 => ProviderErrorKind::Server,
        _ => ProviderErrorKind::InvalidResponse,
    };
    let mut error = ProviderError::new(kind, format!("HTTP {status}: {body}"));
    error.status = Some(status);
    error
}

#[cfg(test)]
mod tests;
