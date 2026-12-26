//! KL wire protocol: JSON-RPC 2.0 envelopes, version handshake, stable error
//! codes, shared request/response payloads and core events.
//!
//! The protocol is deliberately small. `C#` and Rust both consume the same
//! fixtures in `schemas/protocol/v1/fixtures`, and the JSON Schema lives in
//! `schemas/protocol/v1`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub mod exec;

/// Protocol version implemented by this crate.
pub const PROTOCOL_VERSION: u32 = 1;
/// Oldest protocol version this build can still speak.
pub const MIN_PROTOCOL_VERSION: u32 = 1;
/// Canonical core process name.
pub const CORE_NAME: &str = "kl-core";
/// Core version compiled into the binary.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

fn current_protocol_version() -> u32 {
    PROTOCOL_VERSION
}

pub mod methods {
    pub const HANDSHAKE: &str = "kl.handshake";
    pub const PING: &str = "kl.ping";
    pub const DOCTOR: &str = "kl.doctor";
    pub const SERVER_INFO: &str = "server.info";
    pub const SHUTDOWN: &str = "kl.shutdown";
    pub const SESSION_CREATE: &str = "session.create";
    pub const SESSION_RESUME: &str = "session.resume";
    pub const SESSION_HISTORY: &str = "session.history";
    pub const SESSION_ITEM_LIST: &str = "session.item.list";
    pub const SESSION_ITEM_READ: &str = "session.item.read";
    pub const SESSION_SEARCH: &str = "session.search";
    pub const SESSION_LIST: &str = "session.list";
    pub const SESSION_REWIND: &str = "session.rewind";
    pub const SESSION_RENAME: &str = "session.rename";
    pub const SESSION_DELETE: &str = "session.delete";
    pub const SESSION_ARCHIVE: &str = "session.archive";
    pub const SESSION_PIN: &str = "session.pin";
    pub const SESSION_HIDE: &str = "session.hide";
    pub const SESSION_STOP: &str = "session.stop";
    pub const SESSION_CD: &str = "session.cd";
    pub const SESSION_ATTACHMENT_PUT: &str = "session.attachment.put";
    pub const SESSION_STATUS: &str = "session.status";
    pub const SESSION_CONTEXT: &str = "session.context";
    pub const SESSION_NEW_CONTEXT: &str = "session.new_context";
    pub const SESSION_COMPACT: &str = "session.compact";
    pub const SESSION_RECAP: &str = "session.recap";
    pub const SESSION_GOAL_GET: &str = "session.goal.get";
    pub const SESSION_GOAL_SET: &str = "session.goal.set";
    pub const SESSION_GOAL_CLEAR: &str = "session.goal.clear";
    pub const SESSION_SIDE_START: &str = "session.side.start";
    pub const SESSION_SIDE_LIST: &str = "session.side.list";
    pub const SESSION_SIDE_CLOSE: &str = "session.side.close";
    pub const SESSION_FORK: &str = "session.fork";
    pub const SESSION_ATTACH: &str = "session.attach";
    pub const SESSION_DETACH: &str = "session.detach";
    pub const SESSION_LEASE: &str = "session.lease";
    pub const TURN_START: &str = "turn.start";
    pub const TURN_CANCEL: &str = "turn.cancel";
    pub const TURN_STEER: &str = "turn.steer";
    pub const QUEUE_LIST: &str = "queue.list";
    pub const QUEUE_ENQUEUE: &str = "queue.enqueue";
    pub const QUEUE_REMOVE: &str = "queue.remove";
    pub const QUEUE_RUN_NEXT: &str = "queue.run_next";
    pub const APPROVAL_RESPOND: &str = "tool.approval.respond";
    pub const USER_INPUT_RESPOND: &str = "user.input.respond";
    pub const PERMISSIONS_REQUEST_RESPOND: &str = "permissions.request.respond";
    pub const PERMISSIONS_GET: &str = "permissions.get";
    pub const PERMISSIONS_SET: &str = "permissions.set";
    pub const PROVIDER_LIST: &str = "provider.list";
    pub const PROVIDER_UPSERT: &str = "provider.upsert";
    pub const PROVIDER_MODEL_UPSERT: &str = "provider.model.upsert";
    pub const PROVIDER_SET_API_KEY: &str = "provider.set_api_key";
    pub const PROVIDER_SET_ENABLED: &str = "provider.set_enabled";
    pub const PROVIDER_MODELS: &str = "provider.models";
    pub const PROVIDER_DELETE: &str = "provider.delete";
    pub const CONFIG_SET_DEFAULT_MODEL: &str = "config.set_default_model";
    pub const AUDIT_TAIL: &str = "audit.tail";
    pub const REVIEW_RUN: &str = "review.run";
    pub const CONFIG_GET: &str = "config.get";
    pub const WORKSPACE_INIT: &str = "workspace.init";
    pub const WORKSPACE_DIFF: &str = "workspace.diff";
    pub const WORKSPACE_WORKTREE: &str = "workspace.worktree";
    pub const WORKSPACE_TRUST: &str = "workspace.trust";
    pub const WORKSPACE_TRUST_GET: &str = "workspace.trust.get";
    pub const AGENT_CONFIG_GET: &str = "agent.config.get";
    pub const AGENT_CONFIG_SET: &str = "agent.config.set";
    pub const SKILL_LIST: &str = "skill.list";
    pub const SKILL_GET: &str = "skill.get";
    pub const SKILL_SET_ENABLED: &str = "skill.set_enabled";
    pub const HOOK_LIST: &str = "hook.list";
    pub const MCP_LIST: &str = "mcp.list";
    pub const MCP_INSPECT: &str = "mcp.inspect";
    pub const MCP_RELOAD: &str = "mcp.reload";
    pub const MCP_RESOURCE_READ: &str = "mcp.resource.read";
    pub const MCP_RESOURCE_SUBSCRIBE: &str = "mcp.resource.subscribe";
    pub const MCP_RESOURCE_UNSUBSCRIBE: &str = "mcp.resource.unsubscribe";
    pub const MCP_PROMPT_GET: &str = "mcp.prompt.get";
    pub const AGENT_LIST: &str = "agent.list";
    pub const SUBAGENT_SPAWN: &str = "subagent.spawn";
    pub const SUBAGENT_LIST: &str = "subagent.list";
    pub const SUBAGENT_GET: &str = "subagent.get";
    pub const SUBAGENT_MESSAGE: &str = "subagent.message";
    pub const SUBAGENT_WAIT: &str = "subagent.wait";
    pub const SUBAGENT_INTERRUPT: &str = "subagent.interrupt";
    pub const SUBAGENT_CLOSE: &str = "subagent.close";
    pub const SUBAGENT_RESUME: &str = "subagent.resume";
    pub const PLUGIN_LIST: &str = "plugin.list";
    pub const PLUGIN_INSTALL: &str = "plugin.install";
    pub const PLUGIN_RELOAD: &str = "plugin.reload";
    pub const PLUGIN_ENABLE: &str = "plugin.enable";
    pub const PLUGIN_DISABLE: &str = "plugin.disable";
    pub const MEMORY_LIST: &str = "memory.list";
    pub const MEMORY_READ: &str = "memory.read";
    pub const MEMORY_WRITE: &str = "memory.write";
    pub const MEMORY_DELETE: &str = "memory.delete";
    pub const PROMPT_HISTORY_SEARCH: &str = "prompt.history.search";
    pub const PROCESS_LIST: &str = "process.list";
    pub const PROCESS_SPAWN: &str = "process.spawn";
    pub const PROCESS_READ: &str = "process.read";
    pub const PROCESS_WRITE: &str = "process.write";
    pub const PROCESS_RESIZE: &str = "process.resize";
    pub const PROCESS_TERMINATE: &str = "process.terminate";
    pub const PROCESS_CLEAN: &str = "process.clean";
    pub const EVENT: &str = "event";
}

pub const PROCESS_EVENT_METHOD: &str = "process.event";
pub const MCP_EVENT_METHOD: &str = "mcp.event";

pub mod error_codes {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL_ERROR: i64 = -32603;

    pub const VERSION_MISMATCH: i64 = -32001;
    pub const NOT_INITIALIZED: i64 = -32002;
    pub const SESSION_NOT_FOUND: i64 = -32003;
    pub const TURN_IN_PROGRESS: i64 = -32004;
    pub const PROVIDER_UNAVAILABLE: i64 = -32005;
    pub const APPROVAL_NOT_FOUND: i64 = -32006;
    pub const POLICY_DENIED: i64 = -32007;
    pub const SESSION_BUSY: i64 = -32008;
    pub const LEASE_REQUIRED: i64 = -32009;
    pub const PLUGIN_ERROR: i64 = -32010;
    pub const PLUGIN_NOT_FOUND: i64 = -32011;
    pub const PLUGIN_PERMISSION: i64 = -32012;
    pub const UNAUTHORIZED: i64 = -32013;
}

/// JSON-RPC request identifier. Both integer and string ids are legal.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    Number(i64),
    String(String),
}

impl RequestId {
    pub fn as_value(&self) -> Value {
        match self {
            Self::Number(value) => json!(value),
            Self::String(value) => json!(value),
        }
    }
}

impl From<i64> for RequestId {
    fn from(value: i64) -> Self {
        Self::Number(value)
    }
}

impl From<&str> for RequestId {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IncomingMessage {
    pub jsonrpc: String,
    #[serde(default, rename = "kl_protocol")]
    pub kl_protocol: Option<u32>,
    #[serde(default)]
    pub id: Option<RequestId>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub params: Value,
}

impl IncomingMessage {
    pub fn is_request(&self) -> bool {
        self.method.is_some() && self.id.is_some()
    }
}

pub fn validate_envelope(message: &IncomingMessage) -> Result<(), RpcError> {
    if message.jsonrpc != "2.0" {
        return Err(RpcError {
            code: error_codes::INVALID_REQUEST,
            message: "jsonrpc must be \"2.0\"".to_owned(),
            data: None,
        });
    }
    if message.method.is_none() {
        return Err(RpcError {
            code: error_codes::INVALID_REQUEST,
            message: "missing method".to_owned(),
            data: None,
        });
    }
    if let Some(version) = message.kl_protocol {
        if version != PROTOCOL_VERSION {
            return Err(RpcError {
                code: error_codes::VERSION_MISMATCH,
                message: format!("unsupported wire protocol version: {version}"),
                data: None,
            });
        }
    }
    Ok(())
}

pub fn success(id: RequestId, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "kl_protocol": PROTOCOL_VERSION,
        "id": id,
        "result": result
    })
}

pub fn failure(id: Option<RequestId>, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "kl_protocol": PROTOCOL_VERSION,
        "id": id,
        "error": { "code": code, "message": message.into() }
    })
}

pub fn failure_with_data(
    id: Option<RequestId>,
    code: i64,
    message: impl Into<String>,
    data: Value,
) -> Value {
    json!({
        "jsonrpc": "2.0",
        "kl_protocol": PROTOCOL_VERSION,
        "id": id,
        "error": { "code": code, "message": message.into(), "data": data }
    })
}

pub fn notification(method: &str, params: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "kl_protocol": PROTOCOL_VERSION,
        "method": method,
        "params": params
    })
}

/// Pick the highest mutually supported protocol version.
pub fn negotiate(client_versions: &[u32]) -> Option<u32> {
    client_versions
        .iter()
        .copied()
        .filter(|version| (MIN_PROTOCOL_VERSION..=PROTOCOL_VERSION).contains(version))
        .max()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HandshakeParams {
    pub client_name: String,
    pub client_version: String,
    pub protocol_versions: Vec<u32>,
    #[serde(default)]
    pub features: Vec<String>,
    /// Shared secret required by a TCP server started with `--token`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HandshakeResult {
    pub server_name: String,
    pub server_version: String,
    pub protocol_version: u32,
    pub min_protocol_version: u32,
    pub features: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PingParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PingResult {
    pub pong: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
    pub server_time_unix_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DoctorCheck {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DoctorResult {
    pub ok: bool,
    pub core_version: String,
    pub protocol_version: u32,
    pub checks: Vec<DoctorCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderModelSummary {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub name: String,
    pub protocol: String,
    pub url: String,
    pub context_window: u32,
    pub compact_threshold: f32,
    pub max_output_tokens: u32,
    pub enabled: bool,
    #[serde(default = "default_reasoning_effort")]
    pub reasoning_effort: String,
    #[serde(default)]
    pub reasoning_efforts: Vec<ReasoningEffort>,
    /// End-to-end capabilities supported by this configured provider route.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    pub key_configured: bool,
    pub available: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderListResult {
    pub active_provider: String,
    pub active_model: String,
    pub models: Vec<ProviderModelSummary>,
    #[serde(default)]
    pub providers: Vec<ProviderProtocolSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderProtocolSummary {
    pub provider: String,
    pub protocols: ProviderProtocolUrls,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderDeleteParams {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderDeleteResult {
    pub provider: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderModelsParams {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderModelsResult {
    pub provider: String,
    pub protocol: String,
    pub url: String,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ProviderProtocolUrls {
    #[serde(
        rename = "openai-chat",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub openai_chat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anthropic: Option<String>,
    #[serde(
        rename = "openai-responses",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub openai_responses: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderModelInput {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub protocol: String,
    pub context_window: u32,
    pub compact_threshold: f32,
    pub max_output_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub reasoning_effort: ReasoningEffort,
    #[serde(default)]
    pub reasoning_efforts: Vec<ReasoningEffort>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderUpsertParams {
    pub id: String,
    #[serde(default)]
    pub protocols: ProviderProtocolUrls,
    pub models: Vec<ProviderModelInput>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderUpsertResult {
    pub provider: String,
    pub path: String,
    pub models: usize,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderModelUpsertParams {
    pub provider: String,
    pub model: ProviderModelInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderModelUpsertResult {
    pub provider: String,
    pub model: String,
    pub created: bool,
    pub path: String,
    pub models: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderSetApiKeyParams {
    pub id: String,
    pub key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderKeyResult {
    pub provider: String,
    pub key_configured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderSetEnabledParams {
    pub id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderEnabledResult {
    pub provider: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetDefaultModelParams {
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DefaultModelResult {
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalMode {
    #[default]
    Ask,
    Plan,
    #[serde(rename = "acceptEdits")]
    AcceptEdits,
    #[serde(rename = "dontAsk")]
    DontAsk,
    Auto,
    ReadOnly,
}

impl ApprovalMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Plan => "plan",
            Self::AcceptEdits => "acceptEdits",
            Self::DontAsk => "dontAsk",
            Self::Auto => "auto",
            Self::ReadOnly => "read-only",
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_reasoning_effort() -> String {
    "default".to_owned()
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    #[default]
    Default,
    None,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
    Ultra,
    Persistent,
}

impl ReasoningEffort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
            Self::Ultra => "ultra",
            Self::Persistent => "persistent",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "default" => Some(Self::Default),
            "none" => Some(Self::None),
            "minimal" => Some(Self::Minimal),
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "xhigh" => Some(Self::XHigh),
            "max" => Some(Self::Max),
            "ultra" => Some(Self::Ultra),
            "persistent" => Some(Self::Persistent),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutputVerbosity {
    #[default]
    Default,
    Concise,
    Detailed,
}

impl OutputVerbosity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Concise => "concise",
            Self::Detailed => "detailed",
        }
    }

    pub fn wire_value(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::Concise => Some("low"),
            Self::Detailed => Some("high"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningSummary {
    #[default]
    Auto,
    Off,
    Detailed,
}

impl ReasoningSummary {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Off => "off",
            Self::Detailed => "detailed",
        }
    }

    pub fn wire_value(self) -> Option<&'static str> {
        match self {
            Self::Auto => Some("auto"),
            Self::Off => None,
            Self::Detailed => Some("detailed"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PersonalStyle {
    #[default]
    Default,
    Friendly,
    Professional,
}

impl PersonalStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Friendly => "friendly",
            Self::Professional => "professional",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ToneLevel {
    #[default]
    Default,
    Low,
    High,
}

impl ToneLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Low => "low",
            Self::High => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EmojiUsage {
    #[default]
    Default,
    Less,
    More,
}

impl EmojiUsage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Less => "less",
            Self::More => "more",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VisualAnswers {
    #[default]
    Default,
    Off,
    On,
}

impl VisualAnswers {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Off => "off",
            Self::On => "on",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HeadingStyle {
    #[default]
    Default,
    Concise,
    Detailed,
}

impl HeadingStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Concise => "concise",
            Self::Detailed => "detailed",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionStatusParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SandboxCapabilitiesSummary {
    pub os_isolation: bool,
    pub filesystem_read_restriction: bool,
    pub filesystem_write_restriction: bool,
    pub child_process_containment: bool,
    pub network_isolation: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SandboxSummary {
    pub backend: String,
    pub strict: bool,
    pub capabilities: SandboxCapabilitiesSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionStatusResult {
    pub session_id: String,
    pub workspace: String,
    pub provider: String,
    pub model: String,
    pub context_window: u32,
    pub compact_threshold: f32,
    pub max_output_tokens: u32,
    pub turn_active: bool,
    #[serde(default)]
    pub context_used_tokens: u64,
    #[serde(default)]
    pub context_remaining_tokens: u64,
    #[serde(default)]
    pub effective_context_budget_tokens: u64,
    #[serde(default)]
    pub turn_state: String,
    #[serde(default)]
    pub reasoning_effort: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasoning_efforts: Vec<ReasoningEffort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollout_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<SessionGoal>,
    pub approval_mode: ApprovalMode,
    pub sandbox: SandboxSummary,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContextSourceKind {
    Instructions,
    Memory,
    Skills,
    Hook,
    McpResource,
    Personalization,
    OutputStyle,
    ReasoningSummary,
    CustomInstructions,
    PersistentMode,
}

impl ContextSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Instructions => "instructions",
            Self::Memory => "memory",
            Self::Skills => "skills",
            Self::Hook => "hook",
            Self::McpResource => "mcp_resource",
            Self::Personalization => "personalization",
            Self::OutputStyle => "output_style",
            Self::ReasoningSummary => "reasoning_summary",
            Self::CustomInstructions => "custom_instructions",
            Self::PersistentMode => "persistent_mode",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextSource {
    pub kind: ContextSourceKind,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub bytes: usize,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionContextParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionContextResult {
    pub session_id: String,
    pub workspace: String,
    pub provider: String,
    pub model: String,
    pub context_window: u32,
    pub compact_threshold: f32,
    pub max_output_tokens: u32,
    pub effective_context_budget_tokens: u64,
    pub context_used_tokens: u64,
    pub context_remaining_tokens: u64,
    pub window_messages: usize,
    pub history_messages: usize,
    pub context_start: usize,
    pub sources: Vec<ContextSource>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionNewContextParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionNewContextResult {
    pub session_id: String,
    pub window_messages_before: usize,
    pub window_messages_after: usize,
    pub preserved_messages: usize,
    pub context_start: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PermissionsResult {
    pub approval_mode: ApprovalMode,
    pub policy_summary: String,
    pub sandbox: SandboxSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PermissionsSetParams {
    pub approval_mode: ApprovalMode,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionCompactParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionCompactResult {
    pub omitted_messages: usize,
    pub estimated_tokens: u64,
    pub context_window: u32,
    pub compact_threshold: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionRecapParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionRecapResult {
    pub summary: String,
    pub messages: usize,
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatus {
    #[default]
    Active,
    Paused,
    Blocked,
    UsageLimited,
    BudgetLimited,
    Complete,
}

impl GoalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Blocked => "blocked",
            Self::UsageLimited => "usage_limited",
            Self::BudgetLimited => "budget_limited",
            Self::Complete => "complete",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "paused" => Some(Self::Paused),
            "blocked" => Some(Self::Blocked),
            "usage_limited" | "usage-limited" | "usage limited" => Some(Self::UsageLimited),
            "budget_limited" | "budget-limited" | "budget limited" => Some(Self::BudgetLimited),
            "complete" | "completed" | "done" => Some(Self::Complete),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionGoal {
    pub objective: String,
    pub status: GoalStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_budget: Option<u64>,
    #[serde(default)]
    pub tokens_used: u64,
    #[serde(default)]
    pub time_used_seconds: u64,
    pub created_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionGoalGetParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionGoalGetResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<SessionGoal>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionGoalSetParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<GoalStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_budget: Option<u64>,
    #[serde(default)]
    pub clear_token_budget: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionGoalSetResult {
    pub goal: SessionGoal,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionGoalClearParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionGoalClearResult {
    pub cleared: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProcessStatus {
    #[default]
    Running,
    Exited,
    Stopped,
    Lost,
}

impl ProcessStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Exited => "exited",
            Self::Stopped => "stopped",
            Self::Lost => "lost",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessInfo {
    pub id: String,
    pub session_id: String,
    pub command: String,
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub status: ProcessStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub pty: bool,
    pub started_at_unix_ms: u64,
    #[serde(default)]
    pub output_truncated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default)]
    pub include_finished: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessListResult {
    pub processes: Vec<ProcessInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessSpawnParams {
    pub session_id: String,
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessSpawnResult {
    pub process: ProcessInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessReadParams {
    pub process_id: String,
    #[serde(default)]
    pub cursor: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    #[serde(default)]
    pub tail: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessReadResult {
    pub process: ProcessInfo,
    pub output: String,
    pub next_cursor: u64,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessEventParams {
    pub session_id: String,
    pub process: ProcessInfo,
    #[serde(default)]
    pub start_cursor: u64,
    #[serde(default)]
    pub next_cursor: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output: String,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessEventNotification {
    pub jsonrpc: String,
    #[serde(default = "current_protocol_version")]
    pub kl_protocol: u32,
    pub method: String,
    pub params: ProcessEventParams,
}

impl ProcessEventNotification {
    pub fn new(params: ProcessEventParams) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            kl_protocol: PROTOCOL_VERSION,
            method: PROCESS_EVENT_METHOD.to_owned(),
            params,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessWriteParams {
    pub process_id: String,
    pub input: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessWriteResult {
    pub process: ProcessInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessResizeParams {
    pub process_id: String,
    pub rows: u16,
    pub cols: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessResizeResult {
    pub process: ProcessInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessTerminateParams {
    pub process_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessTerminateResult {
    pub process: ProcessInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessCleanParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessCleanResult {
    pub stopped: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceInitParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceInitResult {
    pub path: String,
    pub created: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceDiffParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceDiffResult {
    pub workspace: String,
    pub diff: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceTrustParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceTrustResult {
    pub workspace: String,
    pub project_root: String,
    pub trusted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceTrustGetParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectTrustState {
    Trusted,
    Unset,
    Untrusted,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceTrustGetResult {
    pub workspace: String,
    pub project_root: String,
    pub state: ProjectTrustState,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceWorktreeAction {
    List,
    Create,
    Remove,
}

impl WorkspaceWorktreeAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Create => "create",
            Self::Remove => "remove",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceWorktreeParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub action: WorkspaceWorktreeAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceWorktreeEntry {
    pub name: String,
    pub path: String,
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceWorktreeResult {
    pub workspace: String,
    pub action: WorkspaceWorktreeAction,
    pub summary: String,
    pub output: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worktrees: Vec<WorkspaceWorktreeEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentConfigResult {
    pub reasoning_effort: ReasoningEffort,
    #[serde(default)]
    pub web_search: bool,
    #[serde(default)]
    pub network_access: bool,
    #[serde(default)]
    pub output_verbosity: OutputVerbosity,
    #[serde(default)]
    pub reasoning_summary: ReasoningSummary,
    #[serde(default)]
    pub memory_enabled: bool,
    #[serde(default)]
    pub plugins_enabled: bool,
    #[serde(default)]
    pub custom_instructions: String,
    #[serde(default)]
    pub personal_style: PersonalStyle,
    #[serde(default)]
    pub warmth: ToneLevel,
    #[serde(default)]
    pub enthusiasm: ToneLevel,
    #[serde(default)]
    pub emoji_usage: EmojiUsage,
    #[serde(default)]
    pub visual_answers: VisualAnswers,
    #[serde(default)]
    pub heading_style: HeadingStyle,
    #[serde(default)]
    pub quick_answers: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AgentConfigSetParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_search: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_access: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_verbosity: Option<OutputVerbosity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_summary: Option<ReasoningSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugins_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_instructions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_style: Option<PersonalStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warmth: Option<ToneLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enthusiasm: Option<ToneLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji_usage: Option<EmojiUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual_answers: Option<VisualAnswers>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_style: Option<HeadingStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quick_answers: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PromptCacheKeyPolicy {
    #[default]
    SessionDerived,
    Omit,
    Custom(String),
}

impl PromptCacheKeyPolicy {
    pub fn resolve(&self, session_id: &str) -> Option<String> {
        match self {
            Self::SessionDerived => Some(session_id.to_owned()),
            Self::Omit => None,
            Self::Custom(key) => Some(key.clone()),
        }
    }

    pub fn is_session_derived(&self) -> bool {
        matches!(self, Self::SessionDerived)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionCreateParams {
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_key: Option<PromptCacheKeyPolicy>,
    #[serde(default)]
    pub ephemeral: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionForkParams {
    pub session_id: String,
    #[serde(default)]
    pub ephemeral: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKind {
    Image,
    Text,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachmentRef {
    pub attachment_id: String,
    pub kind: AttachmentKind,
    pub name: String,
    pub media_type: String,
    pub byte_len: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionAttachmentPutParams {
    pub session_id: String,
    pub name: String,
    pub media_type: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionAttachmentPutResult {
    pub attachment: AttachmentRef,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    #[default]
    Main,
    Subagent,
    Side,
}

impl SessionKind {
    pub fn is_main(&self) -> bool {
        *self == Self::Main
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Subagent => "subagent",
            Self::Side => "side",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionInfo {
    pub session_id: String,
    pub workspace: String,
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: usize,
    #[serde(default = "default_session_turn_state")]
    pub turn_state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
    #[serde(default)]
    pub reasoning_effort: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "SessionKind::is_main")]
    pub kind: SessionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionSideStartParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
    #[serde(default)]
    pub reuse: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionSideStartResult {
    pub side: SessionInfo,
    pub reused: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionSideListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionSideListResult {
    pub sides: Vec<SessionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionSideCloseParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionSideCloseResult {
    pub parent_session_id: String,
    pub closed: bool,
}

fn default_session_turn_state() -> String {
    "idle".to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionResumeParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionArchiveParams {
    pub session_id: String,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionArchiveResult {
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionPinParams {
    pub session_id: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionPinResult {
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionHideParams {
    pub session_id: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionHideResult {
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionStopParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionStopResult {
    pub session_id: String,
    pub stopped: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionCdParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionCdResult {
    pub session_id: String,
    pub workspace: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionRenameParams {
    pub session_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionHistoryParams {
    pub session_id: String,
    #[serde(default = "default_history_limit")]
    pub limit: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_seq: Option<u64>,
}

fn default_history_limit() -> usize {
    20
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionHistoryToolSummary {
    pub name: String,
    pub ok: bool,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionHistoryEntry {
    pub role: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<SessionHistoryToolSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<AttachmentRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionHistoryResult {
    pub session_id: String,
    pub messages: Vec<SessionHistoryEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_before_seq: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionItemListParams {
    pub session_id: String,
    #[serde(default = "default_session_item_limit")]
    pub limit: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

fn default_session_item_limit() -> usize {
    50
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionItemStatus {
    #[default]
    InProgress,
    Completed,
    Failed,
    Declined,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionItem {
    pub item_id: String,
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    pub status: SessionItemStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    pub revision: u64,
    pub payload: exec::TurnItemDetails,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionItemListResult {
    pub session_id: String,
    pub items: Vec<SessionItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionItemReadParams {
    pub session_id: String,
    pub item_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionItemReadResult {
    pub item: SessionItem,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionSearchParams {
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionSearchMatch {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub workspace: String,
    pub role: String,
    pub message_index: usize,
    pub snippet: String,
    /// UTF-8 byte offset of the match within `snippet`.
    pub match_start: usize,
    pub match_end: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionSearchResult {
    pub matches: Vec<SessionSearchMatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionSort {
    #[default]
    Updated,
    Created,
    Title,
    Messages,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<SessionSort>,
    #[serde(default)]
    pub include_hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionListResult {
    pub sessions: Vec<SessionInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionRewindParams {
    pub session_id: String,
    pub from_seq: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionRewindResult {
    pub session_id: String,
    pub from_seq: u64,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<AttachmentRef>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PromptHistorySearchParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PromptHistoryEntry {
    pub session_id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PromptHistorySearchResult {
    pub entries: Vec<PromptHistoryEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionDeleteParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionDeleteResult {
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillListParams {
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub workspace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillListResult {
    pub skills: Vec<SkillInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillGetParams {
    pub session_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillGetResult {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillSetEnabledParams {
    pub session_id: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillSetEnabledResult {
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct HookListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HookInfo {
    pub event: String,
    pub index: usize,
    pub command: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct HookListResult {
    pub hooks: Vec<HookInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpListResult {
    pub tools: Vec<McpToolInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpServerInfo {
    pub name: String,
    pub enabled: bool,
    pub connected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub capabilities: Vec<String>,
    pub tool_count: usize,
    pub resource_count: usize,
    pub template_count: usize,
    pub prompt_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceInfo {
    pub server: String,
    pub uri: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceTemplateInfo {
    pub server: String,
    pub uri_template: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpPromptArgumentInfo {
    pub name: String,
    pub description: String,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpPromptInfo {
    pub server: String,
    pub name: String,
    pub description: String,
    pub arguments: Vec<McpPromptArgumentInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpInspectResult {
    pub servers: Vec<McpServerInfo>,
    pub tools: Vec<McpToolInfo>,
    pub resources: Vec<McpResourceInfo>,
    pub templates: Vec<McpResourceTemplateInfo>,
    pub prompts: Vec<McpPromptInfo>,
    #[serde(default)]
    pub subscriptions: Vec<McpResourceSubscriptionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceSubscriptionInfo {
    pub server: String,
    pub uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceSubscribeParams {
    pub server: String,
    pub uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceSubscribeResult {
    pub server: String,
    pub uri: String,
    pub subscribed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceUnsubscribeParams {
    pub server: String,
    pub uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceUnsubscribeResult {
    pub server: String,
    pub uri: String,
    pub subscribed: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum McpEventKind {
    ResourceUpdated,
    ResourcesListChanged,
    ToolsListChanged,
    PromptsListChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpEventParams {
    pub server: String,
    pub kind: McpEventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpEventNotification {
    pub jsonrpc: String,
    #[serde(default = "current_protocol_version")]
    pub kl_protocol: u32,
    pub method: String,
    pub params: McpEventParams,
}

impl McpEventNotification {
    pub fn new(params: McpEventParams) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            kl_protocol: PROTOCOL_VERSION,
            method: MCP_EVENT_METHOD.to_owned(),
            params,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceReadParams {
    pub server: String,
    pub uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceContentInfo {
    pub uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blob: Option<String>,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpResourceReadResult {
    pub server: String,
    pub uri: String,
    pub contents: Vec<McpResourceContentInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpPromptGetParams {
    pub server: String,
    pub name: String,
    #[serde(default)]
    pub arguments: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpPromptMessage {
    pub role: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpPromptGetResult {
    pub server: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub messages: Vec<McpPromptMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Tool access ceiling: `full`, `read-only` or `verify-only`.
    pub policy: String,
    /// `builtin` for the built-in presets, otherwise the source file name.
    pub source: String,
    pub built_in: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentListResult {
    pub agents: Vec<AgentInfo>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SubagentStatus {
    Ready,
    Working,
    WaitingApproval,
    WaitingInput,
    Completed,
    Cancelled,
    Failed,
    Closed,
}

impl SubagentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Working => "working",
            Self::WaitingApproval => "waiting_approval",
            Self::WaitingInput => "waiting_input",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::Closed => "closed",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SubagentActivityKind {
    Started,
    Interacted,
    Interrupted,
    Completed,
}

impl SubagentActivityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Interacted => "interacted",
            Self::Interrupted => "interrupted",
            Self::Completed => "completed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentActivity {
    pub event_id: String,
    pub agent_session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
    pub kind: SubagentActivityKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub occurred_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentInfo {
    pub session_id: String,
    pub parent_session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
    pub status: SubagentStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_turn_id: Option<String>,
    pub message_count: usize,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentSpawnParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentSpawnResult {
    pub subagent: SubagentInfo,
    pub turn_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
    #[serde(default)]
    pub include_closed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentListResult {
    pub subagents: Vec<SubagentInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentGetParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentGetResult {
    pub subagent: SubagentInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentMessageParams {
    pub session_id: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentMessageResult {
    pub subagent: SubagentInfo,
    pub turn_id: String,
    pub steered: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentWaitParams {
    pub session_id: String,
    #[serde(default)]
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentWaitResult {
    pub subagent: SubagentInfo,
    pub done: bool,
    pub timed_out: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentInterruptParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentInterruptResult {
    pub subagent: SubagentInfo,
    pub interrupted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentCloseParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentCloseResult {
    pub subagent: SubagentInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentResumeParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentResumeResult {
    pub subagent: SubagentInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueuedTurn {
    pub id: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueListParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueListResult {
    pub queue: Vec<QueuedTurn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueEnqueueParams {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueEnqueueResult {
    pub queued: QueuedTurn,
    pub queue: Vec<QueuedTurn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueRemoveParams {
    pub session_id: String,
    pub queue_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueRemoveResult {
    pub removed: bool,
    pub queue: Vec<QueuedTurn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueRunNextParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueueRunNextResult {
    pub started: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<TurnStartResult>,
    pub queue: Vec<QueuedTurn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TurnSteerParams {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_id: Option<String>,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TurnSteerResult {
    pub turn_id: String,
    pub steered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<QueuedTurn>,
    pub queue: Vec<QueuedTurn>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StructuredOutputMode {
    Native,
    Prompt,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum PromptCacheTtl {
    #[serde(rename = "30m")]
    ThirtyMinutes,
    #[serde(rename = "12h")]
    TwelveHours,
}

impl PromptCacheTtl {
    pub fn wire_value(self) -> &'static str {
        match self {
            Self::ThirtyMinutes => "30m",
            Self::TwelveHours => "12h",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnStartParams {
    pub session_id: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Rewinds the conversation to this live `user.message` seq before the turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rewind_from_seq: Option<u64>,
    /// Overrides the model's reasoning effort for this turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<String>,
    /// Optional JSON Schema for the final assistant response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,
    /// Optional minimum lifetime for new OpenAI Responses prompt cache entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_ttl: Option<PromptCacheTtl>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnStartResult {
    pub turn_id: String,
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_output_mode: Option<StructuredOutputMode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnCancelParams {
    pub session_id: String,
    pub turn_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnCancelResult {
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ApprovalRespondParams {
    pub session_id: String,
    pub approval_id: String,
    pub decision: ApprovalDecision,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Allow,
    AllowSession,
    AllowPrefix,
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ApprovalRespondResult {
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserQuestion {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub header: String,
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<QuestionOption>,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default)]
    pub allow_other: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UserInputAction {
    Submit,
    Cancel,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum UserInputAnswer {
    Text(String),
    Boolean(bool),
    Selected(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserInputRespondParams {
    pub session_id: String,
    pub request_id: String,
    pub action: UserInputAction,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub answers: BTreeMap<String, UserInputAnswer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserInputRespondResult {
    pub accepted: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PermissionGrantScope {
    #[default]
    Turn,
    Session,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NetworkPermissions {
    #[serde(default)]
    pub enabled: Option<bool>,
}

impl NetworkPermissions {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FileSystemAccessMode {
    Read,
    Write,
    #[serde(alias = "none")]
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileSystemSpecialPath {
    InheritedMetadata {
        source: String,
    },
    Root,
    Minimal,
    #[serde(alias = "current_working_directory")]
    ProjectRoots {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subpath: Option<String>,
    },
    Tmpdir,
    SlashTmp,
    Unknown {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subpath: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileSystemPath {
    Path { path: String },
    GlobPattern { pattern: String },
    Special { value: FileSystemSpecialPath },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileSystemSandboxEntryMissingPathBehavior {
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FileSystemSandboxEntry {
    pub path: FileSystemPath,
    pub access: FileSystemAccessMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_path_behavior: Option<FileSystemSandboxEntryMissingPathBehavior>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileSystemPermissions {
    pub entries: Vec<FileSystemSandboxEntry>,
    pub glob_scan_max_depth: Option<usize>,
}

impl FileSystemPermissions {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Serialize for FileSystemPermissions {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let legacy = self.glob_scan_max_depth.is_none()
            && self.entries.iter().all(|entry| {
                matches!(entry.path, FileSystemPath::Path { .. })
                    && entry.access != FileSystemAccessMode::Deny
            });
        if legacy {
            let mut object = serde_json::Map::new();
            for (access, name) in [
                (FileSystemAccessMode::Read, "read"),
                (FileSystemAccessMode::Write, "write"),
            ] {
                let paths = self
                    .entries
                    .iter()
                    .filter(|entry| entry.access == access)
                    .map(|entry| match &entry.path {
                        FileSystemPath::Path { path } => Value::String(path.clone()),
                        _ => Value::Null,
                    })
                    .collect::<Vec<_>>();
                if !paths.is_empty() {
                    object.insert(name.to_owned(), Value::Array(paths));
                }
            }
            return object.serialize(serializer);
        }
        #[derive(Serialize)]
        struct Canonical<'a> {
            entries: &'a [FileSystemSandboxEntry],
            #[serde(skip_serializing_if = "Option::is_none")]
            glob_scan_max_depth: Option<usize>,
        }
        Canonical {
            entries: &self.entries,
            glob_scan_max_depth: self.glob_scan_max_depth,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for FileSystemPermissions {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        let object = value
            .as_object()
            .ok_or_else(|| serde::de::Error::custom("file_system must be an object"))?;
        let canonical =
            object.contains_key("entries") || object.contains_key("glob_scan_max_depth");
        let allowed: &[&str] = if canonical {
            &["entries", "glob_scan_max_depth"]
        } else {
            &["read", "write"]
        };
        if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
            return Err(serde::de::Error::custom(format!("unknown field `{key}`")));
        }
        if canonical {
            let entries = match object.get("entries") {
                Some(value) => {
                    serde_json::from_value(value.clone()).map_err(serde::de::Error::custom)?
                }
                None => Vec::new(),
            };
            let glob_scan_max_depth = object
                .get("glob_scan_max_depth")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(serde::de::Error::custom)?;
            return Ok(Self {
                entries,
                glob_scan_max_depth,
            });
        }
        let mut entries = Vec::new();
        for (name, access) in [
            ("read", FileSystemAccessMode::Read),
            ("write", FileSystemAccessMode::Write),
        ] {
            let Some(value) = object.get(name) else {
                continue;
            };
            if value.is_null() {
                continue;
            }
            let paths: Vec<String> =
                serde_json::from_value(value.clone()).map_err(serde::de::Error::custom)?;
            entries.extend(paths.into_iter().map(|path| FileSystemSandboxEntry {
                path: FileSystemPath::Path { path },
                access,
                missing_path_behavior: None,
            }));
        }
        Ok(Self {
            entries,
            glob_scan_max_depth: None,
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RequestPermissionProfile {
    #[serde(default)]
    pub network: Option<NetworkPermissions>,
    #[serde(default)]
    pub file_system: Option<FileSystemPermissions>,
}

impl RequestPermissionProfile {
    pub fn is_empty(&self) -> bool {
        self.network
            .as_ref()
            .is_none_or(NetworkPermissions::is_empty)
            && self
                .file_system
                .as_ref()
                .is_none_or(FileSystemPermissions::is_empty)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionsRequestRespondParams {
    pub session_id: String,
    pub request_id: String,
    pub permissions: RequestPermissionProfile,
    #[serde(default)]
    pub scope: PermissionGrantScope,
    #[serde(default)]
    pub strict_auto_review: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionsRequestRespondResult {
    pub accepted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RequestPermissionsResponse {
    pub permissions: RequestPermissionProfile,
    #[serde(default)]
    pub scope: PermissionGrantScope,
    #[serde(default)]
    pub strict_auto_review: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PluginInstallParams {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PluginIdParams {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PluginListResult {
    pub plugins: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditTailParams {
    #[serde(default = "default_audit_limit")]
    pub limit: usize,
}

fn default_audit_limit() -> usize {
    20
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditTailResult {
    pub records: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReviewRunParams {
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default)]
    pub strict: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    #[serde(default)]
    pub full_files: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReviewFinding {
    pub rule: String,
    pub source: String,
    pub file: String,
    pub line: u32,
    pub severity: String,
    pub confidence: f32,
    pub evidence: String,
    pub recommendation: String,
    pub introduced: bool,
    pub low_confidence: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReviewResult {
    pub mode: String,
    pub summary: String,
    pub changed_files: usize,
    pub findings: Vec<ReviewFinding>,
}

/// Events emitted by the core and persisted to the session event log.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "data")]
pub enum CoreEvent {
    #[serde(rename = "session.created")]
    SessionCreated { session_id: String },
    #[serde(rename = "user.message")]
    UserMessage {
        turn_id: String,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<AttachmentRef>,
    },
    /// Marks a rewind: events in `[from_seq, this seq)` are no longer live.
    #[serde(rename = "conversation.rewound")]
    ConversationRewound { from_seq: u64 },
    #[serde(rename = "turn.started")]
    TurnStarted { turn_id: String },
    #[serde(rename = "turn.delta")]
    TurnDelta { turn_id: String, text: String },
    #[serde(rename = "turn.reasoning")]
    TurnReasoning { turn_id: String, text: String },
    #[serde(rename = "plan.delta")]
    PlanDelta { turn_id: String, delta: String },
    #[serde(rename = "hook.prompt")]
    HookPrompt {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        fragments: Vec<exec::HookPromptFragment>,
    },
    #[serde(rename = "web_search")]
    WebSearch {
        turn_id: String,
        call_id: String,
        status: crate::exec::WebSearchStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
    },
    #[serde(rename = "plan.updated")]
    PlanUpdated {
        turn_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
        plan: Vec<exec::PlanItemArg>,
    },
    #[serde(rename = "tool.started")]
    ToolStarted {
        turn_id: String,
        call_id: String,
        name: String,
        args: Value,
    },
    #[serde(rename = "tool.output")]
    ToolOutput {
        turn_id: String,
        call_id: String,
        stream: String,
        chunk: String,
    },
    #[serde(rename = "tool.approval.requested")]
    ToolApprovalRequested {
        turn_id: String,
        call_id: String,
        approval_id: String,
        name: String,
        action: String,
        resource: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        resources: Vec<String>,
        args: Value,
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposed_execpolicy_amendment: Option<Vec<String>>,
    },
    #[serde(rename = "tool.approval.resolved")]
    ToolApprovalResolved {
        turn_id: String,
        call_id: String,
        approval_id: String,
        decision: ApprovalDecision,
    },
    #[serde(rename = "user.input.requested")]
    UserInputRequested {
        turn_id: String,
        call_id: String,
        request_id: String,
        source: String,
        title: String,
        questions: Vec<UserQuestion>,
    },
    #[serde(rename = "user.input.resolved")]
    UserInputResolved {
        turn_id: String,
        call_id: String,
        request_id: String,
        action: UserInputAction,
    },
    #[serde(rename = "permissions.requested")]
    PermissionsRequested {
        turn_id: String,
        call_id: String,
        request_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        environment_id: Option<String>,
        started_at_ms: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        permissions: RequestPermissionProfile,
        cwd: String,
    },
    #[serde(rename = "permissions.resolved")]
    PermissionsResolved {
        turn_id: String,
        call_id: String,
        request_id: String,
        permissions: RequestPermissionProfile,
        scope: PermissionGrantScope,
    },
    #[serde(rename = "tool.completed")]
    ToolCompleted {
        turn_id: String,
        call_id: String,
        name: String,
        ok: bool,
        summary: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diff: Option<String>,
    },
    #[serde(rename = "sandbox.violation")]
    SandboxViolation {
        turn_id: String,
        call_id: String,
        kind: String,
        resource: String,
        message: String,
    },
    #[serde(rename = "audit.recorded")]
    AuditRecorded {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        record_id: String,
    },
    #[serde(rename = "context.compacted")]
    ContextCompacted {
        trigger: String,
        omitted_messages: usize,
        estimated_tokens: u64,
        summary_used: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
    },
    #[serde(rename = "context.sources")]
    ContextSources {
        turn_id: String,
        sources: Vec<ContextSource>,
        used_tokens: u64,
        remaining_tokens: u64,
    },
    #[serde(rename = "context.window_reset")]
    ContextWindowReset {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        window_messages_before: usize,
        window_messages_after: usize,
        preserved_messages: usize,
        context_start: usize,
    },
    #[serde(rename = "goal.updated")]
    GoalUpdated {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        goal: Option<SessionGoal>,
    },
    #[serde(rename = "subagent.activity")]
    SubagentActivity(SubagentActivity),
    #[serde(rename = "turn.completed")]
    TurnCompleted {
        turn_id: String,
        status: String,
        text: String,
        #[serde(default)]
        input_tokens: u64,
        #[serde(default)]
        output_tokens: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cost_usd: Option<f64>,
    },
    #[serde(rename = "turn.failed")]
    TurnFailed { turn_id: String, message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EventParams {
    pub session_id: String,
    pub seq: u64,
    pub event: CoreEvent,
    /// Derived Codex-style `item.*` lifecycle events. Older clients ignore the
    /// additive field and keep consuming `event`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<exec::ItemEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EventNotification {
    pub jsonrpc: String,
    #[serde(default = "current_protocol_version")]
    pub kl_protocol: u32,
    pub method: String,
    pub params: EventParams,
}

impl EventNotification {
    pub fn new(session_id: impl Into<String>, seq: u64, event: CoreEvent) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            kl_protocol: PROTOCOL_VERSION,
            method: methods::EVENT.to_owned(),
            params: EventParams {
                session_id: session_id.into(),
                seq,
                event,
                items: Vec::new(),
            },
        }
    }
}

/// Identity and transport metadata of a running core.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ServerInfoResult {
    pub server_name: String,
    pub server_version: String,
    pub protocol_version: u32,
    pub transport: String,
    pub endpoint: String,
    pub pid: u32,
    pub started_at_unix_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionAttachParams {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_seq: Option<u64>,
}

/// Replayed events reuse the notification payload so a client can replay
/// them through the same handler it uses for live `event` notifications.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionAttachResult {
    pub session_id: String,
    pub replay: Vec<EventParams>,
    pub last_seq: u64,
    pub lease_held: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionDetachParams {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionDetachResult {
    pub session_id: String,
    pub detached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionLeaseParams {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionLeaseResult {
    pub session_id: String,
    pub expires_at_unix_ms: i64,
}

/// A single Markdown memory entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryEntryInfo {
    pub name: String,
    pub scope: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryListParams {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryListResult {
    pub entries: Vec<MemoryEntryInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryReadParams {
    pub session_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryReadResult {
    pub name: String,
    pub scope: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryWriteParams {
    pub session_id: String,
    pub name: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryWriteResult {
    pub name: String,
    pub scope: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryDeleteParams {
    pub session_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryDeleteResult {
    pub name: String,
    pub scope: String,
    pub deleted: bool,
}

#[cfg(test)]
mod tests;
