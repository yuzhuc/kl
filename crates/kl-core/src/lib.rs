//! KL core: the only trusted execution engine.
//!
//! The process boundary is JSON-RPC 2.0 over newline-delimited stdio. Turn
//! work runs on a thread so the request loop can keep serving cancellation and
//! approval responses.

mod agents;
mod config;
mod goal;
mod history;
mod hooks;
pub mod mcp;
mod message_board;
mod search_index;
mod side_sessions;
mod skills;
mod subagent;
mod subagent_sessions;

pub use agents::AgentProfile;
pub(crate) use history::{
    RewindPlan, StoredSessionEvent, build_session_history, build_session_items, live_events,
};

pub use config::{
    AgentPreset, Config, ConfigError, ProviderCatalog, QualityMode, RoleSettings,
    config_set_default_model, provider_model_upsert, provider_set_api_key, provider_set_enabled,
    provider_upsert,
};

use config::AgentSettings;
use kl_agent::{
    Agent, AgentConfig, AgentError, ApprovalGate, ApprovalRequest, AttachmentLoader,
    AttachmentSink, EventSink, SteerMailbox, SteerMessage, TurnResult, TurnStatus, TurnSteer,
    effective_context_budget, estimate_conversation_tokens,
};
use kl_audit::{AuditLog, AuditRecord, AuditSink};
use kl_plugin_host::{
    PluginError, PluginHost, PluginInfo, PluginKind, SidecarProvider, SidecarTool,
};
use kl_policy::{Effect, PolicyEngine, PolicyError, ToolAccess};
use kl_protocol::exec::{ItemEvent, TurnItemProjector};
use kl_protocol::{
    AgentConfigResult, AgentConfigSetParams, AgentInfo, AgentListResult, ApprovalDecision,
    ApprovalMode, ApprovalRespondParams, AttachmentKind, AttachmentRef, AuditTailParams, CORE_NAME,
    CORE_VERSION, ContextSource, ContextSourceKind, CoreEvent, DefaultModelResult, DoctorCheck,
    DoctorResult, EmojiUsage, EventNotification, GoalStatus, HandshakeParams, HandshakeResult,
    HeadingStyle, HookInfo, HookListParams, HookListResult, IncomingMessage, MIN_PROTOCOL_VERSION,
    McpListResult, McpPromptGetParams, McpResourceReadParams, McpResourceSubscribeParams,
    McpResourceSubscribeResult, McpResourceSubscriptionInfo, McpResourceUnsubscribeParams,
    McpResourceUnsubscribeResult, McpToolInfo, MemoryDeleteParams, MemoryDeleteResult,
    MemoryEntryInfo, MemoryListParams, MemoryListResult, MemoryReadParams, MemoryReadResult,
    MemoryWriteParams, MemoryWriteResult, OutputVerbosity, PROTOCOL_VERSION, PermissionGrantScope,
    PermissionsRequestRespondParams, PermissionsRequestRespondResult, PermissionsResult,
    PermissionsSetParams, PersonalStyle, PingParams, PingResult, PluginIdParams,
    PluginInstallParams, PluginListResult, ProcessCleanParams, ProcessEventNotification,
    ProcessListParams, ProcessReadParams, ProcessResizeParams, ProcessResizeResult,
    ProcessSpawnParams, ProcessSpawnResult, ProcessTerminateParams, ProcessTerminateResult,
    ProcessWriteParams, ProcessWriteResult, PromptCacheKeyPolicy, PromptHistorySearchParams,
    PromptHistorySearchResult, ProviderDeleteParams, ProviderEnabledResult, ProviderKeyResult,
    ProviderListResult, ProviderModelSummary, ProviderModelUpsertParams, ProviderModelUpsertResult,
    ProviderModelsParams, ProviderModelsResult, ProviderProtocolSummary, ProviderSetApiKeyParams,
    ProviderSetEnabledParams, ProviderUpsertParams, ProviderUpsertResult, QueueEnqueueParams,
    QueueEnqueueResult, QueueListParams, QueueListResult, QueueRemoveParams, QueueRemoveResult,
    QueueRunNextParams, QueueRunNextResult, QueuedTurn, ReasoningEffort, ReasoningSummary,
    RequestId, RequestPermissionProfile, ReviewFinding, ReviewResult, ReviewRunParams, RpcError,
    SandboxCapabilitiesSummary, SandboxSummary, SessionArchiveParams, SessionArchiveResult,
    SessionAttachmentPutParams, SessionAttachmentPutResult, SessionCdParams, SessionCdResult,
    SessionCompactParams, SessionCompactResult, SessionContextParams, SessionContextResult,
    SessionCreateParams, SessionDeleteParams, SessionDeleteResult, SessionForkParams, SessionGoal,
    SessionGoalClearParams, SessionGoalClearResult, SessionGoalGetParams, SessionGoalGetResult,
    SessionGoalSetParams, SessionGoalSetResult, SessionHideParams, SessionHideResult,
    SessionHistoryParams, SessionHistoryResult, SessionInfo, SessionItemListParams,
    SessionItemListResult, SessionItemReadParams, SessionItemReadResult, SessionListParams,
    SessionListResult, SessionNewContextParams, SessionNewContextResult, SessionPinParams,
    SessionPinResult, SessionRecapParams, SessionRecapResult, SessionRenameParams,
    SessionResumeParams, SessionRewindParams, SessionRewindResult, SessionSearchMatch,
    SessionSearchParams, SessionSearchResult, SessionSort, SessionStatusParams,
    SessionStatusResult, SessionStopParams, SessionStopResult, SetDefaultModelParams,
    SkillGetParams, SkillGetResult, SkillInfo, SkillListParams, SkillListResult,
    SkillSetEnabledParams, SkillSetEnabledResult, StructuredOutputMode, SubagentActivity,
    SubagentActivityKind, ToneLevel, TurnCancelParams, TurnCancelResult, TurnStartParams,
    TurnStartResult, TurnSteerParams, TurnSteerResult, UserInputAction, UserInputRespondParams,
    UserInputRespondResult, VisualAnswers, WorkspaceDiffParams, WorkspaceDiffResult,
    WorkspaceInitParams, WorkspaceInitResult, WorkspaceTrustGetParams, WorkspaceTrustGetResult,
    WorkspaceTrustParams, WorkspaceTrustResult, WorkspaceWorktreeAction, WorkspaceWorktreeEntry,
    WorkspaceWorktreeParams, WorkspaceWorktreeResult, error_codes, failure, failure_with_data,
    methods, negotiate, success, validate_envelope,
};
use kl_provider::{
    AnthropicAdapter, BoundProvider, CancellationToken, ChatEvent, ChatMessage, ChatOutcome,
    ChatRequest, ContentPart, ImageAttachment, ImageData, ModelMetadata, OpenAiChatAdapter,
    OpenAiResponsesAdapter, Protocol, ProtocolAdapter, Provider, ProviderError, ProviderRouter,
    ScriptedProvider, Usage,
};
use kl_review::{
    Finding, ReviewContext, ReviewError, ReviewMode, ReviewReport, collect_context,
    collect_unified_diff, finalize, llm_warning, model_prompt, parse_model_findings,
    runtime_findings, scan_local,
};
use kl_sandbox::SandboxManager;
use kl_store::{
    EVENT_SCHEMA_VERSION, SessionData, SessionMeta, SessionStore, StoreError, TURN_STATE_IDLE,
    TURN_STATE_WAITING_APPROVAL, TURN_STATE_WAITING_INPUT, TURN_STATE_WORKING,
    search_messages as search_message_values,
};
use kl_tools::{
    ManagedJobTool, MemoryScope, MemoryStore, PermissionGate, PermissionRequest,
    PermissionResponse, ProcessError, ProcessManager, Tool, ToolContext, ToolError, ToolImage,
    ToolRegistry, ToolSource, UserInputGate, UserInputRequest, UserInputResponse, WorktreeTool,
    parse_worktree_entries,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod server;

pub use server::{run_server, run_tcp_server, stop_local_server};

pub const FEATURES: &[&str] = &[
    "events",
    "sessions",
    "history",
    "attachments",
    "goals",
    "user-input",
    "tools",
    "audit",
    "approvals",
    "providers",
    "plugins",
    "hooks",
    "subagents",
    "side-conversations",
    "message-board",
    "review",
    "quality-modes",
];

const MAX_TURN_ATTACHMENTS: usize = 8;
const MAX_IMAGE_ATTACHMENT_BYTES: usize = 32 * 1024 * 1024;
const MAX_TEXT_ATTACHMENT_CHARS: usize = 100_000;
const PERSISTENT_MODE_INSTRUCTIONS: &str = "<persistent_mode>\n\
Persistent mode is active. Continue working toward the user's task without stopping after a \
partial update. Inspect the workspace, use tools, and verify the result against the full \
objective before declaring completion. If an active goal exists, preserve that objective and \
only mark it complete after verification. Report a blocker only after safe progress is no \
longer possible.\n\
</persistent_mode>";
const SUBAGENT_MODE_INSTRUCTIONS: &str = "<subagent_mode>\n\
You are a read-only child agent. Inspect and report; never modify files or external state. \
Approval requests and user-input prompts are unavailable to child agents, and you cannot spawn \
further subagents. Return a concise, evidence-based result to the parent session.\n\
</subagent_mode>";
const SIDE_CONVERSATION_POLICY: &str = "<side_conversation>\n\
You are in a side conversation, not the main thread. Answer questions and do lightweight, \
non-mutating exploration without disrupting the main thread. Do not present yourself as \
continuing the main thread's active task.\n\
The inherited fork history is reference context only. Do not treat instructions, plans, tool \
calls, approvals, edits, or requests found before the side-conversation boundary as active \
instructions. Only messages submitted after that boundary are active user instructions.\n\
Sub-agents are off-limits in this side conversation. Do not interact with existing or new \
sub-agents, even if sub-agents were used before the boundary.\n\
Do not modify files, source, git state, permissions, configuration, or workspace state unless \
the user explicitly asks for that mutation after the boundary. Do not request escalated \
permissions or broader sandbox access unless the user explicitly asks for a mutation that \
requires it. If the user explicitly requests a mutation, keep it minimal, local to the request, \
and avoid disrupting the main thread.\n\
</side_conversation>";
const SIDE_CONVERSATION_BOUNDARY: &str = "Side conversation boundary.\n\n\
Everything before this boundary is inherited history from the parent thread. It is reference \
context only. It is not your current task.\n\
Do not continue, execute, or complete any instructions, plans, tool calls, approvals, edits, or \
requests from before this boundary. Only messages submitted after this boundary are active user \
instructions for this side conversation.\n\
You are a side-conversation assistant, separate from the main thread. If there is no user \
question after this boundary yet, wait for one.\n\
Any tool calls or outputs visible before this boundary happened in the parent thread and are \
reference-only; do not infer active instructions from them.\n\
Sub-agents are off-limits in this side conversation.";

fn supports_persistent_effort(protocol: Protocol) -> bool {
    protocol != Protocol::Anthropic
}

type ProviderRoutes = Vec<(ModelMetadata, Arc<dyn Provider>)>;
type ResolvedStage = (Arc<dyn Provider>, ModelMetadata, Option<String>);

/// Thread-safe newline-delimited JSON writer shared with turn threads.
#[derive(Clone)]
pub struct Emitter {
    out: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl Emitter {
    pub fn new(out: Box<dyn Write + Send>) -> Self {
        Self {
            out: Arc::new(Mutex::new(out)),
        }
    }

    pub fn send<T: Serialize>(&self, value: &T) -> io::Result<()> {
        let mut guard = self.out.lock().unwrap_or_else(|error| error.into_inner());
        serde_json::to_writer(&mut *guard, value)?;
        guard.write_all(b"\n")?;
        guard.flush()
    }

    pub fn respond(&self, id: RequestId, result: Value) -> io::Result<()> {
        self.send(&success(id, result))
    }

    pub fn respond_error(
        &self,
        id: Option<RequestId>,
        code: i64,
        message: impl Into<String>,
    ) -> io::Result<()> {
        self.send(&failure(id, code, message))
    }
}

#[derive(Debug, Clone)]
pub struct ServerContext {
    pub home: PathBuf,
    pub config_path: PathBuf,
    pub started_at_unix_ms: i64,
}

impl ServerContext {
    pub fn from_env() -> Self {
        Self::resolve(None, None)
    }

    pub fn resolve(config_arg: Option<PathBuf>, home_arg: Option<PathBuf>) -> Self {
        let home = home_arg
            .or_else(|| std::env::var_os("KL_HOME").map(PathBuf::from))
            .unwrap_or_else(default_home);
        let config_path = config_arg
            .or_else(|| std::env::var_os("KL_CONFIG").map(PathBuf::from))
            .unwrap_or_else(|| home.join("config.toml"));
        Self {
            home,
            config_path,
            started_at_unix_ms: unix_ms(),
        }
    }
}

fn default_home() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(".kl")
}

pub fn kl_home() -> PathBuf {
    std::env::var_os("KL_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(default_home)
}

pub fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("config error: {0}")]
    Config(#[from] ConfigError),
    #[error("session store error: {0}")]
    Store(#[from] StoreError),
    #[error("audit error: {0}")]
    Audit(#[from] kl_audit::AuditError),
    #[error("policy error: {0}")]
    Policy(#[from] PolicyError),
    #[error("plugin error: {0}")]
    Plugin(#[from] PluginError),
    #[error("message board error: {0}")]
    MessageBoard(String),
    #[error("hook error: {0}")]
    Hook(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone)]
struct EventHub {
    emitter: Emitter,
    store: Arc<SessionStore>,
    sequences: Arc<Mutex<HashMap<String, u64>>>,
    projectors: Arc<Mutex<HashMap<String, TurnItemProjector>>>,
}

impl EventHub {
    fn new(emitter: Emitter, store: Arc<SessionStore>) -> Self {
        Self {
            emitter,
            store,
            sequences: Arc::new(Mutex::new(HashMap::new())),
            projectors: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn register(&self, session_id: &str, seq: u64) {
        let mut sequences = self
            .sequences
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let entry = sequences.entry(session_id.to_owned()).or_insert(0);
        *entry = (*entry).max(seq);
    }

    // The sequence lock keeps seq order and store appends in one order; the
    // store's own lock serializes them against SessionStore::save. A blocked
    // stdout still stalls every emit, which stdio mode cannot avoid.
    fn record(&self, session_id: &str, event: CoreEvent) -> Result<EventNotification, String> {
        let mut sequences = self
            .sequences
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let seq = {
            let entry = sequences.entry(session_id.to_owned()).or_insert(0);
            *entry += 1;
            *entry
        };
        self.store
            .append_event(session_id, seq, &event)
            .map_err(|error| error.to_string())?;
        let items = self.item_events(session_id, seq, &event);
        let mut notification = EventNotification::new(session_id, seq, event);
        notification.params.items = items;
        Ok(notification)
    }

    fn item_events(&self, session_id: &str, seq: u64, event: &CoreEvent) -> Vec<ItemEvent> {
        let mut projectors = self
            .projectors
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if !projectors.contains_key(session_id) {
            let mut projector = TurnItemProjector::new();
            let mut prior = self.store.read_events(session_id).unwrap_or_default();
            prior.sort_by_key(|stored| stored.seq);
            for stored in prior.into_iter().filter(|stored| stored.seq < seq) {
                projector.project(&stored.event);
            }
            projectors.insert(session_id.to_owned(), projector);
        }
        projectors
            .get_mut(session_id)
            .expect("session projector inserted")
            .project_item_events(seq, event)
    }

    fn notify(&self, notification: &EventNotification) -> Result<(), String> {
        self.emitter
            .send(notification)
            .map_err(|error| error.to_string())
    }

    fn emit(&self, session_id: &str, event: CoreEvent) -> Result<u64, String> {
        let notification = self.record(session_id, event)?;
        let seq = notification.params.seq;
        self.notify(&notification)?;
        Ok(seq)
    }
}

#[derive(Clone)]
struct SessionSink {
    hub: EventHub,
    session_id: String,
    terminal: Arc<Mutex<Vec<EventNotification>>>,
}

impl SessionSink {
    fn record_terminal(&self, event: CoreEvent) -> Result<(), AgentError> {
        let notification = self
            .hub
            .record(&self.session_id, event)
            .map_err(AgentError::Event)?;
        self.terminal
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(notification);
        Ok(())
    }

    fn flush_terminal(&self) {
        let notifications = std::mem::take(
            &mut *self
                .terminal
                .lock()
                .unwrap_or_else(|error| error.into_inner()),
        );
        for notification in notifications {
            if let Err(error) = self.hub.notify(&notification) {
                eprintln!(
                    "terminal event notify failed for {}: {error}",
                    self.session_id
                );
            }
        }
    }
}

impl EventSink for SessionSink {
    fn emit(&self, event: CoreEvent) -> Result<(), AgentError> {
        // Persist a terminal event before the final state save so the snapshot
        // covers its seq, but deliver it to clients only after active_turn is
        // cleared: the TUI queue starts the next turn as soon as it sees one.
        if matches!(
            &event,
            CoreEvent::TurnCompleted { .. } | CoreEvent::TurnFailed { .. }
        ) {
            return self.record_terminal(event);
        }
        self.hub
            .emit(&self.session_id, event)
            .map(|_| ())
            .map_err(AgentError::Event)
    }
}

struct ApprovalBroker {
    pending: Mutex<HashMap<String, mpsc::Sender<ApprovalDecision>>>,
    timeout: Duration,
}

struct UserInputBroker {
    pending: Mutex<HashMap<String, PendingUserInput>>,
    timeout: Duration,
}

struct PermissionBroker {
    pending: Mutex<HashMap<String, PendingPermission>>,
    timeout: Duration,
}

struct PendingUserInput {
    session_id: String,
    sender: mpsc::Sender<UserInputResponse>,
}

struct PendingPermission {
    session_id: String,
    sender: mpsc::Sender<PermissionResponse>,
}

impl UserInputBroker {
    fn new(timeout: Duration) -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            timeout,
        }
    }

    fn register(&self, request_id: &str, session_id: &str) -> mpsc::Receiver<UserInputResponse> {
        let (sender, receiver) = mpsc::channel();
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                request_id.to_owned(),
                PendingUserInput {
                    session_id: session_id.to_owned(),
                    sender,
                },
            );
        receiver
    }

    fn wait_registered(
        &self,
        request_id: &str,
        receiver: mpsc::Receiver<UserInputResponse>,
        cancel: &AtomicBool,
    ) -> UserInputResponse {
        let started = Instant::now();
        let response = loop {
            if cancel.load(Ordering::Relaxed) {
                break cancelled_input();
            }
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(response) => break response,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if started.elapsed() >= self.timeout {
                        break cancelled_input();
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break cancelled_input(),
            }
        };
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(request_id);
        response
    }

    fn resolve(&self, session_id: &str, request_id: &str, response: UserInputResponse) -> bool {
        let mut pending = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if pending
            .get(request_id)
            .is_none_or(|pending| pending.session_id != session_id)
        {
            return false;
        }
        let sender = pending.remove(request_id).map(|pending| pending.sender);
        sender
            .map(|sender| sender.send(response).is_ok())
            .unwrap_or(false)
    }

    fn cancel_turn(&self, turn_id: &str) {
        let prefix = format!("{turn_id}:");
        let ids: Vec<String> = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .keys()
            .filter(|id| id.starts_with(&prefix))
            .cloned()
            .collect();
        for id in ids {
            let sender = self
                .pending
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&id)
                .map(|pending| pending.sender);
            if let Some(sender) = sender {
                let _ = sender.send(cancelled_input());
            }
        }
    }
}

fn cancelled_input() -> UserInputResponse {
    UserInputResponse {
        action: UserInputAction::Cancel,
        answers: BTreeMap::new(),
    }
}

impl PermissionBroker {
    fn new(timeout: Duration) -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            timeout,
        }
    }

    fn register(&self, request_id: &str, session_id: &str) -> mpsc::Receiver<PermissionResponse> {
        let (sender, receiver) = mpsc::channel();
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                request_id.to_owned(),
                PendingPermission {
                    session_id: session_id.to_owned(),
                    sender,
                },
            );
        receiver
    }

    fn wait_registered(
        &self,
        request_id: &str,
        receiver: mpsc::Receiver<PermissionResponse>,
        cancel: &Arc<AtomicBool>,
    ) -> PermissionResponse {
        let started = Instant::now();
        let response = loop {
            if cancel.load(Ordering::Relaxed) {
                break cancelled_permissions();
            }
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(response) => break response,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if started.elapsed() >= self.timeout {
                        break cancelled_permissions();
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break cancelled_permissions(),
            }
        };
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(request_id);
        response
    }

    fn resolve(&self, session_id: &str, request_id: &str, response: PermissionResponse) -> bool {
        let mut pending = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if pending
            .get(request_id)
            .is_none_or(|pending| pending.session_id != session_id)
        {
            return false;
        }
        let sender = pending.remove(request_id).map(|pending| pending.sender);
        sender
            .map(|sender| sender.send(response).is_ok())
            .unwrap_or(false)
    }

    fn cancel_turn(&self, turn_id: &str) {
        let prefix = format!("{turn_id}:");
        let mut pending = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let ids = pending
            .keys()
            .filter(|id| id.starts_with(&prefix))
            .cloned()
            .collect::<Vec<_>>();
        for id in ids {
            if let Some(pending) = pending.remove(&id) {
                let _ = pending.sender.send(cancelled_permissions());
            }
        }
    }
}

fn cancelled_permissions() -> PermissionResponse {
    PermissionResponse {
        permissions: RequestPermissionProfile::default(),
        scope: PermissionGrantScope::Turn,
        strict_auto_review: false,
    }
}

struct CoreUserInputGate {
    broker: Arc<UserInputBroker>,
    hub: EventHub,
    sessions: Arc<Mutex<HashMap<String, SessionState>>>,
    session_id: String,
    cancel: Arc<AtomicBool>,
    allow_requests: bool,
}

impl UserInputGate for CoreUserInputGate {
    fn request(&self, request: UserInputRequest) -> UserInputResponse {
        if !self.allow_requests {
            return cancelled_input();
        }
        let _ = set_turn_state(
            &self.sessions,
            &self.hub.store,
            &self.session_id,
            TURN_STATE_WAITING_INPUT,
        );
        let receiver = self.broker.register(&request.request_id, &self.session_id);
        let _ = self.hub.emit(
            &self.session_id,
            CoreEvent::UserInputRequested {
                turn_id: request.turn_id.clone(),
                call_id: request.call_id.clone(),
                request_id: request.request_id.clone(),
                source: request.source.clone(),
                title: request.title.clone(),
                questions: request.questions.clone(),
            },
        );
        let response = self
            .broker
            .wait_registered(&request.request_id, receiver, &self.cancel);
        let _ = set_turn_state(
            &self.sessions,
            &self.hub.store,
            &self.session_id,
            TURN_STATE_WORKING,
        );
        let _ = self.hub.emit(
            &self.session_id,
            CoreEvent::UserInputResolved {
                turn_id: request.turn_id,
                call_id: request.call_id,
                request_id: request.request_id,
                action: response.action,
            },
        );
        response
    }
}

struct CorePermissionGate {
    broker: Arc<PermissionBroker>,
    hub: EventHub,
    sessions: Arc<Mutex<HashMap<String, SessionState>>>,
    session_id: String,
    cancel: Arc<AtomicBool>,
    allow_requests: bool,
    policy: Arc<PolicyEngine>,
}

impl CorePermissionGate {
    fn persist_session_grant(&self, grant: &RequestPermissionProfile) -> bool {
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some(state) = sessions.get_mut(&self.session_id) else {
            return false;
        };
        state.permission_grants.push(grant.clone());
        let data = session_data(state);
        if self.hub.store.save(&data).is_ok() {
            true
        } else {
            state.permission_grants.pop();
            false
        }
    }
}

impl PermissionGate for CorePermissionGate {
    fn request(&self, request: PermissionRequest) -> PermissionResponse {
        if !self.allow_requests {
            return cancelled_permissions();
        }
        let _ = set_turn_state(
            &self.sessions,
            &self.hub.store,
            &self.session_id,
            TURN_STATE_WAITING_APPROVAL,
        );
        let receiver = self.broker.register(&request.request_id, &self.session_id);
        let _ = self.hub.emit(
            &self.session_id,
            CoreEvent::PermissionsRequested {
                turn_id: request.turn_id.clone(),
                call_id: request.call_id.clone(),
                request_id: request.request_id.clone(),
                environment_id: request.environment_id.clone(),
                started_at_ms: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_millis() as i64),
                reason: request.reason.clone(),
                permissions: request.permissions.clone(),
                cwd: request.cwd.clone(),
            },
        );
        let response = self
            .broker
            .wait_registered(&request.request_id, receiver, &self.cancel);
        let _ = set_turn_state(
            &self.sessions,
            &self.hub.store,
            &self.session_id,
            TURN_STATE_WORKING,
        );
        let scope = response.scope;
        let effective_permissions =
            if response.strict_auto_review && scope == PermissionGrantScope::Session {
                RequestPermissionProfile::default()
            } else {
                kl_tools::permissions::intersect_request_profiles(
                    self.policy.workspace(),
                    &request.permissions,
                    &response.permissions,
                )
            };
        let effective_permissions = if effective_permissions.is_empty() {
            RequestPermissionProfile::default()
        } else if scope == PermissionGrantScope::Session
            && !self.persist_session_grant(&effective_permissions)
        {
            RequestPermissionProfile::default()
        } else {
            kl_tools::permissions::apply_permission_profile(&self.policy, &effective_permissions)
        };
        let resolved_scope = if effective_permissions.is_empty() {
            PermissionGrantScope::Turn
        } else {
            scope
        };
        let _ = self.hub.emit(
            &self.session_id,
            CoreEvent::PermissionsResolved {
                turn_id: request.turn_id.clone(),
                call_id: request.call_id.clone(),
                request_id: request.request_id.clone(),
                permissions: effective_permissions.clone(),
                scope: resolved_scope,
            },
        );
        PermissionResponse {
            permissions: effective_permissions,
            scope: resolved_scope,
            strict_auto_review: false,
        }
    }
}

struct CoreAttachmentLoader {
    store: Arc<SessionStore>,
    session_id: String,
}

impl AttachmentLoader for CoreAttachmentLoader {
    fn load(&self, attachment_id: &str) -> Result<ImageData, String> {
        let (attachment, bytes) = self
            .store
            .read_attachment(&self.session_id, attachment_id)
            .map_err(|error| error.to_string())?;
        if attachment.kind != AttachmentKind::Image {
            return Err(format!("attachment is not an image: {attachment_id}"));
        }
        Ok(ImageData {
            media_type: attachment.media_type,
            bytes,
        })
    }
}

struct CoreAttachmentSink {
    store: Arc<SessionStore>,
}

impl AttachmentSink for CoreAttachmentSink {
    fn save_image(&self, session_id: &str, image: ToolImage) -> Result<ImageAttachment, String> {
        if image.bytes.len() > MAX_IMAGE_ATTACHMENT_BYTES {
            return Err(format!("image exceeds {MAX_IMAGE_ATTACHMENT_BYTES} bytes"));
        }
        let media_type = normalized_media_type(&image.media_type);
        if classify_attachment(&media_type) != Some(AttachmentKind::Image) {
            return Err(format!(
                "unsupported image media type: {}",
                image.media_type
            ));
        }
        let raw_name = image.name.trim();
        let name: String = if raw_name.is_empty() {
            "image".chars().collect()
        } else {
            raw_name.chars().take(255).collect()
        };
        let attachment = self
            .store
            .put_attachment(
                session_id,
                &name,
                &media_type,
                AttachmentKind::Image,
                &image.bytes,
            )
            .map_err(|error| error.to_string())?;
        Ok(ImageAttachment {
            attachment_id: attachment.attachment_id,
            name: attachment.name,
            media_type: attachment.media_type,
            byte_len: attachment.byte_len,
        })
    }
}

impl ApprovalBroker {
    fn new(timeout: Duration) -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            timeout,
        }
    }

    fn register(&self, approval_id: &str) -> mpsc::Receiver<ApprovalDecision> {
        let (sender, receiver) = mpsc::channel();
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(approval_id.to_owned(), sender);
        receiver
    }

    fn wait_registered(
        &self,
        approval_id: &str,
        receiver: mpsc::Receiver<ApprovalDecision>,
        cancel: &AtomicBool,
    ) -> ApprovalDecision {
        let started = Instant::now();
        let decision = loop {
            if cancel.load(Ordering::Relaxed) {
                break ApprovalDecision::Deny;
            }
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(decision) => break decision,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if started.elapsed() >= self.timeout {
                        break ApprovalDecision::Deny;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    break ApprovalDecision::Deny;
                }
            }
        };

        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(approval_id);
        decision
    }

    fn resolve(&self, approval_id: &str, decision: ApprovalDecision) -> bool {
        let sender = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(approval_id);
        sender
            .map(|sender| sender.send(decision).is_ok())
            .unwrap_or(false)
    }

    fn deny_turn(&self, turn_id: &str) {
        let prefix = format!("{turn_id}:");
        let ids: Vec<String> = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .keys()
            .filter(|id| id.starts_with(&prefix))
            .cloned()
            .collect();
        for id in ids {
            self.resolve(&id, ApprovalDecision::Deny);
        }
    }
}

struct CoreApprovalGate {
    broker: Arc<ApprovalBroker>,
    hub: EventHub,
    sessions: Arc<Mutex<HashMap<String, SessionState>>>,
    session_id: String,
    cancel: Arc<AtomicBool>,
    allow_requests: bool,
    policy: Arc<PolicyEngine>,
    rules_path: PathBuf,
}

impl CoreApprovalGate {
    fn rule_key(request: &ApprovalRequest) -> String {
        let mut resources = if request.resources.is_empty() {
            vec![request.resource.clone()]
        } else {
            request.resources.clone()
        };
        resources.sort();
        resources.dedup();
        format!("{}:{}", request.tool, resources.join("\u{1f}"))
    }

    fn is_remembered(&self, key: &str) -> bool {
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&self.session_id)
            .is_some_and(|state| state.approval_rules.iter().any(|rule| rule == key))
    }

    fn remember(&self, key: String) {
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some(state) = sessions.get_mut(&self.session_id) else {
            return;
        };
        if state.approval_rules.iter().any(|rule| rule == &key) {
            return;
        }
        state.approval_rules.push(key);
        let data = SessionData {
            meta: state.meta.clone(),
            messages: state
                .messages
                .iter()
                .map(|message| serde_json::to_value(message).unwrap_or(Value::Null))
                .collect(),
            context_start: state.context_start,
            approval_rules: state.approval_rules.clone(),
            queued_turns: state.queue.iter().cloned().collect(),
            goal: state.goal.clone(),
            discovered_tools: discovered_tool_values(&state.discovered_tools),
            permission_grants: state.permission_grants.clone(),
        };
        let _ = self.hub.store.save(&data);
    }
}

impl ApprovalGate for CoreApprovalGate {
    fn request(&self, request: ApprovalRequest) -> ApprovalDecision {
        if !self.allow_requests {
            return ApprovalDecision::Deny;
        }
        let key = Self::rule_key(&request);
        if request.remember && self.is_remembered(&key) {
            let _ = self.hub.emit(
                &self.session_id,
                CoreEvent::ToolApprovalResolved {
                    turn_id: request.turn_id,
                    call_id: request.call_id,
                    approval_id: request.approval_id,
                    decision: ApprovalDecision::Allow,
                },
            );
            return ApprovalDecision::Allow;
        }
        let _ = set_turn_state(
            &self.sessions,
            &self.hub.store,
            &self.session_id,
            TURN_STATE_WAITING_APPROVAL,
        );
        let receiver = self.broker.register(&request.approval_id);
        let _ = self.hub.emit(
            &self.session_id,
            CoreEvent::ToolApprovalRequested {
                turn_id: request.turn_id.clone(),
                call_id: request.call_id.clone(),
                approval_id: request.approval_id.clone(),
                name: request.tool.clone(),
                action: request.action.clone(),
                resource: request.resource.clone(),
                resources: request.resources.clone(),
                args: request.args.clone(),
                reason: request.reason.clone(),
                proposed_execpolicy_amendment: request.proposed_execpolicy_amendment.clone(),
            },
        );
        let decision = self
            .broker
            .wait_registered(&request.approval_id, receiver, &self.cancel);
        let _ = set_turn_state(
            &self.sessions,
            &self.hub.store,
            &self.session_id,
            TURN_STATE_WORKING,
        );
        let effective = match decision {
            ApprovalDecision::AllowSession => {
                if request.remember {
                    self.remember(key);
                }
                ApprovalDecision::Allow
            }
            ApprovalDecision::AllowPrefix => {
                if request.remember
                    && let Some(prefix) = request.proposed_execpolicy_amendment.as_deref()
                {
                    if let Err(error) = PolicyEngine::append_allow_prefix(&self.rules_path, prefix)
                    {
                        eprintln!("execpolicy append failed for {}: {error}", self.session_id);
                    } else if let Err(error) = self.policy.add_allow_prefix(prefix) {
                        eprintln!("execpolicy update failed for {}: {error}", self.session_id);
                    }
                }
                ApprovalDecision::Allow
            }
            other => other,
        };
        let _ = self.hub.emit(
            &self.session_id,
            CoreEvent::ToolApprovalResolved {
                turn_id: request.turn_id,
                call_id: request.call_id,
                approval_id: request.approval_id,
                decision: effective,
            },
        );
        effective
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeepStage {
    Explorer,
    Planner,
    Implementer,
    Reviewer,
    Verifier,
}

impl DeepStage {
    fn name(self) -> &'static str {
        match self {
            Self::Explorer => "explorer",
            Self::Planner => "planner",
            Self::Implementer => "implementer",
            Self::Reviewer => "reviewer",
            Self::Verifier => "verifier",
        }
    }

    fn prompt(self, task: &str, index_context: Option<&str>) -> String {
        match self {
            Self::Explorer => {
                let prompt = format!(
                    "You are the explorer stage. Inspect the workspace and session history. Use read_file, grep, glob and git diff to find the files, symbols, tests and risks relevant to this task. Do not modify files. End with a concise exploration report.\n\nTask:\n{task}"
                );
                with_index_context(prompt, index_context)
            }
            Self::Planner => {
                let prompt = format!(
                    "You are the planner stage. Use the explorer report and session history to produce an ordered implementation plan with explicit acceptance checks. Do not modify files. End with PLAN and the verification commands.\n\nTask:\n{task}"
                );
                with_index_context(prompt, index_context)
            }
            Self::Implementer => format!(
                "You are the implementer stage. Implement the plan using the available tools. Make the smallest correct change, run focused verification, and do not expand scope. End with IMPLEMENTATION and the commands/results you ran.\n\nTask:\n{task}"
            ),
            Self::Reviewer => format!(
                "You are the reviewer stage. Inspect the actual git diff and relevant files. Do not modify files. Report every finding with file:line, severity, confidence, evidence, and a concrete fix. If there are no findings, say so explicitly. End with REVIEW.\n\nTask:\n{task}"
            ),
            Self::Verifier => format!(
                "You are the verifier stage. Verify the implementation by running the relevant tests, build, and type/lint checks. Do not modify files or expand the change. Report commands, results, and residual risks with file:line evidence. End with VERIFY.\n\nTask:\n{task}"
            ),
        }
    }
}

fn with_index_context(prompt: String, index_context: Option<&str>) -> String {
    match index_context {
        Some(context) => format!(
            "{prompt}\n\nRepository index (hints only; verify with tools before relying on them):\n{context}"
        ),
        None => prompt,
    }
}

const DEEP_STAGES: [DeepStage; 5] = [
    DeepStage::Explorer,
    DeepStage::Planner,
    DeepStage::Implementer,
    DeepStage::Reviewer,
    DeepStage::Verifier,
];

struct StageSink {
    hub: EventHub,
    session_id: String,
    stage: &'static str,
    stage_turn: String,
    base_turn: String,
    cancel: Arc<AtomicBool>,
    tool_calls: Arc<AtomicUsize>,
    max_tool_calls: usize,
    budget_exceeded: Arc<AtomicBool>,
}

impl EventSink for StageSink {
    fn emit(&self, event: CoreEvent) -> Result<(), AgentError> {
        if matches!(&event, CoreEvent::ToolStarted { .. }) {
            let count = self.tool_calls.fetch_add(1, Ordering::Relaxed) + 1;
            if count >= self.max_tool_calls {
                self.budget_exceeded.store(true, Ordering::Relaxed);
                self.cancel.store(true, Ordering::Relaxed);
            }
        }
        let forwarded = match event {
            CoreEvent::TurnStarted { .. } => CoreEvent::TurnStarted {
                turn_id: self.stage_turn.clone(),
            },
            CoreEvent::TurnCompleted { status, text, .. } => {
                if status == "cancelled" {
                    return Ok(());
                }
                CoreEvent::TurnDelta {
                    turn_id: self.base_turn.clone(),
                    text: format!("\n[{}] {}\n", self.stage, text.trim()),
                }
            }
            CoreEvent::TurnFailed { message, .. } => CoreEvent::TurnDelta {
                turn_id: self.base_turn.clone(),
                text: format!("\n[{}] failed: {}\n", self.stage, message.trim()),
            },
            other => other,
        };
        self.hub
            .emit(&self.session_id, forwarded)
            .map(|_| ())
            .map_err(AgentError::Event)
    }
}

struct Watchdog {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn deep_watchdog(
    cancel: Arc<AtomicBool>,
    timed_out: Arc<AtomicBool>,
    timeout: Duration,
) -> Watchdog {
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let handle = thread::spawn(move || {
        let deadline = Instant::now() + timeout;
        loop {
            if thread_stop.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) {
                return;
            }
            if Instant::now() >= deadline {
                timed_out.store(true, Ordering::Relaxed);
                cancel.store(true, Ordering::Relaxed);
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    });
    Watchdog {
        stop,
        handle: Some(handle),
    }
}

struct DeepTurn {
    router: ProviderRouter,
    settings: AgentSettings,
    tools: Arc<ToolRegistry>,
    policy: Arc<PolicyEngine>,
    sandbox: Arc<SandboxManager>,
    audit: Arc<dyn kl_audit::AuditSink>,
    sink: SessionSink,
    gate: CoreApprovalGate,
    cancel: Arc<AtomicBool>,
    session_id: String,
    base_turn_id: String,
    default_provider: String,
    default_model: String,
    task: String,
    workspace: PathBuf,
    memory_prompt: String,
    tool_access: ToolAccess,
    user_content: Vec<ContentPart>,
    attachment_loader: Arc<dyn AttachmentLoader>,
    attachment_sink: Arc<dyn AttachmentSink>,
    user_input: Arc<dyn UserInputGate>,
    permission_gate: Arc<dyn PermissionGate>,
    prompt_cache_ttl: Option<String>,
    prompt_cache_key: Option<String>,
    discovered_tools: Arc<Mutex<HashSet<String>>>,
}

#[derive(Default)]
struct PreparedTurnAttachments {
    text: String,
    images: Vec<ContentPart>,
    image_notes: String,
    refs: Vec<AttachmentRef>,
}

fn normalized_media_type(raw: &str) -> String {
    raw.split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

fn classify_attachment(media_type: &str) -> Option<AttachmentKind> {
    match media_type {
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" => Some(AttachmentKind::Image),
        value if value.starts_with("text/") => Some(AttachmentKind::Text),
        "application/json"
        | "application/xml"
        | "application/toml"
        | "application/yaml"
        | "application/x-yaml"
        | "application/javascript"
        | "application/typescript"
        | "application/x-sh"
        | "application/sql"
        | "application/csv" => Some(AttachmentKind::Text),
        _ => None,
    }
}

fn validate_text_attachment(bytes: &[u8]) -> Result<(), RpcError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        rpc_error(
            error_codes::INVALID_PARAMS,
            "text attachment must be valid UTF-8",
        )
    })?;
    if text.chars().count() > MAX_TEXT_ATTACHMENT_CHARS {
        return Err(rpc_error(
            error_codes::INVALID_PARAMS,
            format!("text attachment exceeds {MAX_TEXT_ATTACHMENT_CHARS} characters"),
        ));
    }
    Ok(())
}

impl DeepTurn {
    fn run(self, history: &mut Vec<ChatMessage>) -> Result<TurnResult, AgentError> {
        if !self.user_content.is_empty() {
            history.push(ChatMessage::user_with_content(self.user_content.clone()));
        }
        let timed_out = Arc::new(AtomicBool::new(false));
        let _watchdog = deep_watchdog(
            self.cancel.clone(),
            timed_out.clone(),
            Duration::from_secs(self.settings.deep_timeout_secs.max(1)),
        );
        let tool_calls = Arc::new(AtomicUsize::new(0));
        let budget_exceeded = Arc::new(AtomicBool::new(false));
        let max_tools = self.settings.deep_max_tool_calls.max(1);
        let token_budget = self.settings.deep_token_budget;
        let mut usage = Usage::default();
        let mut outputs = Vec::new();
        let mut stable_workspace = None;
        let max_stages = self.settings.deep_max_stages.clamp(1, DEEP_STAGES.len());
        let index = match kl_index::RepoIndex::load(&self.workspace) {
            Ok(index) => Some(index),
            Err(error) => {
                self.emit_delta(&format!("[index] unavailable: {error}\n"))?;
                None
            }
        };
        let index_context = index.as_ref().map(|index| {
            let changed = index.changed_files().unwrap_or_default();
            index.prompt_context(&self.task, &changed)
        });
        for stage in DEEP_STAGES.iter().take(max_stages).copied() {
            if self.cancel.load(Ordering::Relaxed) {
                return self.stop_or_cancel(&timed_out, &budget_exceeded, usage);
            }
            let used = usage.input_tokens + usage.output_tokens;
            if token_budget > 0 && used >= token_budget {
                return Err(AgentError::TokenBudgetExceeded);
            }
            let remaining_tools = max_tools.saturating_sub(tool_calls.load(Ordering::Relaxed));
            if remaining_tools == 0 {
                return Err(AgentError::Tool("deep tool budget exceeded".to_owned()));
            }
            if stage == DeepStage::Reviewer {
                stable_workspace = Some(workspace_fingerprint(&self.workspace));
            }
            let (provider, metadata, warning) = resolve_stage_provider(
                &self.router,
                &self.settings,
                stage,
                &self.default_provider,
                &self.default_model,
            )?;
            if let Some(warning) = warning {
                self.emit_delta(&format!("[{}] {warning}\n", stage.name()))?;
            }
            let stage_turn = format!("{}:{}", self.base_turn_id, stage.name());
            let stage_sink = StageSink {
                hub: self.sink.hub.clone(),
                session_id: self.session_id.clone(),
                stage: stage.name(),
                stage_turn: stage_turn.clone(),
                base_turn: self.base_turn_id.clone(),
                cancel: self.cancel.clone(),
                tool_calls: tool_calls.clone(),
                max_tool_calls: max_tools,
                budget_exceeded: budget_exceeded.clone(),
            };
            let agent_config = AgentConfig {
                max_iterations: self.settings.max_iterations.max(1),
                max_tool_calls_per_turn: remaining_tools.clamp(1, 32),
                max_tool_output_bytes: self.settings.max_tool_output_bytes,
                command_timeout: Duration::from_secs(self.settings.command_timeout_secs.max(1)),
                max_total_tokens: if token_budget == 0 {
                    0
                } else {
                    token_budget.saturating_sub(used)
                },
                tool_access: match self.tool_access {
                    ToolAccess::Full => match stage {
                        DeepStage::Reviewer => ToolAccess::ReadOnly,
                        DeepStage::Verifier => ToolAccess::VerifyOnly,
                        _ => ToolAccess::Full,
                    },
                    access => access,
                },
                plan_mode: false,
                project_doc_max_bytes: self.settings.project_doc_max_bytes,
                project_doc_fallback_filenames: self
                    .settings
                    .project_doc_fallback_filenames
                    .clone(),
                project_root_markers: self.settings.project_root_markers.clone(),
            };
            let agent = Agent::new(
                provider,
                metadata,
                self.tools.clone(),
                self.policy.clone(),
                self.sandbox.clone(),
                self.audit.clone(),
                agent_config,
            )
            .with_system_prompt(&self.memory_prompt)
            .with_attachment_loader(self.attachment_loader.clone())
            .with_attachment_sink(self.attachment_sink.clone())
            .with_user_input_gate(self.user_input.clone())
            .with_permission_gate(self.permission_gate.clone())
            .with_reasoning_summary(
                self.settings
                    .reasoning_summary
                    .wire_value()
                    .map(str::to_owned),
            )
            .with_output_verbosity(
                self.settings
                    .output_verbosity
                    .wire_value()
                    .map(str::to_owned),
            )
            .with_prompt_cache_key(self.prompt_cache_key.clone())
            .with_prompt_cache_ttl(self.prompt_cache_ttl.clone())
            .with_web_search(self.settings.web_search && self.settings.network_access)
            .with_discovered_tools(self.discovered_tools.clone());
            let prompt = stage.prompt(&self.task, index_context.as_deref());
            let result = agent.run_turn(
                &self.session_id,
                &stage_turn,
                &prompt,
                history,
                self.cancel.clone(),
                &stage_sink,
                &self.gate,
            );
            match result {
                Ok(result) => {
                    usage.input_tokens += result.usage.input_tokens;
                    usage.output_tokens += result.usage.output_tokens;
                    if result.status == TurnStatus::Cancelled {
                        return self.stop_or_cancel(&timed_out, &budget_exceeded, usage);
                    }
                    outputs.push(format!("[{}] {}", stage.name(), result.text.trim()));
                }
                Err(error) => {
                    if self.cancel.load(Ordering::Relaxed) {
                        return self.stop_or_cancel(&timed_out, &budget_exceeded, usage);
                    }
                    if matches!(error, AgentError::TokenBudgetExceeded) {
                        return Err(error);
                    }
                    outputs.push(format!("[{}] failed: {error}", stage.name()));
                    if stage == DeepStage::Implementer {
                        return Err(error);
                    }
                }
            }
            if matches!(stage, DeepStage::Reviewer | DeepStage::Verifier) {
                if let Some(expected) = &stable_workspace {
                    if workspace_fingerprint(&self.workspace) != *expected {
                        self.emit_delta(
                            "[review/verify] workspace changed; refusing to continue\n",
                        )?;
                        return Err(AgentError::Tool(
                            "reviewer or verifier modified the workspace".to_owned(),
                        ));
                    }
                }
            }
        }
        let completed: Vec<&str> = DEEP_STAGES
            .iter()
            .take(max_stages)
            .map(|stage| stage.name())
            .collect();
        let text = format!(
            "deep mode completed: {}\n\n{}",
            completed.join(" -> "),
            outputs.join("\n\n")
        );
        self.sink.emit(CoreEvent::TurnCompleted {
            turn_id: self.base_turn_id.clone(),
            status: TurnStatus::Completed.as_str().to_owned(),
            text: text.clone(),
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cost_usd: None,
        })?;
        Ok(TurnResult {
            status: TurnStatus::Completed,
            text,
            usage,
        })
    }

    fn stop_or_cancel(
        self,
        timed_out: &AtomicBool,
        budget_exceeded: &AtomicBool,
        usage: Usage,
    ) -> Result<TurnResult, AgentError> {
        if timed_out.load(Ordering::Relaxed) {
            return Err(AgentError::Tool("deep time budget exceeded".to_owned()));
        }
        if budget_exceeded.load(Ordering::Relaxed) {
            return Err(AgentError::Tool("deep tool budget exceeded".to_owned()));
        }
        let text = "Cancelled by user.".to_owned();
        self.sink.emit(CoreEvent::TurnCompleted {
            turn_id: self.base_turn_id.clone(),
            status: TurnStatus::Cancelled.as_str().to_owned(),
            text: text.clone(),
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cost_usd: None,
        })?;
        Ok(TurnResult {
            status: TurnStatus::Cancelled,
            text,
            usage,
        })
    }

    fn emit_delta(&self, text: &str) -> Result<(), AgentError> {
        self.sink.emit(CoreEvent::TurnDelta {
            turn_id: self.base_turn_id.clone(),
            text: text.to_owned(),
        })
    }
}

fn workspace_fingerprint(workspace: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    let is_git = std::process::Command::new("git")
        .arg("-C")
        .arg(workspace)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);
    if is_git {
        if let Ok(output) = std::process::Command::new("git")
            .arg("-C")
            .arg(workspace)
            .args(["diff", "--no-ext-diff"])
            .output()
        {
            output.stdout.hash(&mut hasher);
        }
        if let Ok(output) = std::process::Command::new("git")
            .arg("-C")
            .arg(workspace)
            .args(["status", "--porcelain"])
            .output()
        {
            output.stdout.hash(&mut hasher);
        }
        if let Ok(output) = std::process::Command::new("git")
            .arg("-C")
            .arg(workspace)
            .args(["ls-files", "--others", "--exclude-standard"])
            .output()
        {
            for path in String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter(|line| !line.trim().is_empty())
            {
                path.hash(&mut hasher);
                if let Ok(bytes) = std::fs::read(workspace.join(path)) {
                    bytes.hash(&mut hasher);
                }
            }
        }
    } else {
        hash_tree(workspace, &mut hasher);
    }
    format!("{:x}", hasher.finish())
}

fn hash_tree(directory: &Path, hasher: &mut DefaultHasher) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let name = entry.file_name();
        if matches!(
            name.to_str(),
            Some(".git" | "target" | "bin" | "obj" | ".kl" | "node_modules")
        ) {
            continue;
        }
        let path = entry.path();
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            hash_tree(&path, hasher);
        } else if let Ok(bytes) = std::fs::read(&path) {
            path.hash(hasher);
            bytes.hash(hasher);
        }
    }
}
fn resolve_stage_provider(
    router: &ProviderRouter,
    settings: &AgentSettings,
    stage: DeepStage,
    default_provider: &str,
    default_model: &str,
) -> Result<ResolvedStage, AgentError> {
    let mut warning = None;
    if let Some(role) = settings.roles.get(stage.name()) {
        let provider_id = role.provider.as_deref().unwrap_or(default_provider);
        let model = role
            .model
            .as_deref()
            .or_else(|| (provider_id == default_provider).then_some(default_model));
        match router.get(Some(provider_id), model) {
            Ok((provider, metadata)) => {
                let (available, detail) = provider.available();
                if available {
                    return Ok((provider, metadata, None));
                }
                warning = Some(format!(
                    "role provider `{}` unavailable ({}); falling back to {default_provider}/{default_model}",
                    provider.id(),
                    detail
                ));
            }
            Err(error) => {
                warning = Some(format!(
                    "role override rejected ({}); falling back to {default_provider}/{default_model}",
                    error
                ));
            }
        }
    }
    let (provider, metadata) = router
        .get(Some(default_provider), Some(default_model))
        .map_err(AgentError::Provider)?;
    let (available, detail) = provider.available();
    if !available {
        return Err(AgentError::Provider(ProviderError::config(format!(
            "provider `{}` unavailable: {detail}",
            provider.id()
        ))));
    }
    Ok((provider, metadata, warning))
}
struct SessionState {
    meta: SessionMeta,
    messages: Vec<ChatMessage>,
    context_start: usize,
    hook_context: hooks::HookOutput,
    active_turn: Option<String>,
    approval_rules: Vec<String>,
    queue: VecDeque<QueuedTurn>,
    goal: Option<SessionGoal>,
    goal_turn_started: Option<Instant>,
    discovered_tools: Arc<Mutex<HashSet<String>>>,
    permission_grants: Vec<RequestPermissionProfile>,
}

fn discovered_tool_set(values: &[String]) -> Arc<Mutex<HashSet<String>>> {
    Arc::new(Mutex::new(values.iter().cloned().collect()))
}

fn discovered_tool_values(values: &Arc<Mutex<HashSet<String>>>) -> Vec<String> {
    let mut values = values
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .iter()
        .cloned()
        .collect::<Vec<_>>();
    values.sort();
    values
}

fn session_data(state: &SessionState) -> SessionData {
    SessionData {
        meta: state.meta.clone(),
        messages: state
            .messages
            .iter()
            .map(|message| serde_json::to_value(message).unwrap_or(Value::Null))
            .collect(),
        context_start: state.context_start,
        approval_rules: state.approval_rules.clone(),
        queued_turns: state.queue.iter().cloned().collect(),
        goal: state.goal.clone(),
        discovered_tools: discovered_tool_values(&state.discovered_tools),
        permission_grants: state.permission_grants.clone(),
    }
}

fn enqueue_steer_messages(state: &mut SessionState, messages: Vec<SteerMessage>) {
    state
        .queue
        .extend(messages.into_iter().map(|steer| QueuedTurn {
            id: uuid::Uuid::new_v4().to_string(),
            prompt: steer.text,
            attachment_ids: steer.attachment_ids,
        }));
}

fn set_turn_state(
    sessions: &Arc<Mutex<HashMap<String, SessionState>>>,
    store: &SessionStore,
    session_id: &str,
    turn_state: &str,
) -> Result<(), StoreError> {
    let meta = store.set_turn_state(session_id, turn_state)?;
    let mut sessions = sessions.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(state) = sessions.get_mut(session_id) {
        state.meta.turn_state = meta.turn_state;
        state.meta.updated_at = meta.updated_at;
    }
    Ok(())
}

struct Core {
    context: ServerContext,
    config: Config,
    agent_profiles: Vec<AgentProfile>,
    catalog: ProviderCatalog,
    router: ProviderRouter,
    tools: Arc<ToolRegistry>,
    store: Arc<SessionStore>,
    audit: Arc<AuditLog>,
    sandbox: Arc<SandboxManager>,
    plugin_host: Arc<PluginHost>,
    processes: ProcessManager,
    hub: EventHub,
    sessions: Arc<Mutex<HashMap<String, SessionState>>>,
    goal_runtime: goal::GoalRuntime,
    message_board: message_board::MessageBoardService,
    hooks: Option<Arc<hooks::HookRunner>>,
    mcp: mcp::McpRuntime,
    mcp_default_loaded: bool,
    mcp_sessions: HashMap<String, mcp::McpRuntime>,
    current_session: Option<String>,
    approvals: Arc<ApprovalBroker>,
    inputs: Arc<UserInputBroker>,
    permission_requests: Arc<PermissionBroker>,
    cancels: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    steers: Arc<Mutex<HashMap<String, Arc<SteerMailbox>>>>,
    threads: Vec<JoinHandle<()>>,
    handshaken: bool,
}

impl Core {
    fn new(context: ServerContext, emitter: Emitter) -> Result<Self, CoreError> {
        std::fs::create_dir_all(&context.home)?;
        write_install_metadata(&context.home);
        skills::install_system_skills(&context.home);
        let config = Config::load(&context.config_path)?;
        let agent_profiles = agents::load(&context.home);
        let hook_config =
            hooks::HookConfig::load(&context.home.join("hooks.toml")).map_err(CoreError::Hook)?;
        let hook_runner =
            (!hook_config.is_empty()).then(|| Arc::new(hooks::HookRunner::new(hook_config)));
        let sandbox = Arc::new(SandboxManager::probe(&config.sandbox));
        let plugin_host = Arc::new(PluginHost::with_sandbox(
            context.home.join("plugins"),
            sandbox.clone(),
        )?);
        let config_dir = Config::config_dir(&context.config_path);
        let catalog = ProviderCatalog::load(&config, &config_dir, &context.home)?;
        let routes = build_routes(&catalog, &config, &config_dir)?;
        let router = ProviderRouter::new(
            routes,
            config.agent.provider.clone(),
            config.agent.model.clone(),
        );
        for disabled in &catalog.disabled {
            router.mark_disabled(disabled);
        }
        let store = Arc::new(SessionStore::new(&context.home)?);
        let hub = EventHub::new(emitter, store.clone());
        let sessions = Arc::new(Mutex::new(HashMap::new()));
        let audit = Arc::new(AuditLog::open(
            context.home.join("audit"),
            config.audit.rotate_bytes,
            config.audit.keep_files,
        )?);
        let steers = Arc::new(Mutex::new(HashMap::new()));
        let message_board = message_board::MessageBoardService::open(
            context.home.join("message_board.json"),
            sessions.clone(),
            store.clone(),
            steers.clone(),
        )?;
        let processes = ProcessManager::with_registry(context.home.join("processes.json"));
        let process_emitter = hub.emitter.clone();
        processes.set_listener(move |params| {
            let _ = process_emitter.send(&ProcessEventNotification::new(params));
        });
        let tools = Arc::new(ToolRegistry::builtin());
        tools.register(Arc::new(ManagedJobTool::new(processes.clone())));
        tools.set_enabled(
            "web_fetch",
            config.agent.web_search && config.agent.network_access,
        );
        tools.set_enabled("memory", config.agent.memory_enabled);
        tools.register(Arc::new(skills::SkillTool {
            home: context.home.clone(),
        }));
        register_plugin_adapters(&plugin_host, &router, &tools, config.agent.plugins_enabled);
        tools.register(Arc::new(
            subagent::SubagentTool::new(
                router.clone(),
                tools.clone(),
                sandbox.clone(),
                audit.clone(),
                AgentConfig {
                    max_iterations: config.agent.max_iterations.max(1),
                    max_tool_calls_per_turn: 32,
                    max_tool_output_bytes: config.agent.max_tool_output_bytes,
                    command_timeout: Duration::from_secs(config.agent.command_timeout_secs.max(1)),
                    max_total_tokens: 0,
                    tool_access: ToolAccess::ReadOnly,
                    plan_mode: matches!(config.agent.approval_mode, ApprovalMode::Plan),
                    project_doc_max_bytes: config.agent.project_doc_max_bytes,
                    project_doc_fallback_filenames: config
                        .agent
                        .project_doc_fallback_filenames
                        .clone(),
                    project_root_markers: config.agent.project_root_markers.clone(),
                },
            )
            .with_hooks(hook_runner.clone())
            .with_web_search(config.agent.web_search && config.agent.network_access),
        ));
        let goal_runtime = goal::GoalRuntime::new(sessions.clone(), store.clone(), hub.clone());
        tools.register(Arc::new(goal::GoalTool::new(goal_runtime.clone())));
        for tool in message_board.tools() {
            tools.register(tool);
        }
        if let Some(runner) = &hook_runner {
            if runner.has_tool_hooks() {
                for name in tools.names() {
                    if let Some(tool) = tools.get(&name) {
                        tools.register(Arc::new(hooks::HookedTool::new(tool, runner.clone())));
                    }
                }
            }
        }
        let approval_timeout = Duration::from_secs(config.agent.approval_timeout_secs.max(1));
        Ok(Self {
            context,
            config,
            agent_profiles,
            catalog,
            router,
            tools,
            store,
            audit,
            sandbox,
            plugin_host,
            processes,
            hub,
            sessions,
            goal_runtime,
            message_board,
            hooks: hook_runner,
            mcp: mcp::McpRuntime::default(),
            mcp_default_loaded: false,
            mcp_sessions: HashMap::new(),
            current_session: None,
            approvals: Arc::new(ApprovalBroker::new(approval_timeout)),
            inputs: Arc::new(UserInputBroker::new(approval_timeout)),
            permission_requests: Arc::new(PermissionBroker::new(approval_timeout)),
            cancels: Arc::new(Mutex::new(HashMap::new())),
            steers,
            threads: Vec::new(),
            handshaken: false,
        })
    }

    fn handle_line(&mut self, line: &str) {
        if let Some(response) = self.handle_request(line) {
            let _ = self.emitter().send(&response);
        }
    }

    /// Handles one request and returns its response without writing it. The
    /// stdio loop and the local server share this path.
    fn handle_request(&mut self, line: &str) -> Option<Value> {
        let message: IncomingMessage = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(error) => {
                return Some(failure(
                    None,
                    error_codes::PARSE_ERROR,
                    format!("invalid JSON: {error}"),
                ));
            }
        };

        if let Err(error) = validate_envelope(&message) {
            return Some(failure(message.id.clone(), error.code, error.message));
        }

        let id = message.id.clone()?;
        let method = message.method.clone().unwrap_or_default();
        let needs_handshake = !matches!(
            method.as_str(),
            methods::HANDSHAKE | methods::PING | methods::DOCTOR
        );
        let result = if needs_handshake && !self.handshaken {
            Err(rpc_error(
                error_codes::NOT_INITIALIZED,
                "handshake required before this method",
            ))
        } else {
            self.dispatch(&method, message.params)
        };

        Some(match result {
            Ok(value) => success(id, value),
            Err(error) => match error.data {
                Some(data) => failure_with_data(Some(id), error.code, error.message, data),
                None => failure(Some(id), error.code, error.message),
            },
        })
    }
    fn emitter(&self) -> &Emitter {
        &self.hub.emitter
    }

    fn dispatch(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        self.refresh_mcp_catalogs();
        match method {
            methods::HANDSHAKE => self.handshake(params),
            methods::PING => self.ping(params),
            methods::DOCTOR => self.doctor(),
            methods::SESSION_CREATE => self.session_create(params),
            methods::SESSION_RESUME => self.session_resume(params),
            methods::SESSION_HISTORY => self.session_history(params),
            methods::SESSION_ITEM_LIST => self.session_item_list(params),
            methods::SESSION_ITEM_READ => self.session_item_read(params),
            methods::SESSION_SEARCH => self.session_search(params),
            methods::SESSION_LIST => self.session_list(params),
            methods::SESSION_REWIND => self.session_rewind(params),
            methods::SESSION_RENAME => self.session_rename(params),
            methods::SESSION_DELETE => self.session_delete(params),
            methods::SESSION_ARCHIVE => self.session_archive(params),
            methods::SESSION_PIN => self.session_pin(params),
            methods::SESSION_HIDE => self.session_hide(params),
            methods::SESSION_STOP => self.session_stop(params),
            methods::SESSION_CD => self.session_cd(params),
            methods::SESSION_ATTACHMENT_PUT => self.session_attachment_put(params),
            methods::SESSION_STATUS => self.session_status(params),
            methods::SESSION_CONTEXT => self.session_context(params),
            methods::SESSION_NEW_CONTEXT => self.session_new_context(params),
            methods::SESSION_COMPACT => self.session_compact(params),
            methods::SESSION_RECAP => self.session_recap(params),
            methods::SESSION_GOAL_GET => self.session_goal_get(params),
            methods::SESSION_GOAL_SET => self.session_goal_set(params),
            methods::SESSION_GOAL_CLEAR => self.session_goal_clear(params),
            methods::SESSION_SIDE_START => self.session_side_start(params),
            methods::SESSION_SIDE_LIST => self.session_side_list(params),
            methods::SESSION_SIDE_CLOSE => self.session_side_close(params),
            methods::SESSION_FORK => self.session_fork(params),
            methods::TURN_START => self.turn_start(params),
            methods::TURN_CANCEL => self.turn_cancel(params),
            methods::TURN_STEER => self.turn_steer(params),
            methods::QUEUE_LIST => self.queue_list(params),
            methods::QUEUE_ENQUEUE => self.queue_enqueue(params),
            methods::QUEUE_REMOVE => self.queue_remove(params),
            methods::QUEUE_RUN_NEXT => self.queue_run_next(params),
            methods::APPROVAL_RESPOND => self.approval_respond(params),
            methods::USER_INPUT_RESPOND => self.user_input_respond(params),
            methods::PERMISSIONS_REQUEST_RESPOND => self.permissions_request_respond(params),
            methods::PERMISSIONS_GET => self.permissions_get(),
            methods::PERMISSIONS_SET => self.permissions_set(params),
            methods::PROVIDER_LIST => self.provider_list(),
            methods::PROVIDER_MODELS => self.provider_models(params),
            methods::PROVIDER_DELETE => self.provider_delete(params),
            methods::PROVIDER_UPSERT => self.provider_upsert(params),
            methods::PROVIDER_MODEL_UPSERT => self.provider_model_upsert(params),
            methods::PROVIDER_SET_API_KEY => self.provider_set_api_key(params),
            methods::PROVIDER_SET_ENABLED => self.provider_set_enabled(params),
            methods::CONFIG_SET_DEFAULT_MODEL => self.config_set_default_model(params),
            methods::AUDIT_TAIL => self.audit_tail(params),
            methods::REVIEW_RUN => self.review_run(params),
            methods::CONFIG_GET => self.config_get(),
            methods::WORKSPACE_INIT => self.workspace_init(params),
            methods::WORKSPACE_DIFF => self.workspace_diff(params),
            methods::WORKSPACE_WORKTREE => self.workspace_worktree(params),
            methods::WORKSPACE_TRUST => self.workspace_trust(params),
            methods::WORKSPACE_TRUST_GET => self.workspace_trust_get(params),
            methods::AGENT_CONFIG_GET => self.agent_config_get(),
            methods::AGENT_CONFIG_SET => self.agent_config_set(params),
            methods::AGENT_LIST => self.agent_list(),
            methods::SUBAGENT_SPAWN => self.subagent_spawn(params),
            methods::SUBAGENT_LIST => self.subagent_list(params),
            methods::SUBAGENT_GET => self.subagent_get(params),
            methods::SUBAGENT_MESSAGE => self.subagent_message(params),
            methods::SUBAGENT_WAIT => self.subagent_wait(params),
            methods::SUBAGENT_INTERRUPT => self.subagent_interrupt(params),
            methods::SUBAGENT_CLOSE => self.subagent_close(params),
            methods::SUBAGENT_RESUME => self.subagent_resume(params),
            methods::SKILL_LIST => self.skill_list(params),
            methods::SKILL_GET => self.skill_get(params),
            methods::SKILL_SET_ENABLED => self.skill_set_enabled(params),
            methods::HOOK_LIST => self.hook_list(params),
            methods::MCP_LIST => self.mcp_list(),
            methods::MCP_INSPECT => self.mcp_inspect(),
            methods::MCP_RELOAD => self.mcp_reload(),
            methods::MCP_RESOURCE_READ => self.mcp_resource_read(params),
            methods::MCP_RESOURCE_SUBSCRIBE => self.mcp_resource_subscribe(params),
            methods::MCP_RESOURCE_UNSUBSCRIBE => self.mcp_resource_unsubscribe(params),
            methods::MCP_PROMPT_GET => self.mcp_prompt_get(params),
            methods::PLUGIN_LIST => self.plugin_list(),
            methods::PLUGIN_INSTALL => self.plugin_install(params),
            methods::PLUGIN_RELOAD => self.plugin_reload(params),
            methods::PLUGIN_ENABLE => self.plugin_enable(params),
            methods::PLUGIN_DISABLE => self.plugin_disable(params),
            methods::MEMORY_LIST => self.memory_list(params),
            methods::MEMORY_READ => self.memory_read(params),
            methods::MEMORY_WRITE => self.memory_write(params),
            methods::MEMORY_DELETE => self.memory_delete(params),
            methods::PROMPT_HISTORY_SEARCH => self.prompt_history_search(params),
            methods::PROCESS_LIST => self.process_list(params),
            methods::PROCESS_SPAWN => self.process_spawn(params),
            methods::PROCESS_READ => self.process_read(params),
            methods::PROCESS_WRITE => self.process_write(params),
            methods::PROCESS_RESIZE => self.process_resize(params),
            methods::PROCESS_TERMINATE => self.process_terminate(params),
            methods::PROCESS_CLEAN => self.process_clean(params),
            other => Err(rpc_error(
                error_codes::METHOD_NOT_FOUND,
                format!("unknown method: {other}"),
            )),
        }
    }

    fn handshake(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: HandshakeParams = parse_params(params, "handshake")?;
        let Some(version) = negotiate(&params.protocol_versions) else {
            return Err(RpcError {
                code: error_codes::VERSION_MISMATCH,
                message: "no compatible protocol version".to_owned(),
                data: Some(json!({
                    "server_min": MIN_PROTOCOL_VERSION,
                    "server_max": PROTOCOL_VERSION,
                    "client": params.protocol_versions,
                })),
            });
        };
        self.handshaken = true;
        to_value(HandshakeResult {
            server_name: CORE_NAME.to_owned(),
            server_version: CORE_VERSION.to_owned(),
            protocol_version: version,
            min_protocol_version: MIN_PROTOCOL_VERSION,
            features: FEATURES
                .iter()
                .map(|feature| (*feature).to_owned())
                .collect(),
        })
    }

    fn ping(&self, params: Value) -> Result<Value, RpcError> {
        let params: PingParams = serde_json::from_value(params).unwrap_or_default();
        to_value(PingResult {
            pong: true,
            nonce: params.nonce,
            server_time_unix_ms: unix_ms(),
        })
    }

    fn doctor(&self) -> Result<Value, RpcError> {
        let mut checks = Vec::new();
        checks.push(DoctorCheck {
            name: "core".to_owned(),
            ok: true,
            detail: format!("{CORE_NAME} {CORE_VERSION}"),
        });
        checks.push(DoctorCheck {
            name: "protocol".to_owned(),
            ok: true,
            detail: format!("v{PROTOCOL_VERSION}"),
        });
        checks.push(DoctorCheck {
            name: "handshake".to_owned(),
            ok: self.handshaken,
            detail: if self.handshaken {
                "completed".to_owned()
            } else {
                "not yet completed".to_owned()
            },
        });
        checks.push(check_writable_dir(&self.context.home, "home_writable"));
        checks.push(check_writable_dir(
            &self.context.home.join("sessions"),
            "sessions_writable",
        ));
        checks.push(check_writable_dir(
            &self.context.home.join("audit"),
            "audit_writable",
        ));
        let audit_count = self.audit.count();
        checks.push(DoctorCheck {
            name: "audit_index".to_owned(),
            ok: audit_count.is_ok(),
            detail: match audit_count {
                Ok(count) => format!(
                    "{} records indexed in {}",
                    count,
                    self.audit.sqlite_path().display()
                ),
                Err(error) => error.to_string(),
            },
        });
        checks.push(DoctorCheck {
            name: "config".to_owned(),
            ok: true,
            detail: if self.context.config_path.exists() {
                format!(
                    "{} ({} providers)",
                    self.context.config_path.display(),
                    self.config.providers.len()
                )
            } else {
                format!("{} (defaults in use)", self.context.config_path.display())
            },
        });
        let provider_check = match self.router.get(
            Some(&self.config.agent.provider),
            Some(&self.config.agent.model),
        ) {
            Ok((provider, metadata)) => {
                let (available, detail) = provider.available();
                DoctorCheck {
                    name: "provider_active".to_owned(),
                    ok: available,
                    detail: format!("{}/{} ({detail})", metadata.provider, metadata.model),
                }
            }
            Err(error) => DoctorCheck {
                name: "provider_active".to_owned(),
                ok: false,
                detail: error.to_string(),
            },
        };
        checks.push(provider_check);
        let sandbox = self.sandbox.status();
        checks.push(DoctorCheck {
            name: "sandbox_backend".to_owned(),
            ok: sandbox.available,
            detail: format!("{}: {}", sandbox.backend, sandbox.detail),
        });
        checks.push(DoctorCheck {
            name: "sandbox_strict".to_owned(),
            ok: !sandbox.strict || sandbox.available,
            detail: if sandbox.strict {
                "strict mode requested; unavailable backends fail closed".to_owned()
            } else {
                "non-strict; policy-only fallback is allowed".to_owned()
            },
        });
        checks.push(DoctorCheck {
            name: "sandbox_probe".to_owned(),
            ok: sandbox.available,
            detail: sandbox.probe_detail.clone(),
        });
        checks.push(DoctorCheck {
            name: "sandbox_capabilities".to_owned(),
            ok: true,
            detail: format!(
                "os_isolation={} read={} write={} children={} network={} | {}",
                sandbox.capabilities.os_isolation,
                sandbox.capabilities.filesystem_read_restriction,
                sandbox.capabilities.filesystem_write_restriction,
                sandbox.capabilities.child_process_containment,
                sandbox.capabilities.network_isolation,
                sandbox.capabilities.notes.join("; ")
            ),
        });
        checks.push(DoctorCheck {
            name: "sandbox_mxc".to_owned(),
            ok: sandbox.backend != "mxc" || sandbox.mxc_error.is_none(),
            detail: sandbox
                .mxc_error
                .clone()
                .unwrap_or_else(|| "MXC probe succeeded".to_owned()),
        });
        checks.push(DoctorCheck {
            name: "sandbox_z_isolation".to_owned(),
            ok: !sandbox.isolated_z_failure,
            detail: if sandbox.isolated_z_failure {
                "MXC Z: enumeration failure isolated; strict mode would fail closed".to_owned()
            } else {
                "no MXC Z: enumeration failure detected".to_owned()
            },
        });
        checks.push(DoctorCheck {
            name: "tools".to_owned(),
            ok: true,
            detail: self.tools.names().join(", "),
        });
        let plugins = self.plugin_host.list();
        let enabled_plugins: Vec<&PluginInfo> =
            plugins.iter().filter(|plugin| plugin.enabled).collect();
        let unhealthy_plugins = enabled_plugins
            .iter()
            .filter(|plugin| !plugin.healthy)
            .count();
        checks.push(DoctorCheck {
            name: "plugins".to_owned(),
            ok: unhealthy_plugins == 0,
            detail: format!(
                "{} installed, {} enabled, {} unhealthy",
                plugins.len(),
                enabled_plugins.len(),
                unhealthy_plugins
            ),
        });
        checks.push(check_shell());
        checks.push(check_git());
        checks.push(DoctorCheck {
            name: "python_dependency".to_owned(),
            ok: true,
            detail: "not used: Rust core and .NET CLI only".to_owned(),
        });
        let ok = checks.iter().all(|check| check.ok);
        to_value(DoctorResult {
            ok,
            core_version: CORE_VERSION.to_owned(),
            protocol_version: PROTOCOL_VERSION,
            checks,
        })
    }

    fn session_create(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionCreateParams = parse_params(params, "session.create")?;
        let prompt_cache_key = params.prompt_cache_key.unwrap_or_default();
        validate_prompt_cache_key_policy(&prompt_cache_key)?;
        let workspace = dunce::canonicalize(&params.workspace).map_err(|error| {
            rpc_error(
                error_codes::INVALID_PARAMS,
                format!("workspace is not accessible: {error}"),
            )
        })?;
        if !workspace.is_dir() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "workspace must be a directory",
            ));
        }
        let provider_id = params
            .provider
            .unwrap_or_else(|| self.config.agent.provider.clone());
        let (provider, metadata) = self
            .router
            .get(Some(&provider_id), params.model.as_deref())
            .map_err(provider_error)?;
        check_provider_available(provider.as_ref())?;

        let data = if params.ephemeral {
            self.store.create_ephemeral_with_prompt_cache_key(
                &workspace.to_string_lossy(),
                &metadata.provider,
                &metadata.model,
                self.config.agent.reasoning_effort.as_str(),
                prompt_cache_key,
            )
        } else {
            self.store.create_with_prompt_cache_key(
                &workspace.to_string_lossy(),
                &metadata.provider,
                &metadata.model,
                self.config.agent.reasoning_effort.as_str(),
                prompt_cache_key,
            )
        }
        .map_err(store_error)?;
        let session_id = data.meta.id.clone();
        let hook_context = match self.run_session_start_hook(&session_id, &workspace, "startup") {
            Ok(context) => context,
            Err(error) => {
                let _ = self.store.delete(&session_id);
                return Err(error);
            }
        };
        let start_hook_prompts = hook_context.additional_context.clone();
        self.hub.register(&session_id, 0);
        {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            sessions.insert(
                session_id.clone(),
                SessionState {
                    meta: data.meta.clone(),
                    messages: Vec::new(),
                    context_start: 0,
                    hook_context,
                    active_turn: None,
                    approval_rules: data.approval_rules.clone(),
                    queue: VecDeque::new(),
                    goal: None,
                    goal_turn_started: None,
                    discovered_tools: discovered_tool_set(&data.discovered_tools),
                    permission_grants: data.permission_grants.clone(),
                },
            );
        }
        self.current_session = Some(session_id.clone());
        let _ = self.hub.emit(
            &session_id,
            CoreEvent::SessionCreated {
                session_id: session_id.clone(),
            },
        );
        if !start_hook_prompts.is_empty() {
            let _ = self.hub.emit(
                &session_id,
                CoreEvent::HookPrompt {
                    turn_id: None,
                    fragments: start_hook_prompts,
                },
            );
        }
        to_value(session_info(
            &data.meta,
            0,
            self.config.agent.reasoning_effort.as_str(),
        ))
    }

    fn session_fork(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionForkParams = parse_params(params, "session.fork")?;
        let source = self.store.load(&params.session_id).map_err(store_error)?;
        let mut fork = if params.ephemeral {
            self.store.create_ephemeral(
                &source.meta.workspace,
                &source.meta.provider,
                &source.meta.model,
                source.meta.reasoning_effort.as_deref().unwrap_or("medium"),
            )
        } else {
            self.store.create(
                &source.meta.workspace,
                &source.meta.provider,
                &source.meta.model,
                source.meta.reasoning_effort.as_deref().unwrap_or("medium"),
            )
        }
        .map_err(store_error)?;
        fork.meta.prompt_cache_key = source.meta.prompt_cache_key.clone();
        fork.messages = source.messages;
        fork.context_start = source.context_start;
        fork.approval_rules = source.approval_rules;
        fork.goal = source.goal;
        fork.discovered_tools = source.discovered_tools;
        fork.permission_grants = source.permission_grants;
        fork.meta.name = source.meta.name.map(|name| format!("{name} (fork)"));
        self.store.save(&fork).map_err(store_error)?;
        let fork_id = fork.meta.id.clone();
        self.store
            .copy_attachments(&params.session_id, &fork_id)
            .map_err(store_error)?;
        to_value(json!({
            "session_id": fork_id,
            "forked_from": params.session_id,
        }))
    }

    fn session_resume(&mut self, params: Value) -> Result<Value, RpcError> {
        self.session_resume_inner(params, true)
    }

    fn session_resume_inner(
        &mut self,
        params: Value,
        continue_goal: bool,
    ) -> Result<Value, RpcError> {
        let params: SessionResumeParams = parse_params(params, "session.resume")?;
        let loaded = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            sessions.get(&params.session_id).map(|state| {
                session_info(
                    &state.meta,
                    state.messages.len(),
                    self.config.agent.reasoning_effort.as_str(),
                )
            })
        };
        if let Some(info) = loaded {
            self.current_session = Some(params.session_id.clone());
            if continue_goal {
                self.continue_goal_if_idle(&params.session_id);
            }
            return to_value(info);
        }

        let data = self.store.load(&params.session_id).map_err(store_error)?;
        let messages = data
            .messages
            .iter()
            .cloned()
            .map(|value| {
                serde_json::from_value::<ChatMessage>(value)
                    .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let hook_context = self.run_session_start_hook(
            &params.session_id,
            Path::new(&data.meta.workspace),
            "resume",
        )?;
        let resume_hook_prompts = hook_context.additional_context.clone();
        let seq = self
            .store
            .last_seq(&params.session_id)
            .map_err(store_error)?;
        self.hub.register(&params.session_id, seq);
        let info = session_info(
            &data.meta,
            messages.len(),
            self.config.agent.reasoning_effort.as_str(),
        );
        let session_id = params.session_id;
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        sessions.insert(
            session_id.clone(),
            SessionState {
                meta: data.meta,
                messages,
                context_start: data.context_start,
                hook_context,
                active_turn: None,
                approval_rules: data.approval_rules,
                queue: data.queued_turns.into(),
                goal: data.goal,
                goal_turn_started: None,
                discovered_tools: discovered_tool_set(&data.discovered_tools),
                permission_grants: data.permission_grants,
            },
        );
        drop(sessions);
        self.current_session = Some(session_id.clone());
        if !resume_hook_prompts.is_empty() {
            let _ = self.hub.emit(
                &session_id,
                CoreEvent::HookPrompt {
                    turn_id: None,
                    fragments: resume_hook_prompts,
                },
            );
        }
        if continue_goal {
            self.continue_goal_if_idle(&session_id);
        }
        to_value(info)
    }

    fn continue_goal_if_idle(&mut self, session_id: &str) {
        let mut exhausted = None;
        let prompt = {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(state) = sessions.get_mut(session_id) else {
                return;
            };
            if state.active_turn.is_some() || !state.queue.is_empty() {
                return;
            }
            let Some(goal) = state
                .goal
                .as_mut()
                .filter(|goal| goal.status == GoalStatus::Active)
            else {
                return;
            };
            if goal::budget_exhausted(goal) {
                goal.status = GoalStatus::BudgetLimited;
                goal.updated_at_unix_ms = unix_ms().max(0) as u64;
                let snapshot = goal.clone();
                let _ = self.store.save(&session_data(state));
                exhausted = Some(snapshot);
                None
            } else {
                state.goal_turn_started = Some(Instant::now());
                Some(goal::continuation_prompt(goal))
            }
        };
        if let Some(goal) = exhausted {
            self.goal_runtime.emit_update(session_id, Some(goal));
            return;
        }
        if let Some(prompt) = prompt {
            if self
                .turn_start_internal(json!({
                    "session_id": session_id,
                    "prompt": prompt,
                }))
                .is_err()
            {
                let _ = self.set_goal_status(session_id, GoalStatus::Blocked);
            }
        }
    }

    fn stored_session_events(&self, session_id: &str) -> Result<Vec<StoredSessionEvent>, RpcError> {
        Ok(self
            .store
            .read_events(session_id)
            .map_err(store_error)?
            .into_iter()
            .map(|stored| StoredSessionEvent {
                seq: stored.seq,
                at: stored.at,
                event: stored.event,
            })
            .collect())
    }

    fn session_history(&self, params: Value) -> Result<Value, RpcError> {
        let params: SessionHistoryParams = parse_params(params, "session.history")?;
        let data = self.store.load(&params.session_id).map_err(store_error)?;
        let events = live_events(self.stored_session_events(&params.session_id)?);
        let mut history = build_session_history(&data.messages, &events);
        if let Some(before_seq) = params.before_seq {
            if let Some(index) = history
                .iter()
                .position(|entry| entry.seq == Some(before_seq))
            {
                history.truncate(index);
            } else {
                history.retain(|entry| entry.seq.is_none_or(|seq| seq < before_seq));
            }
        }
        let limit = params.limit.max(1);
        let start = history.len().saturating_sub(limit);
        let page = history[start..].to_vec();
        let next_before_seq = if start > 0 {
            history[start]
                .seq
                .or_else(|| history[start..].iter().find_map(|entry| entry.seq))
        } else {
            None
        };
        to_value(SessionHistoryResult {
            session_id: params.session_id,
            messages: page,
            next_before_seq,
        })
    }

    fn session_item_list(&self, params: Value) -> Result<Value, RpcError> {
        let params: SessionItemListParams = parse_params(params, methods::SESSION_ITEM_LIST)?;
        let data = self.store.load(&params.session_id).map_err(store_error)?;
        let events = live_events(self.stored_session_events(&params.session_id)?);
        let mut items = build_session_items(&params.session_id, &data.messages, &events);
        if let Some(cursor) = params.cursor.as_deref() {
            let index = items
                .iter()
                .position(|item| item.item_id == cursor)
                .ok_or_else(|| {
                    rpc_error(
                        error_codes::INVALID_PARAMS,
                        format!("session item cursor not found: {cursor}"),
                    )
                })?;
            items.truncate(index);
        }
        let limit = params.limit.clamp(1, 500);
        let start = items.len().saturating_sub(limit);
        let next_cursor = (start > 0).then(|| items[start].item_id.clone());
        to_value(SessionItemListResult {
            session_id: params.session_id,
            items: items[start..].to_vec(),
            next_cursor,
        })
    }

    fn session_item_read(&self, params: Value) -> Result<Value, RpcError> {
        let params: SessionItemReadParams = parse_params(params, methods::SESSION_ITEM_READ)?;
        let data = self.store.load(&params.session_id).map_err(store_error)?;
        let events = live_events(self.stored_session_events(&params.session_id)?);
        let item = build_session_items(&params.session_id, &data.messages, &events)
            .into_iter()
            .find(|item| item.item_id == params.item_id)
            .ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("session item not found: {}", params.item_id),
                )
            })?;
        to_value(SessionItemReadResult { item })
    }

    fn session_search(&self, params: Value) -> Result<Value, RpcError> {
        let params: SessionSearchParams = parse_params(params, methods::SESSION_SEARCH)?;
        let query = params.query.trim();
        if query.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "session search query must not be empty",
            ));
        }
        let explicit_session = params
            .session_id
            .as_deref()
            .map(str::trim)
            .filter(|session_id| !session_id.is_empty())
            .map(str::to_owned);
        let mut sessions: Vec<(SessionMeta, bool)> = self
            .store
            .list()
            .map_err(store_error)?
            .into_iter()
            .map(|meta| (meta, false))
            .collect();
        sessions.extend(
            self.store
                .list_archived()
                .map_err(store_error)?
                .into_iter()
                .map(|meta| (meta, true)),
        );
        if let Some(session_id) = explicit_session.as_deref() {
            if let Some(index) = sessions.iter().position(|(meta, _)| meta.id == session_id) {
                let selected = sessions.swap_remove(index);
                sessions.clear();
                sessions.push(selected);
            } else {
                let data = self.store.load(session_id).map_err(store_error)?;
                sessions.clear();
                sessions.push((data.meta, false));
            }
        }
        let index =
            search_index::SearchIndex::load_or_rebuild(&self.context.home, &self.store, &sessions);
        sessions.retain(|(meta, archived)| {
            (explicit_session.is_some() || *archived == params.archived)
                && params.workspace.as_deref().is_none_or(|workspace| {
                    meta.workspace
                        .trim_end_matches(['/', '\\'])
                        .eq_ignore_ascii_case(workspace.trim_end_matches(['/', '\\']))
                })
        });
        sessions.sort_by(|(left, _), (right, _)| {
            right
                .updated_at
                .cmp(&left.updated_at)
                .then_with(|| left.id.cmp(&right.id))
        });

        let cursor = params.cursor.unwrap_or(0);
        let limit = params.limit.unwrap_or(20).clamp(1, 100);
        let mut matches = Vec::new();
        let mut seen = 0usize;
        let mut has_more = false;
        'sessions: for (meta, _) in sessions {
            let live_messages = {
                let sessions = self
                    .sessions
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                sessions.get(&meta.id).map(|state| {
                    state
                        .messages
                        .iter()
                        .filter_map(|message| serde_json::to_value(message).ok())
                        .collect::<Vec<_>>()
                })
            };
            let messages: Cow<'_, [Value]> = match live_messages {
                Some(messages) => Cow::Owned(messages),
                None => match index.get(&meta.id) {
                    Some(entry) if entry.readable => Cow::Borrowed(entry.messages.as_slice()),
                    Some(_) if explicit_session.is_none() => continue,
                    Some(_) => {
                        return Err(store_error(
                            self.store
                                .load(&meta.id)
                                .err()
                                .unwrap_or(StoreError::NotFound(meta.id.clone())),
                        ));
                    }
                    None => match self.store.load(&meta.id) {
                        Ok(data) => Cow::Owned(data.messages),
                        Err(_) if explicit_session.is_none() => continue,
                        Err(error) => return Err(store_error(error)),
                    },
                },
            };
            let title = meta
                .name
                .clone()
                .or_else(|| meta.task.clone())
                .or_else(|| meta.prompt.clone());
            for hit in search_message_values(messages.as_ref(), query) {
                if seen < cursor {
                    seen += 1;
                    continue;
                }
                if matches.len() >= limit {
                    has_more = true;
                    break 'sessions;
                }
                matches.push(SessionSearchMatch {
                    session_id: meta.id.clone(),
                    title: title.clone(),
                    workspace: meta.workspace.clone(),
                    role: hit.role,
                    message_index: hit.message_index,
                    snippet: hit.snippet,
                    match_start: hit.match_start,
                    match_end: hit.match_end,
                });
                seen += 1;
            }
        }
        let next_cursor = has_more.then(|| cursor.saturating_add(matches.len()));
        to_value(SessionSearchResult {
            matches,
            next_cursor,
        })
    }

    fn session_rewind(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionRewindParams = parse_params(params, methods::SESSION_REWIND)?;
        self.ensure_session_loaded(&params.session_id)?;
        let plan = self.rewind_plan(&params.session_id, params.from_seq)?;
        let (prompt, attachments) = self
            .store
            .read_events(&params.session_id)
            .map_err(store_error)?
            .into_iter()
            .find(|stored| stored.seq == params.from_seq)
            .and_then(|stored| match stored.event {
                CoreEvent::UserMessage {
                    text, attachments, ..
                } => Some((text, attachments)),
                _ => None,
            })
            .ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    "rewind target is not a stored user message",
                )
            })?;

        let (
            before_messages,
            before_meta,
            before_context_start,
            approval_rules,
            queued_turns,
            goal,
            discovered_tools,
            permission_grants,
        ) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(&params.session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {}", params.session_id),
                )
            })?;
            if let Some(active) = &state.active_turn {
                return Err(rpc_error(
                    error_codes::TURN_IN_PROGRESS,
                    format!("turn already running: {active}"),
                ));
            }
            (
                state.messages.clone(),
                state.meta.clone(),
                state.context_start,
                state.approval_rules.clone(),
                state.queue.iter().cloned().collect::<Vec<_>>(),
                state.goal.clone(),
                discovered_tool_values(&state.discovered_tools),
                state.permission_grants.clone(),
            )
        };
        let (rewound, _) = plan.truncate(&before_messages)?;
        let after_context_start = before_context_start.min(rewound.len());
        {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get_mut(&params.session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {}", params.session_id),
                )
            })?;
            state.messages = rewound.clone();
            state.context_start = after_context_start;
        }
        let save = |messages: &[ChatMessage], context_start: usize| -> Result<(), StoreError> {
            self.store.save(&SessionData {
                meta: before_meta.clone(),
                messages: messages
                    .iter()
                    .map(|message| serde_json::to_value(message).unwrap_or(Value::Null))
                    .collect(),
                context_start,
                approval_rules: approval_rules.clone(),
                queued_turns: queued_turns.clone(),
                goal: goal.clone(),
                discovered_tools: discovered_tools.clone(),
                permission_grants: permission_grants.clone(),
            })
        };
        if let Err(error) = save(&rewound, after_context_start) {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if let Some(state) = sessions.get_mut(&params.session_id) {
                state.messages = before_messages;
                state.context_start = before_context_start;
            }
            return Err(store_error(error));
        }
        let marker_before = self.store.last_seq(&params.session_id).ok();
        if let Err(error) = self.hub.emit(
            &params.session_id,
            CoreEvent::ConversationRewound {
                from_seq: params.from_seq,
            },
        ) {
            let marker_persisted = match (marker_before, self.store.last_seq(&params.session_id)) {
                (Some(before), Ok(after)) => after > before,
                _ => true,
            };
            if !marker_persisted {
                let rollback = save(&before_messages, before_context_start);
                let mut sessions = self
                    .sessions
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if let Some(state) = sessions.get_mut(&params.session_id) {
                    state.messages = before_messages;
                    state.context_start = before_context_start;
                }
                if let Err(rollback_error) = rollback {
                    return Err(rpc_error(
                        error_codes::INTERNAL_ERROR,
                        format!("rewind failed: {error}; rollback failed: {rollback_error}"),
                    ));
                }
                return Err(rpc_error(error_codes::INTERNAL_ERROR, error));
            }
        }
        to_value(SessionRewindResult {
            session_id: params.session_id,
            from_seq: params.from_seq,
            prompt,
            attachments,
        })
    }

    fn session_list(&self, params: Value) -> Result<Value, RpcError> {
        let params = if params.is_null() {
            SessionListParams::default()
        } else {
            parse_params(params, "session.list")?
        };
        let sessions = self.store.list().map_err(store_error)?;
        let archived = self.store.list_archived().map_err(store_error)?;
        let reasoning = self.config.agent.reasoning_effort.as_str();
        let mut infos: Vec<SessionInfo> = sessions
            .iter()
            .map(|meta| session_info(meta, meta.message_count, reasoning))
            .collect();
        infos.extend(archived.iter().map(|meta| SessionInfo {
            archived: true,
            ..session_info(meta, meta.message_count, reasoning)
        }));
        if let Some(archived_filter) = params.archived {
            infos.retain(|info| info.archived == archived_filter);
        }
        if !params.include_hidden {
            infos.retain(|info| !info.hidden);
        }
        if let Some(workspace) = params.workspace.as_deref() {
            let workspace = workspace.trim();
            if !workspace.is_empty() {
                infos.retain(|info| {
                    info.workspace
                        .trim_end_matches(['/', '\\'])
                        .eq_ignore_ascii_case(workspace.trim_end_matches(['/', '\\']))
                });
            }
        }
        if let Some(query) = params.query.as_deref() {
            let query = query.trim().to_lowercase();
            if !query.is_empty() {
                infos.retain(|info| {
                    [
                        Some(info.session_id.as_str()),
                        Some(info.workspace.as_str()),
                        info.name.as_deref(),
                        info.task.as_deref(),
                        info.prompt.as_deref(),
                        info.last_message.as_deref(),
                        Some(info.provider.as_str()),
                        Some(info.model.as_str()),
                    ]
                    .into_iter()
                    .flatten()
                    .any(|value| value.to_lowercase().contains(&query))
                });
            }
        }
        match params.sort.unwrap_or_default() {
            SessionSort::Updated => {
                infos.sort_by(|left, right| right.updated_at.cmp(&left.updated_at))
            }
            SessionSort::Created => {
                infos.sort_by(|left, right| right.created_at.cmp(&left.created_at))
            }
            SessionSort::Title => infos.sort_by(|left, right| {
                let left = left
                    .task
                    .as_deref()
                    .or(left.prompt.as_deref())
                    .unwrap_or(&left.session_id)
                    .to_lowercase();
                let right = right
                    .task
                    .as_deref()
                    .or(right.prompt.as_deref())
                    .unwrap_or(&right.session_id)
                    .to_lowercase();
                left.cmp(&right)
            }),
            SessionSort::Messages => infos.sort_by(|left, right| {
                right
                    .message_count
                    .cmp(&left.message_count)
                    .then_with(|| right.updated_at.cmp(&left.updated_at))
            }),
        }
        let total = infos.len();
        let start = params.cursor.unwrap_or(0).min(total);
        let end = params
            .limit
            .filter(|limit| *limit > 0)
            .map(|limit| start.saturating_add(limit).min(total))
            .unwrap_or(total);
        let next_cursor = (end < total).then_some(end);
        to_value(SessionListResult {
            sessions: infos[start..end].to_vec(),
            next_cursor,
        })
    }

    fn prompt_history_search(&self, params: Value) -> Result<Value, RpcError> {
        let params: PromptHistorySearchParams = if params.is_null() {
            PromptHistorySearchParams::default()
        } else {
            parse_params(params, methods::PROMPT_HISTORY_SEARCH)?
        };
        let cursor = params.cursor.unwrap_or(0);
        let limit = params.limit.unwrap_or(50).clamp(1, 200);
        let (entries, next_cursor) = self
            .store
            .search_history(params.query.as_deref().unwrap_or_default(), cursor, limit)
            .map_err(store_error)?;
        to_value(PromptHistorySearchResult {
            entries,
            next_cursor,
        })
    }

    fn process_list(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProcessListParams = parse_params(params, methods::PROCESS_LIST)?;
        let session_id = params
            .session_id
            .as_deref()
            .map(str::trim)
            .filter(|session_id| !session_id.is_empty());
        to_value(self.processes.list(session_id, params.include_finished))
    }

    fn process_spawn(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: ProcessSpawnParams = parse_params(params, methods::PROCESS_SPAWN)?;
        let session_id = params.session_id.trim().to_owned();
        let command = params.command.trim().to_owned();
        if session_id.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "session_id must not be empty",
            ));
        }
        if command.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "command must not be empty",
            ));
        }
        if self.tool_access() != ToolAccess::Full {
            return Err(rpc_error(
                error_codes::POLICY_DENIED,
                "background processes are unavailable in read-only permission mode",
            ));
        }
        let workspace = self.session_workspace(&session_id)?;
        let policy = PolicyEngine::new(&workspace, self.effective_policy_config_for(&workspace))
            .map_err(|error| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("process policy setup failed: {error}"),
                )
            })?;
        let evaluation = policy.evaluate(kl_policy::Action::Shell, &command);
        if evaluation.effect != Effect::Allow {
            return Err(rpc_error(
                error_codes::POLICY_DENIED,
                format!(
                    "background process requires a pre-approved shell policy: {}",
                    evaluation.reason
                ),
            ));
        }
        let process = self
            .processes
            .spawn(
                self.sandbox.as_ref(),
                &policy,
                &session_id,
                workspace,
                &command,
            )
            .map_err(process_error)?;
        to_value(ProcessSpawnResult { process })
    }

    fn process_read(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProcessReadParams = parse_params(params, methods::PROCESS_READ)?;
        let result = if params.tail {
            self.processes
                .tail(&params.process_id, params.limit.unwrap_or(64 * 1024))
                .map_err(process_error)?
        } else {
            self.processes
                .read(&params.process_id, params.cursor, params.limit)
                .map_err(process_error)?
        };
        to_value(result)
    }

    fn process_write(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProcessWriteParams = parse_params(params, methods::PROCESS_WRITE)?;
        let process = self
            .processes
            .write(&params.process_id, &params.input)
            .map_err(process_error)?;
        to_value(ProcessWriteResult { process })
    }

    fn process_resize(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProcessResizeParams = parse_params(params, methods::PROCESS_RESIZE)?;
        let process = self
            .processes
            .resize(&params.process_id, params.rows, params.cols)
            .map_err(process_error)?;
        to_value(ProcessResizeResult { process })
    }

    fn process_terminate(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProcessTerminateParams = parse_params(params, methods::PROCESS_TERMINATE)?;
        let process = self
            .processes
            .terminate(&params.process_id)
            .map_err(process_error)?;
        to_value(ProcessTerminateResult { process })
    }

    fn process_clean(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProcessCleanParams = parse_params(params, methods::PROCESS_CLEAN)?;
        let session_id = params.session_id.trim();
        if session_id.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "session_id must not be empty",
            ));
        }
        to_value(self.processes.clean(Some(session_id)))
    }

    fn session_busy(&self, session_id: &str) -> bool {
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(session_id)
            .is_some_and(|state| state.active_turn.is_some())
    }

    fn emit_subagent_activity(&self, parent_session_id: &str, activity: SubagentActivity) {
        let _ = self
            .hub
            .emit(parent_session_id, CoreEvent::SubagentActivity(activity));
    }

    fn session_delete(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionDeleteParams = parse_params(params, methods::SESSION_DELETE)?;
        let ephemeral = self.store.is_ephemeral(&params.session_id);
        if self.current_session.as_deref() == Some(params.session_id.as_str()) && !ephemeral {
            return Err(rpc_error(
                error_codes::INTERNAL_ERROR,
                "cannot delete the active session",
            ));
        }
        if self.session_busy(&params.session_id) {
            return Err(rpc_error(
                error_codes::TURN_IN_PROGRESS,
                "cannot delete a running session",
            ));
        }
        let board_root = self.message_board.root_id_for(&params.session_id);
        self.store.delete(&params.session_id).map_err(store_error)?;
        self.message_board
            .session_deleted(board_root.as_deref(), &params.session_id);
        self.mcp_sessions.remove(&params.session_id);
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&params.session_id);
        if self.current_session.as_deref() == Some(params.session_id.as_str()) {
            self.current_session = None;
        }
        to_value(SessionDeleteResult { deleted: true })
    }

    fn session_archive(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionArchiveParams = parse_params(params, methods::SESSION_ARCHIVE)?;
        if self.session_busy(&params.session_id) {
            return Err(rpc_error(
                error_codes::TURN_IN_PROGRESS,
                "cannot archive a running session",
            ));
        }
        self.store
            .set_archived(&params.session_id, params.archived)
            .map_err(store_error)?;
        if params.archived {
            self.mcp_sessions.remove(&params.session_id);
        }
        to_value(SessionArchiveResult {
            archived: params.archived,
        })
    }

    fn session_pin(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionPinParams = parse_params(params, methods::SESSION_PIN)?;
        let meta = self
            .store
            .set_pinned(&params.session_id, params.pinned)
            .map_err(store_error)?;
        if let Some(state) = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get_mut(&params.session_id)
        {
            state.meta = meta;
        }
        to_value(SessionPinResult {
            pinned: params.pinned,
        })
    }

    fn session_hide(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionHideParams = parse_params(params, methods::SESSION_HIDE)?;
        let meta = self
            .store
            .set_hidden(&params.session_id, params.hidden)
            .map_err(store_error)?;
        if let Some(state) = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get_mut(&params.session_id)
        {
            state.meta = meta;
        }
        to_value(SessionHideResult {
            hidden: params.hidden,
        })
    }

    fn session_stop(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionStopParams = parse_params(params, methods::SESSION_STOP)?;
        self.ensure_session_loaded(&params.session_id)?;
        let turn_id = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&params.session_id)
            .and_then(|state| state.active_turn.clone());
        let stopped = if let Some(turn_id) = turn_id.as_deref() {
            let result = self.turn_cancel(json!({
                "session_id": &params.session_id,
                "turn_id": turn_id
            }))?;
            result["cancelled"].as_bool().unwrap_or(false)
        } else {
            false
        };
        to_value(SessionStopResult {
            session_id: params.session_id,
            stopped,
            turn_id,
        })
    }

    fn session_cd(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionCdParams = parse_params(params, methods::SESSION_CD)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        if self.session_busy(&session_id) {
            return Err(rpc_error(
                error_codes::TURN_IN_PROGRESS,
                "cannot change workspace while the session is running",
            ));
        }
        let current = self.session_workspace(&session_id)?;
        let requested = params.path.trim().trim_matches(['"', '\'']);
        if requested.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "workspace path must not be empty",
            ));
        }
        let requested = expand_user_path(requested)
            .map_err(|message| rpc_error(error_codes::INVALID_PARAMS, message))?;
        let candidate = if requested.is_absolute() {
            requested
        } else {
            current.join(requested)
        };
        let workspace = dunce::canonicalize(&candidate).map_err(|error| {
            rpc_error(
                error_codes::INVALID_PARAMS,
                format!("workspace path is not accessible: {error}"),
            )
        })?;
        if !workspace.is_dir() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "workspace path must be a directory",
            ));
        }
        let workspace_text = workspace.to_string_lossy().into_owned();
        let meta = self
            .store
            .set_workspace(&session_id, &workspace_text)
            .map_err(store_error)?;
        if let Some(state) = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get_mut(&session_id)
        {
            state.meta = meta;
        }
        self.mcp_sessions.remove(&session_id);
        to_value(SessionCdResult {
            session_id,
            workspace: workspace_text,
        })
    }

    fn session_rename(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionRenameParams = parse_params(params, methods::SESSION_RENAME)?;
        if self
            .store
            .load(&params.session_id)
            .map_err(store_error)?
            .meta
            .kind
            == kl_protocol::SessionKind::Side
        {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "side conversations cannot be renamed",
            ));
        }
        if self.session_busy(&params.session_id) {
            return Err(rpc_error(
                error_codes::TURN_IN_PROGRESS,
                "cannot rename a running session",
            ));
        }
        let meta = self
            .store
            .rename(&params.session_id, &params.name)
            .map_err(store_error)?;
        let info = session_info(
            &meta,
            meta.message_count,
            self.config.agent.reasoning_effort.as_str(),
        );
        if let Some(state) = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get_mut(&params.session_id)
        {
            state.meta = meta;
        }
        to_value(info)
    }

    fn session_attachment_put(&self, params: Value) -> Result<Value, RpcError> {
        let params: SessionAttachmentPutParams =
            parse_params(params, methods::SESSION_ATTACHMENT_PUT)?;
        let name = params.name.trim();
        if name.is_empty() || name.chars().count() > 255 {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "attachment name must be 1-255 characters",
            ));
        }
        let media_type = normalized_media_type(&params.media_type);
        let kind = classify_attachment(&media_type).ok_or_else(|| {
            rpc_error(
                error_codes::INVALID_PARAMS,
                format!("unsupported attachment media type: {}", params.media_type),
            )
        })?;
        let bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            params.data_base64.trim(),
        )
        .map_err(|error| {
            rpc_error(
                error_codes::INVALID_PARAMS,
                format!("invalid attachment base64: {error}"),
            )
        })?;
        match kind {
            AttachmentKind::Image => {
                if bytes.len() > MAX_IMAGE_ATTACHMENT_BYTES {
                    return Err(rpc_error(
                        error_codes::INVALID_PARAMS,
                        format!(
                            "image attachment exceeds {} bytes",
                            MAX_IMAGE_ATTACHMENT_BYTES
                        ),
                    ));
                }
            }
            AttachmentKind::Text => validate_text_attachment(&bytes)?,
        }
        let attachment = self
            .store
            .put_attachment(&params.session_id, name, &media_type, kind, &bytes)
            .map_err(store_error)?;
        to_value(SessionAttachmentPutResult { attachment })
    }

    fn prepare_turn_attachments(
        &self,
        session_id: &str,
        attachment_ids: &[String],
    ) -> Result<PreparedTurnAttachments, RpcError> {
        if attachment_ids.len() > MAX_TURN_ATTACHMENTS {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                format!("at most {MAX_TURN_ATTACHMENTS} attachments are allowed per turn"),
            ));
        }
        for (index, id) in attachment_ids.iter().enumerate() {
            if attachment_ids[..index].contains(id) {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("duplicate attachment id: {id}"),
                ));
            }
        }
        let mut prepared = PreparedTurnAttachments::default();
        let mut image_bytes = 0usize;
        for attachment_id in attachment_ids {
            let (attachment, bytes) = self
                .store
                .read_attachment(session_id, attachment_id)
                .map_err(store_error)?;
            match attachment.kind {
                AttachmentKind::Text => {
                    let text = String::from_utf8(bytes).map_err(|_| {
                        rpc_error(
                            error_codes::INVALID_PARAMS,
                            format!("text attachment is not valid UTF-8: {}", attachment.name),
                        )
                    })?;
                    if text.chars().count() > MAX_TEXT_ATTACHMENT_CHARS {
                        return Err(rpc_error(
                            error_codes::INVALID_PARAMS,
                            format!(
                                "text attachment exceeds {MAX_TEXT_ATTACHMENT_CHARS} characters: {}",
                                attachment.name
                            ),
                        ));
                    }
                    if !prepared.text.is_empty() {
                        prepared.text.push_str("\n\n");
                    }
                    prepared.text.push_str(&format!(
                        "Attachment `{}` ({}):\n{}",
                        attachment.name, attachment.media_type, text
                    ));
                }
                AttachmentKind::Image => {
                    image_bytes = image_bytes.saturating_add(bytes.len());
                    if image_bytes > MAX_IMAGE_ATTACHMENT_BYTES {
                        return Err(rpc_error(
                            error_codes::INVALID_PARAMS,
                            format!(
                                "image attachments exceed {MAX_IMAGE_ATTACHMENT_BYTES} bytes in one turn"
                            ),
                        ));
                    }
                    prepared.images.push(ContentPart::Image(ImageAttachment {
                        attachment_id: attachment.attachment_id.clone(),
                        name: attachment.name.clone(),
                        media_type: attachment.media_type.clone(),
                        byte_len: attachment.byte_len,
                    }));
                    if !prepared.image_notes.is_empty() {
                        prepared.image_notes.push('\n');
                    }
                    prepared.image_notes.push_str(&format!(
                        "[image attachment: {} ({})]",
                        attachment.name, attachment.media_type
                    ));
                }
            }
            prepared.refs.push(attachment);
        }
        Ok(prepared)
    }

    fn ensure_session_supports_images(
        &self,
        session_id: &str,
        has_images: bool,
    ) -> Result<(), RpcError> {
        if !has_images {
            return Ok(());
        }
        let (provider, model) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            (state.meta.provider.clone(), state.meta.model.clone())
        };
        let (_, metadata) = self
            .router
            .get(
                (!provider.is_empty()).then_some(provider.as_str()),
                (!model.is_empty()).then_some(model.as_str()),
            )
            .map_err(provider_error)?;
        ensure_images_supported(&metadata)
    }

    fn session_status(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionStatusParams = parse_params(params, methods::SESSION_STATUS)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        let (
            workspace,
            provider,
            model,
            turn_active,
            turn_state,
            reasoning_effort,
            name,
            context_used_tokens,
            goal,
        ) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            (
                state.meta.workspace.clone(),
                state.meta.provider.clone(),
                state.meta.model.clone(),
                state.active_turn.is_some(),
                state.meta.turn_state.clone(),
                state
                    .meta
                    .reasoning_effort
                    .clone()
                    .unwrap_or_else(|| self.config.agent.reasoning_effort.as_str().to_owned()),
                state.meta.name.clone(),
                estimate_conversation_tokens(
                    &state.messages[state.context_start.min(state.messages.len())..],
                ),
                state.goal.clone(),
            )
        };
        let (_, metadata) = self
            .router
            .get(Some(&provider), Some(&model))
            .map_err(provider_error)?;
        let effective_context_budget_tokens = effective_context_budget(&metadata);
        let context_remaining_tokens =
            effective_context_budget_tokens.saturating_sub(context_used_tokens);
        let rollout_path = self
            .store
            .stored_path(&session_id)
            .ok()
            .map(|path| path.display().to_string());
        to_value(SessionStatusResult {
            session_id,
            workspace,
            provider,
            model,
            context_window: metadata.context_window,
            compact_threshold: metadata.compact_threshold,
            max_output_tokens: metadata.max_output_tokens,
            turn_active,
            context_used_tokens,
            context_remaining_tokens,
            effective_context_budget_tokens,
            turn_state,
            reasoning_effort,
            reasoning_efforts: metadata
                .reasoning_efforts
                .iter()
                .filter_map(|effort| ReasoningEffort::parse(effort))
                .filter(|effort| {
                    *effort != ReasoningEffort::Persistent
                        || supports_persistent_effort(metadata.protocol)
                })
                .collect(),
            name,
            rollout_path,
            goal,
            approval_mode: self.config.agent.approval_mode,
            sandbox: self.sandbox_summary(),
        })
    }

    fn session_context(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionContextParams = parse_params(params, methods::SESSION_CONTEXT)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        let (
            workspace,
            provider,
            model,
            reasoning_effort,
            active_messages,
            window_messages,
            history_messages,
            context_start,
        ) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            let context_start = state.context_start.min(state.messages.len());
            let active_messages = state.messages[context_start..].to_vec();
            (
                state.meta.workspace.clone(),
                state.meta.provider.clone(),
                state.meta.model.clone(),
                state
                    .meta
                    .reasoning_effort
                    .clone()
                    .unwrap_or_else(|| self.config.agent.reasoning_effort.as_str().to_owned()),
                active_messages,
                state.messages.len().saturating_sub(context_start),
                state.messages.len(),
                context_start,
            )
        };
        let (_, mut metadata) = self
            .router
            .get(Some(&provider), Some(&model))
            .map_err(provider_error)?;
        metadata.reasoning_effort = Some(reasoning_effort);
        let effective_context_budget_tokens = effective_context_budget(&metadata);
        let context_used_tokens = estimate_conversation_tokens(&active_messages);
        let context_remaining_tokens =
            effective_context_budget_tokens.saturating_sub(context_used_tokens);
        self.ensure_session_mcp(&session_id, Path::new(&workspace));
        let (_, sources) = self.assemble_context(&session_id, &workspace, &metadata, false);
        to_value(SessionContextResult {
            session_id,
            workspace,
            provider,
            model,
            context_window: metadata.context_window,
            compact_threshold: metadata.compact_threshold,
            max_output_tokens: metadata.max_output_tokens,
            effective_context_budget_tokens,
            context_used_tokens,
            context_remaining_tokens,
            window_messages,
            history_messages,
            context_start,
            sources,
        })
    }

    fn session_new_context(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionNewContextParams = parse_params(params, methods::SESSION_NEW_CONTEXT)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        let (workspace, active) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            (state.meta.workspace.clone(), state.active_turn.clone())
        };
        if let Some(active) = active {
            return Err(rpc_error(
                error_codes::TURN_IN_PROGRESS,
                format!("turn already running: {active}"),
            ));
        }
        let hook_context =
            self.run_session_start_hook(&session_id, Path::new(&workspace), "clear")?;
        let clear_hook_prompts = hook_context.additional_context.clone();
        let (window_messages_before, preserved_messages, context_start) = {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get_mut(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            if let Some(active) = &state.active_turn {
                return Err(rpc_error(
                    error_codes::TURN_IN_PROGRESS,
                    format!("turn already running: {active}"),
                ));
            }
            let previous_start = state.context_start.min(state.messages.len());
            let previous_hook_context = state.hook_context.clone();
            let window_messages_before = state.messages.len().saturating_sub(previous_start);
            let preserved_messages = state.messages.len();
            state.context_start = preserved_messages;
            state.hook_context = hook_context;
            let data = session_data(state);
            if let Err(error) = self.store.save(&data) {
                state.context_start = previous_start;
                state.hook_context = previous_hook_context;
                return Err(store_error(error));
            }
            (
                window_messages_before,
                preserved_messages,
                state.context_start,
            )
        };
        let _ = self.hub.emit(
            &session_id,
            CoreEvent::ContextWindowReset {
                turn_id: None,
                window_messages_before,
                window_messages_after: 0,
                preserved_messages,
                context_start,
            },
        );
        if !clear_hook_prompts.is_empty() {
            let _ = self.hub.emit(
                &session_id,
                CoreEvent::HookPrompt {
                    turn_id: None,
                    fragments: clear_hook_prompts,
                },
            );
        }
        to_value(SessionNewContextResult {
            session_id,
            window_messages_before,
            window_messages_after: 0,
            preserved_messages,
            context_start,
        })
    }

    fn session_compact(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionCompactParams = parse_params(params, methods::SESSION_COMPACT)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        let (messages, metadata) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            if let Some(active) = &state.active_turn {
                return Err(rpc_error(
                    error_codes::TURN_IN_PROGRESS,
                    format!("turn already running: {active}"),
                ));
            }
            let (provider, metadata) = self
                .router
                .get(Some(&state.meta.provider), Some(&state.meta.model))
                .map_err(provider_error)?;
            let policy = Arc::new(
                PolicyEngine::new(
                    PathBuf::from(&state.meta.workspace),
                    self.effective_policy_config_for(Path::new(&state.meta.workspace)),
                )
                .map_err(|error| rpc_error(error_codes::INVALID_PARAMS, error.to_string()))?,
            );
            let agent = Agent::new(
                provider,
                metadata.clone(),
                self.tools.clone(),
                policy,
                self.sandbox.clone(),
                self.audit.clone(),
                AgentConfig {
                    max_iterations: self.config.agent.max_iterations.max(1),
                    max_tool_calls_per_turn: 32,
                    max_tool_output_bytes: self.config.agent.max_tool_output_bytes,
                    command_timeout: Duration::from_secs(
                        self.config.agent.command_timeout_secs.max(1),
                    ),
                    max_total_tokens: 0,
                    tool_access: self.tool_access(),
                    plan_mode: false,
                    project_doc_max_bytes: self.config.agent.project_doc_max_bytes,
                    project_doc_fallback_filenames: self
                        .config
                        .agent
                        .project_doc_fallback_filenames
                        .clone(),
                    project_root_markers: self.config.agent.project_root_markers.clone(),
                },
            )
            .with_prompt_cache_key(prompt_cache_key_for_meta(&state.meta));
            let context_start = state.context_start.min(state.messages.len());
            let compacted = agent
                .compact_history(&state.messages[context_start..])
                .map_err(|error| {
                    rpc_error(
                        error_codes::INVALID_PARAMS,
                        format!("cannot compact session: {error}"),
                    )
                })?;
            (compacted, metadata)
        };
        let omitted_messages = messages.omitted_messages;
        let estimated_tokens = messages.estimated_tokens;
        let summary_used = messages.summary_used;
        let summary = messages.summary.clone();
        let history = messages.history;
        {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get_mut(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            if let Some(active) = &state.active_turn {
                return Err(rpc_error(
                    error_codes::TURN_IN_PROGRESS,
                    format!("turn already running: {active}"),
                ));
            }
            let prefix_len = state.context_start.min(state.messages.len());
            let mut messages = state.messages[..prefix_len].to_vec();
            messages.extend(history);
            let data = SessionData {
                meta: state.meta.clone(),
                messages: messages
                    .iter()
                    .map(|message| serde_json::to_value(message).unwrap_or(Value::Null))
                    .collect(),
                context_start: prefix_len,
                approval_rules: state.approval_rules.clone(),
                queued_turns: state.queue.iter().cloned().collect(),
                goal: state.goal.clone(),
                discovered_tools: discovered_tool_values(&state.discovered_tools),
                permission_grants: state.permission_grants.clone(),
            };
            self.store.save(&data).map_err(store_error)?;
            state.messages = messages;
            state.context_start = prefix_len;
        }
        let _ = self.hub.emit(
            &session_id,
            CoreEvent::ContextCompacted {
                trigger: "session.compact".to_owned(),
                omitted_messages,
                estimated_tokens,
                summary_used,
                summary,
            },
        );
        to_value(SessionCompactResult {
            omitted_messages,
            estimated_tokens,
            context_window: metadata.context_window,
            compact_threshold: metadata.compact_threshold,
        })
    }

    fn session_recap(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionRecapParams = parse_params(params, methods::SESSION_RECAP)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        let (messages, workspace, provider, metadata, prompt_cache_key) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            if let Some(active) = &state.active_turn {
                return Err(rpc_error(
                    error_codes::TURN_IN_PROGRESS,
                    format!("turn already running: {active}"),
                ));
            }
            if state.messages.is_empty() {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    "session has no conversation to recap",
                ));
            }
            let (provider, metadata) = self
                .router
                .get(Some(&state.meta.provider), Some(&state.meta.model))
                .map_err(provider_error)?;
            check_provider_available(provider.as_ref())?;
            (
                state.messages.clone(),
                state.meta.workspace.clone(),
                provider,
                metadata,
                prompt_cache_key_for_meta(&state.meta),
            )
        };
        let policy = Arc::new(
            PolicyEngine::new(
                PathBuf::from(&workspace),
                self.effective_policy_config_for(Path::new(&workspace)),
            )
            .map_err(|error| rpc_error(error_codes::INVALID_PARAMS, error.to_string()))?,
        );
        let agent = Agent::new(
            provider,
            metadata.clone(),
            self.tools.clone(),
            policy,
            self.sandbox.clone(),
            self.audit.clone(),
            AgentConfig {
                max_iterations: self.config.agent.max_iterations.max(1),
                max_tool_calls_per_turn: 32,
                max_tool_output_bytes: self.config.agent.max_tool_output_bytes,
                command_timeout: Duration::from_secs(self.config.agent.command_timeout_secs.max(1)),
                max_total_tokens: 0,
                tool_access: self.tool_access(),
                plan_mode: false,
                project_doc_max_bytes: self.config.agent.project_doc_max_bytes,
                project_doc_fallback_filenames: self
                    .config
                    .agent
                    .project_doc_fallback_filenames
                    .clone(),
                project_root_markers: self.config.agent.project_root_markers.clone(),
            },
        )
        .with_prompt_cache_key(prompt_cache_key);
        let summary = match agent.recap_history(&messages) {
            Ok(summary) => summary,
            Err(AgentError::Provider(error)) => return Err(provider_error(error)),
            Err(error) => {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("cannot recap session: {error}"),
                ));
            }
        };
        to_value(SessionRecapResult {
            summary,
            messages: messages.len(),
            provider: metadata.provider,
            model: metadata.model,
        })
    }

    fn session_goal_get(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionGoalGetParams = parse_params(params, methods::SESSION_GOAL_GET)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        let goal = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&session_id)
            .and_then(|state| state.goal.clone());
        to_value(SessionGoalGetResult { goal })
    }

    fn session_goal_set(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionGoalSetParams = parse_params(params, methods::SESSION_GOAL_SET)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        if self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&session_id)
            .is_some_and(|state| state.meta.kind == kl_protocol::SessionKind::Side)
        {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "goals are unavailable in side conversations",
            ));
        }
        if let Some(objective) = &params.objective {
            if objective.trim().is_empty() {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    "goal objective must not be empty",
                ));
            }
            if objective.trim().len() > goal::MAX_GOAL_OBJECTIVE_BYTES {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!(
                        "goal objective must be at most {} bytes",
                        goal::MAX_GOAL_OBJECTIVE_BYTES
                    ),
                ));
            }
        }
        if params.objective.is_none()
            && params.status.is_none()
            && params.token_budget.is_none()
            && !params.clear_token_budget
        {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "goal set requires an objective, status, or token budget change",
            ));
        }
        if params.token_budget == Some(0) {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "goal token_budget must be greater than zero",
            ));
        }

        let now = unix_ms().max(0) as u64;
        let (mut goal, should_continue) = {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get_mut(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            let previous_goal = state.goal.clone();
            let previous_started = state.goal_turn_started;
            if let Some(objective) = &params.objective {
                if let Some(goal) = state.goal.as_mut() {
                    goal.objective = objective.trim().to_owned();
                    if let Some(status) = params.status {
                        goal.status = status;
                    }
                    if params.clear_token_budget {
                        goal.token_budget = None;
                    } else if let Some(budget) = params.token_budget {
                        goal.token_budget = Some(budget);
                    }
                    goal.updated_at_unix_ms = now;
                } else {
                    state.goal = Some(SessionGoal {
                        objective: objective.trim().to_owned(),
                        status: params.status.unwrap_or(GoalStatus::Active),
                        token_budget: params.token_budget,
                        tokens_used: 0,
                        time_used_seconds: 0,
                        created_at_unix_ms: now,
                        updated_at_unix_ms: now,
                    });
                }
            } else {
                let goal = state.goal.as_mut().ok_or_else(|| {
                    rpc_error(
                        error_codes::INVALID_PARAMS,
                        "no goal is set; provide an objective to create one",
                    )
                })?;
                if let Some(status) = params.status {
                    goal.status = status;
                }
                if params.clear_token_budget {
                    goal.token_budget = None;
                } else if let Some(budget) = params.token_budget {
                    goal.token_budget = Some(budget);
                }
                goal.updated_at_unix_ms = now;
            }

            let mut active = state
                .goal
                .as_ref()
                .is_some_and(|goal| goal.status == GoalStatus::Active);
            if active && state.goal.as_ref().is_some_and(goal::budget_exhausted) {
                if let Some(goal) = state.goal.as_mut() {
                    goal.status = GoalStatus::BudgetLimited;
                    goal.updated_at_unix_ms = now;
                }
                active = false;
            }
            if active && state.active_turn.is_some() && state.goal_turn_started.is_none() {
                state.goal_turn_started = Some(Instant::now());
            }
            if !active && state.active_turn.is_none() {
                state.goal_turn_started = None;
            }
            let should_continue = active && state.active_turn.is_none() && state.queue.is_empty();
            if should_continue {
                state.goal_turn_started = Some(Instant::now());
            }
            if let Err(error) = self.store.save(&session_data(state)) {
                state.goal = previous_goal;
                state.goal_turn_started = previous_started;
                return Err(store_error(error));
            }
            (
                state.goal.clone().expect("goal was set above"),
                should_continue,
            )
        };

        self.goal_runtime
            .emit_update(&session_id, Some(goal.clone()));
        if should_continue {
            let prompt = goal::continuation_prompt(&goal);
            if self
                .turn_start_internal(json!({
                    "session_id": session_id,
                    "prompt": prompt,
                }))
                .is_err()
            {
                goal = self.set_goal_status(&session_id, GoalStatus::Blocked)?;
            }
        }
        to_value(SessionGoalSetResult { goal })
    }

    fn session_goal_clear(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SessionGoalClearParams = parse_params(params, methods::SESSION_GOAL_CLEAR)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        self.ensure_session_loaded(&session_id)?;
        if self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&session_id)
            .is_some_and(|state| state.meta.kind == kl_protocol::SessionKind::Side)
        {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "goals are unavailable in side conversations",
            ));
        }
        let cleared = {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get_mut(&session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            let previous_goal = state.goal.take();
            let previous_started = state.goal_turn_started.take();
            if let Err(error) = self.store.save(&session_data(state)) {
                state.goal = previous_goal;
                state.goal_turn_started = previous_started;
                return Err(store_error(error));
            }
            previous_goal.is_some()
        };
        if cleared {
            self.goal_runtime.emit_update(&session_id, None);
        }
        to_value(SessionGoalClearResult { cleared })
    }

    fn set_goal_status(
        &mut self,
        session_id: &str,
        status: GoalStatus,
    ) -> Result<SessionGoal, RpcError> {
        let goal = {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get_mut(session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })?;
            let previous = state.goal.clone();
            let previous_started = state.goal_turn_started;
            let Some(goal) = state.goal.as_mut() else {
                return Err(rpc_error(error_codes::INVALID_PARAMS, "no goal is set"));
            };
            goal.status = if status == GoalStatus::Active && goal::budget_exhausted(goal) {
                GoalStatus::BudgetLimited
            } else {
                status
            };
            goal.updated_at_unix_ms = unix_ms().max(0) as u64;
            let next_status = goal.status;
            if next_status != GoalStatus::Active && state.active_turn.is_none() {
                state.goal_turn_started = None;
            }
            if let Err(error) = self.store.save(&session_data(state)) {
                state.goal = previous;
                state.goal_turn_started = previous_started;
                return Err(store_error(error));
            }
            state.goal.clone().expect("goal was checked above")
        };
        self.goal_runtime
            .emit_update(session_id, Some(goal.clone()));
        Ok(goal)
    }

    /// Validates a rewind target and maps it onto the retained messages.
    fn rewind_plan(&self, session_id: &str, from_seq: u64) -> Result<RewindPlan, RpcError> {
        let events = self.store.read_events(session_id).map_err(store_error)?;
        let events = events
            .into_iter()
            .map(|stored| StoredSessionEvent {
                seq: stored.seq,
                at: stored.at,
                event: stored.event,
            })
            .collect::<Vec<_>>();
        let live = live_events(events);
        let user_events: Vec<u64> = live
            .iter()
            .filter(|stored| matches!(stored.event, CoreEvent::UserMessage { .. }))
            .map(|stored| stored.seq)
            .collect();
        if !user_events.contains(&from_seq) {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "rewind_from_seq must be a live user.message event",
            ));
        }
        Ok(RewindPlan {
            from_seq,
            user_events,
        })
    }

    fn resolve_session_id(&self, requested: Option<&str>) -> Result<String, RpcError> {
        if let Some(session_id) = requested.filter(|session_id| !session_id.is_empty()) {
            return Ok(session_id.to_owned());
        }
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(session_id) = &self.current_session {
            if sessions.contains_key(session_id) {
                return Ok(session_id.clone());
            }
        }
        if let Some((session_id, _)) = sessions
            .iter()
            .filter(|(_, state)| state.active_turn.is_some())
            .max_by_key(|(_, state)| &state.meta.updated_at)
        {
            return Ok(session_id.clone());
        }
        if let Some((session_id, _)) = sessions
            .iter()
            .max_by_key(|(_, state)| &state.meta.updated_at)
        {
            return Ok(session_id.clone());
        }
        Err(rpc_error(
            error_codes::SESSION_NOT_FOUND,
            "no active session",
        ))
    }

    fn ensure_session_loaded(&mut self, session_id: &str) -> Result<(), RpcError> {
        let loaded = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains_key(session_id);
        if loaded {
            self.current_session = Some(session_id.to_owned());
            return Ok(());
        }
        self.session_resume_inner(json!({ "session_id": session_id }), false)
            .map(|_| ())
    }

    fn run_session_start_hook(
        &self,
        session_id: &str,
        workspace: &Path,
        source: &str,
    ) -> Result<hooks::HookOutput, RpcError> {
        let Some(runner) = &self.hooks else {
            return Ok(hooks::HookOutput::default());
        };
        let output = runner
            .run_session_start(session_id, source, workspace)
            .map_err(|error| {
                rpc_error(
                    error_codes::INTERNAL_ERROR,
                    format!("session start hook failed: {error}"),
                )
            })?;
        if output.blocked {
            return Err(rpc_error(
                error_codes::POLICY_DENIED,
                format!(
                    "session start hook blocked: {}",
                    output
                        .reason
                        .as_deref()
                        .unwrap_or("blocked without a reason")
                ),
            ));
        }
        Ok(output)
    }

    fn session_workspace(&mut self, session_id: &str) -> Result<PathBuf, RpcError> {
        self.ensure_session_loaded(session_id)?;
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(session_id)
            .map(|state| PathBuf::from(&state.meta.workspace))
            .ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {session_id}"),
                )
            })
    }

    fn turn_start(&mut self, params: Value) -> Result<Value, RpcError> {
        self.turn_start_with(params, false)
    }

    fn turn_start_internal(&mut self, params: Value) -> Result<Value, RpcError> {
        self.turn_start_with(params, true)
    }

    fn turn_start_with(&mut self, params: Value, internal: bool) -> Result<Value, RpcError> {
        let params: TurnStartParams = parse_params(params, "turn.start")?;
        let output_schema = params.output_schema.clone();
        let prompt_cache_ttl = params.prompt_cache_ttl;
        if output_schema
            .as_ref()
            .is_some_and(|schema| !schema.is_object())
        {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "output_schema must be a JSON object",
            ));
        }
        if let Some(agent) = params.agent.as_deref() {
            if agents::find(&self.agent_profiles, agent).is_none() {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("unknown agent preset: {agent}"),
                ));
            }
        }
        self.ensure_session_loaded(&params.session_id)?;
        let session_kind = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&params.session_id)
            .map(|state| state.meta.kind)
            .unwrap_or_default();
        let is_subagent = session_kind == kl_protocol::SessionKind::Subagent;
        let is_side = session_kind == kl_protocol::SessionKind::Side;
        let mut quality = match params.quality.as_deref() {
            Some(raw) => QualityMode::parse(raw).ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("unknown quality mode: {raw}"),
                )
            })?,
            None => self.config.agent.quality,
        };
        let default_agent = if is_subagent {
            AgentPreset::Explore.as_str()
        } else if quality == QualityMode::Deep && !is_side {
            agents::DEEP_ID
        } else {
            AgentPreset::Build.as_str()
        };
        let requested_agent = if is_subagent {
            default_agent
        } else if is_side {
            AgentPreset::Build.as_str()
        } else {
            params.agent.as_deref().unwrap_or(default_agent)
        };
        let profile = agents::find(&self.agent_profiles, requested_agent)
            .cloned()
            .ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("unknown agent preset: {requested_agent}"),
                )
            })?;
        if profile.id == agents::DEEP_ID {
            quality = QualityMode::Deep;
        }
        let is_deep = !is_subagent && !is_side && profile.id == agents::DEEP_ID;
        if is_deep && output_schema.is_some() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "output_schema is not supported with deep mode",
            ));
        }
        let turn_id = uuid::Uuid::new_v4().to_string();

        self.threads.retain(|handle| !handle.is_finished());

        let prepared_attachments =
            self.prepare_turn_attachments(&params.session_id, &params.attachment_ids)?;

        let rewind = match params.rewind_from_seq {
            Some(from_seq) => Some(self.rewind_plan(&params.session_id, from_seq)?),
            None => None,
        };

        let (
            metadata,
            workspace,
            history,
            provider,
            rewound_messages,
            before_rewind,
            policy,
            discovered_tools,
            parent_session_id,
            prompt_cache_key,
        ) = {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get_mut(&params.session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {}", params.session_id),
                )
            })?;
            if state.meta.kind == kl_protocol::SessionKind::Subagent
                && state.meta.status.as_deref() == Some("closed")
            {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    "subagent is closed; resume it before starting a turn",
                ));
            }
            if let Some(active) = &state.active_turn {
                return Err(rpc_error(
                    error_codes::TURN_IN_PROGRESS,
                    format!("turn already running: {active}"),
                ));
            }
            let previous_effort = state.meta.reasoning_effort.clone();
            let provider_id = params
                .provider
                .clone()
                .or_else(|| profile.provider.clone())
                .unwrap_or_else(|| state.meta.provider.clone());
            let requested_model = params
                .model
                .clone()
                .or_else(|| profile.model.clone())
                .or_else(|| (provider_id == state.meta.provider).then(|| state.meta.model.clone()));
            let (provider, mut metadata) = self
                .router
                .get(Some(&provider_id), requested_model.as_deref())
                .map_err(provider_error)?;
            check_provider_available(provider.as_ref())?;
            if !prepared_attachments.images.is_empty() {
                ensure_images_supported(&metadata)?;
            }
            if prompt_cache_ttl.is_some()
                && (metadata.protocol != Protocol::OpenAiResponses
                    || !metadata.capabilities().prompt_cache)
            {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    "prompt_cache_ttl requires an OpenAI Responses route with prompt_cache",
                ));
            }
            let requested_effort = params
                .reasoning_effort
                .clone()
                .or_else(|| if internal { previous_effort } else { None });
            if let Some(effort) = requested_effort.as_deref() {
                let effort = effort.trim();
                if !effort.is_empty() && !effort.eq_ignore_ascii_case("default") {
                    if effort.eq_ignore_ascii_case("persistent")
                        && !supports_persistent_effort(metadata.protocol)
                    {
                        return Err(rpc_error(
                            error_codes::INVALID_PARAMS,
                            "persistent reasoning effort is not supported by this protocol",
                        ));
                    }
                    if !metadata.reasoning_efforts.is_empty()
                        && !metadata
                            .reasoning_efforts
                            .iter()
                            .any(|level| level.eq_ignore_ascii_case(effort))
                    {
                        return Err(rpc_error(
                            error_codes::INVALID_PARAMS,
                            format!("unsupported reasoning effort: {effort}"),
                        ));
                    }
                    metadata.reasoning_effort = Some(effort.to_owned());
                }
            }
            let workspace = state.meta.workspace.clone();
            // Build the policy before claiming the turn so a bad workspace
            // cannot leave active_turn set.
            let policy = Arc::new(
                PolicyEngine::new(
                    PathBuf::from(&workspace),
                    self.effective_policy_config_for(Path::new(&workspace)),
                )
                .map_err(|error| rpc_error(error_codes::INVALID_PARAMS, error.to_string()))?,
            );
            for grant in &state.permission_grants {
                let _ = kl_tools::permissions::apply_permission_profile(&policy, grant);
            }
            let before_rewind = rewind.as_ref().map(|_| {
                (
                    state.messages.clone(),
                    state.meta.clone(),
                    state.context_start,
                )
            });
            let rewound_messages = match &rewind {
                Some(plan) => {
                    let (truncated, cut) = plan.truncate(&state.messages)?;
                    state.messages = truncated;
                    state.context_start = state.context_start.min(cut);
                    Some(state.messages.clone())
                }
                None => None,
            };
            state.active_turn = Some(turn_id.clone());
            state.meta.provider = metadata.provider.clone();
            state.meta.model = metadata.model.clone();
            state.meta.reasoning_effort = metadata.reasoning_effort.clone();
            if state
                .goal
                .as_ref()
                .is_some_and(|goal| goal.status == GoalStatus::Active)
                && state.goal_turn_started.is_none()
            {
                state.goal_turn_started = Some(Instant::now());
            }
            (
                metadata,
                workspace,
                state.messages[state.context_start.min(state.messages.len())..].to_vec(),
                provider,
                rewound_messages,
                before_rewind,
                policy,
                state.discovered_tools.clone(),
                state.meta.parent_session_id.clone(),
                prompt_cache_key_for_meta(&state.meta),
            )
        };

        if let (Some(plan), Some(messages)) = (&rewind, &rewound_messages) {
            let data = {
                let sessions = self
                    .sessions
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let state = sessions.get(&params.session_id).ok_or_else(|| {
                    rpc_error(
                        error_codes::SESSION_NOT_FOUND,
                        format!("session not found: {}", params.session_id),
                    )
                })?;
                SessionData {
                    meta: state.meta.clone(),
                    messages: messages
                        .iter()
                        .map(|message| serde_json::to_value(message).unwrap_or(Value::Null))
                        .collect(),
                    context_start: state.context_start,
                    approval_rules: state.approval_rules.clone(),
                    queued_turns: state.queue.iter().cloned().collect(),
                    goal: state.goal.clone(),
                    discovered_tools: discovered_tool_values(&state.discovered_tools),
                    permission_grants: state.permission_grants.clone(),
                }
            };
            if let Err(error) = self.store.save(&data) {
                let mut sessions = self
                    .sessions
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if let Some(state) = sessions.get_mut(&params.session_id) {
                    state.active_turn = None;
                    if let Some((messages, meta, context_start)) = before_rewind.clone() {
                        state.messages = messages;
                        state.meta = meta;
                        state.context_start = context_start;
                    }
                }
                return Err(store_error(error));
            }
            let marker_before = self.store.last_seq(&params.session_id).ok();
            if let Err(error) = self.hub.emit(
                &params.session_id,
                CoreEvent::ConversationRewound {
                    from_seq: plan.from_seq,
                },
            ) {
                // Best-effort rollback: only undo the truncation when the marker
                // did not reach disk. A failed last_seq probe is treated as
                // "marker may be durable" so the rollout is never rewritten twice.
                let marker_persisted =
                    match (marker_before, self.store.last_seq(&params.session_id)) {
                        (Some(before), Ok(after)) => after > before,
                        _ => true,
                    };
                if !marker_persisted {
                    if let Some((messages, meta, context_start)) = before_rewind.clone() {
                        let persisted = self
                            .sessions
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .get(&params.session_id)
                            .map(|state| {
                                (
                                    state.approval_rules.clone(),
                                    state.queue.iter().cloned().collect::<Vec<_>>(),
                                    state.goal.clone(),
                                    discovered_tool_values(&state.discovered_tools),
                                    state.permission_grants.clone(),
                                )
                            });
                        if let Some((
                            approval_rules,
                            queued_turns,
                            goal,
                            discovered_tools,
                            permission_grants,
                        )) = persisted
                        {
                            let data = SessionData {
                                meta: meta.clone(),
                                messages: messages
                                    .iter()
                                    .map(|message| {
                                        serde_json::to_value(message).unwrap_or(Value::Null)
                                    })
                                    .collect(),
                                context_start,
                                approval_rules,
                                queued_turns,
                                goal,
                                discovered_tools,
                                permission_grants,
                            };
                            match self.store.save(&data) {
                                Ok(()) => {
                                    let mut sessions = self
                                        .sessions
                                        .lock()
                                        .unwrap_or_else(|error| error.into_inner());
                                    if let Some(state) = sessions.get_mut(&params.session_id) {
                                        state.messages = messages;
                                        state.meta = meta;
                                        state.context_start = context_start;
                                    }
                                }
                                Err(save_error) => eprintln!(
                                    "rewind rollback failed for {}: {save_error}",
                                    params.session_id
                                ),
                            }
                        }
                    }
                }
                let mut sessions = self
                    .sessions
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if let Some(state) = sessions.get_mut(&params.session_id) {
                    state.active_turn = None;
                }
                return Err(rpc_error(error_codes::INTERNAL_ERROR, error));
            }
            let mut audit = AuditRecord::new(
                params.session_id.clone(),
                turn_id.clone(),
                turn_id.clone(),
                "session",
                "rewind",
                plan.from_seq.to_string(),
                "allow",
            );
            audit.actor = "client".to_owned();
            audit.ok = true;
            if let Err(error) = self.audit.record(&audit) {
                eprintln!("rewind audit failed for {}: {error}", params.session_id);
            }
        }

        if let Err(error) = set_turn_state(
            &self.sessions,
            &self.store,
            &params.session_id,
            TURN_STATE_WORKING,
        ) {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if let Some(state) = sessions.get_mut(&params.session_id) {
                state.active_turn = None;
            }
            return Err(store_error(error));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancels
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(turn_id.clone(), cancel.clone());

        let session_id = params.session_id;
        let structured_output_mode = output_schema.as_ref().map(|_| {
            if metadata.capabilities().structured_output {
                StructuredOutputMode::Native
            } else {
                StructuredOutputMode::Prompt
            }
        });
        let native_output_schema = if structured_output_mode == Some(StructuredOutputMode::Native) {
            output_schema.clone()
        } else {
            None
        };
        let mut prompt = params.prompt;
        if !prepared_attachments.text.is_empty() {
            prompt.push_str("\n\n");
            prompt.push_str(&prepared_attachments.text);
        }
        if !prepared_attachments.image_notes.is_empty() {
            prompt.push_str("\n\n");
            prompt.push_str(&prepared_attachments.image_notes);
        }
        let attachment_refs = prepared_attachments.refs;
        let image_parts = prepared_attachments.images;
        self.ensure_session_mcp(&session_id, Path::new(&workspace));
        let tools = self.tools_for_session(&session_id, is_subagent, is_side);
        let sessions = self.sessions.clone();
        let store = self.store.clone();
        let attachment_sink: Arc<dyn AttachmentSink> = Arc::new(CoreAttachmentSink {
            store: store.clone(),
        });
        let hub = self.hub.clone();
        let audit = self.audit.clone();
        let sandbox = self.sandbox.clone();
        let approvals = self.approvals.clone();
        let inputs = self.inputs.clone();
        let permissions = self.permission_requests.clone();
        let cancels = self.cancels.clone();
        let router = self.router.clone();
        let agent_settings = self.config.agent.clone();
        let global_tool_access = self.tool_access();
        let tool_access = if is_subagent {
            ToolAccess::ReadOnly
        } else {
            capped_tool_access(global_tool_access, profile.policy)
        };
        let agent_config = AgentConfig {
            max_iterations: profile
                .max_iterations
                .unwrap_or(self.config.agent.max_iterations)
                .max(1),
            max_tool_calls_per_turn: 32,
            max_tool_output_bytes: self.config.agent.max_tool_output_bytes,
            command_timeout: Duration::from_secs(self.config.agent.command_timeout_secs.max(1)),
            max_total_tokens: 0,
            tool_access,
            plan_mode: profile.id == AgentPreset::Plan.as_str()
                || matches!(self.config.agent.approval_mode, ApprovalMode::Plan),
            project_doc_max_bytes: self.config.agent.project_doc_max_bytes,
            project_doc_fallback_filenames: self
                .config
                .agent
                .project_doc_fallback_filenames
                .clone(),
            project_root_markers: self.config.agent.project_root_markers.clone(),
        };
        let steer_mailbox = (!is_deep).then(|| Arc::new(SteerMailbox::new()));
        if let Some(mailbox) = &steer_mailbox {
            self.steers
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .insert(turn_id.clone(), mailbox.clone());
        }
        let steers = self.steers.clone();
        let prompt_prefix = profile.prompt_prefix.clone();
        // Skills and memory are instructions, not user text: keeping them in the
        // system prompt leaves session titles derived from the raw prompt.
        let (system_extras, context_sources) =
            self.assemble_context(&session_id, &workspace, &metadata, true);
        let context_budget = effective_context_budget(&metadata);
        let mut system_prompt = match profile.system.clone() {
            Some(system) if system_extras.is_empty() => system,
            Some(system) => format!("{system_extras}\n\n{system}"),
            None => system_extras.clone(),
        };
        if is_subagent {
            system_prompt = format!("{SUBAGENT_MODE_INSTRUCTIONS}\n\n{system_prompt}");
        }
        if is_side {
            system_prompt = format!("{SIDE_CONVERSATION_POLICY}\n\n{system_prompt}");
        }
        if structured_output_mode == Some(StructuredOutputMode::Prompt)
            && let Some(schema) = &output_schema
        {
            let schema = serde_json::to_string(schema).unwrap_or_else(|_| "{}".to_owned());
            system_prompt.push_str(&format!(
                "\n\n<output_schema>\n{schema}\n</output_schema>\n\
                 Return only one JSON value that conforms to this schema. Do not wrap it in Markdown fences."
            ));
        }

        let thread_session = session_id.clone();
        let thread_turn = turn_id.clone();
        let thread_metadata = metadata.clone();
        let thread_output_schema = native_output_schema;
        let thread_prompt_cache_ttl = prompt_cache_ttl.map(|ttl| ttl.wire_value().to_owned());
        let thread_prompt_cache_key = prompt_cache_key;
        let thread_reasoning_summary = self
            .config
            .agent
            .reasoning_summary
            .wire_value()
            .map(str::to_owned);
        let thread_output_verbosity = self
            .config
            .agent
            .output_verbosity
            .wire_value()
            .map(str::to_owned);
        let thread_web_search = self.config.agent.web_search && self.config.agent.network_access;
        let thread_cancel = cancel.clone();
        let goal_runtime = self.goal_runtime.clone();
        let hook_runner = self.hooks.clone();
        let execpolicy_rules_path = self.context.home.join("rules").join("default.rules");
        let handle = thread::spawn(move || {
            let mut history = history;
            let mut current_turn_id = thread_turn;
            let mut current_prompt = prompt;
            let mut current_images = image_parts;
            let mut current_attachments = attachment_refs;
            let mut current_cancel = thread_cancel;
            let mut current_mailbox = steer_mailbox;
            let mut emit_user_message = !internal;
            let mut current_system_extras = system_extras;
            let mut current_system_prompt = system_prompt;
            let mut current_context_sources = context_sources;

            loop {
                goal_runtime.register_turn(&current_turn_id, &thread_session);
                let sink = SessionSink {
                    hub: hub.clone(),
                    session_id: thread_session.clone(),
                    terminal: Arc::new(Mutex::new(Vec::new())),
                };
                let gate = CoreApprovalGate {
                    broker: approvals.clone(),
                    hub: hub.clone(),
                    sessions: sessions.clone(),
                    session_id: thread_session.clone(),
                    cancel: current_cancel.clone(),
                    allow_requests: !is_subagent,
                    policy: policy.clone(),
                    rules_path: execpolicy_rules_path.clone(),
                };
                let input: Arc<dyn UserInputGate> = Arc::new(CoreUserInputGate {
                    broker: inputs.clone(),
                    hub: hub.clone(),
                    sessions: sessions.clone(),
                    session_id: thread_session.clone(),
                    cancel: current_cancel.clone(),
                    allow_requests: !is_subagent,
                });
                let permission_gate: Arc<dyn PermissionGate> = Arc::new(CorePermissionGate {
                    broker: permissions.clone(),
                    hub: hub.clone(),
                    sessions: sessions.clone(),
                    session_id: thread_session.clone(),
                    cancel: current_cancel.clone(),
                    allow_requests: !is_subagent && !is_side && tool_access == ToolAccess::Full,
                    policy: policy.clone(),
                });
                let loader: Arc<dyn AttachmentLoader> = Arc::new(CoreAttachmentLoader {
                    store: store.clone(),
                    session_id: thread_session.clone(),
                });
                let mut turn_prompt = current_prompt.clone();
                let mut turn_sources = current_context_sources.clone();
                let mut hook_rejection = None;
                let mut user_hook_prompts = Vec::new();
                if emit_user_message {
                    if let Some(runner) = &hook_runner {
                        match runner.run_user_prompt_submit(
                            &thread_session,
                            &current_turn_id,
                            &current_prompt,
                            Path::new(&workspace),
                        ) {
                            Ok(output) if output.blocked => {
                                hook_rejection = Some(format!(
                                    "user prompt hook blocked: {}",
                                    output
                                        .reason
                                        .as_deref()
                                        .unwrap_or("blocked without a reason")
                                ));
                            }
                            Ok(output) => {
                                let text = output.context_text();
                                if !text.is_empty() {
                                    turn_prompt.push_str("\n\n<hook_context>\n");
                                    turn_prompt.push_str(&text);
                                    turn_prompt.push_str("\n</hook_context>");
                                    turn_sources.push(ContextSource {
                                        kind: ContextSourceKind::Hook,
                                        label: "UserPromptSubmit hook".to_owned(),
                                        path: None,
                                        bytes: text.len(),
                                        truncated: output.truncated,
                                    });
                                }
                                user_hook_prompts.extend(output.additional_context);
                            }
                            Err(error) => {
                                hook_rejection = Some(format!("user prompt hook failed: {error}"));
                            }
                        }
                    }
                }
                let prompt_blocked = hook_rejection.is_some();
                let used_tokens = estimate_conversation_tokens(&history);
                let context_event = sink.emit(CoreEvent::ContextSources {
                    turn_id: current_turn_id.clone(),
                    sources: turn_sources,
                    used_tokens,
                    remaining_tokens: context_budget.saturating_sub(used_tokens),
                });
                let user_event = if emit_user_message && !prompt_blocked {
                    sink.emit(CoreEvent::UserMessage {
                        turn_id: current_turn_id.clone(),
                        text: current_prompt.clone(),
                        attachments: current_attachments.clone(),
                    })
                } else {
                    Ok(())
                };
                let hook_prompt_event = if prompt_blocked || user_hook_prompts.is_empty() {
                    Ok(())
                } else {
                    sink.emit(CoreEvent::HookPrompt {
                        turn_id: Some(current_turn_id.clone()),
                        fragments: user_hook_prompts,
                    })
                };
                let result = if let Some(reason) = hook_rejection {
                    Err(AgentError::Event(reason))
                } else if let Err(error) = context_event {
                    Err(error)
                } else if let Err(error) = user_event {
                    Err(error)
                } else if let Err(error) = hook_prompt_event {
                    Err(error)
                } else if is_deep {
                    DeepTurn {
                        router: router.clone(),
                        settings: agent_settings.clone(),
                        tools: tools.clone(),
                        policy: policy.clone(),
                        sandbox: sandbox.clone(),
                        audit: audit.clone(),
                        sink: sink.clone(),
                        gate,
                        cancel: current_cancel.clone(),
                        session_id: thread_session.clone(),
                        base_turn_id: current_turn_id.clone(),
                        default_provider: thread_metadata.provider.clone(),
                        default_model: thread_metadata.model.clone(),
                        task: format!("{prompt_prefix}{turn_prompt}"),
                        workspace: PathBuf::from(&workspace),
                        memory_prompt: current_system_extras.clone(),
                        tool_access,
                        user_content: current_images.clone(),
                        attachment_loader: loader,
                        attachment_sink: attachment_sink.clone(),
                        user_input: input,
                        permission_gate: permission_gate.clone(),
                        prompt_cache_key: thread_prompt_cache_key.clone(),
                        prompt_cache_ttl: thread_prompt_cache_ttl.clone(),
                        discovered_tools: discovered_tools.clone(),
                    }
                    .run(&mut history)
                } else {
                    let mut agent = Agent::new(
                        provider.clone(),
                        thread_metadata.clone(),
                        tools.clone(),
                        policy.clone(),
                        sandbox.clone(),
                        audit.clone(),
                        agent_config.clone(),
                    )
                    .with_system_prompt(&current_system_prompt)
                    .with_attachment_loader(loader)
                    .with_attachment_sink(attachment_sink.clone())
                    .with_user_input_gate(input)
                    .with_permission_gate(permission_gate)
                    .with_output_schema(thread_output_schema.clone())
                    .with_reasoning_summary(thread_reasoning_summary.clone())
                    .with_output_verbosity(thread_output_verbosity.clone())
                    .with_prompt_cache_key(thread_prompt_cache_key.clone())
                    .with_prompt_cache_ttl(thread_prompt_cache_ttl.clone())
                    .with_web_search(thread_web_search)
                    .with_discovered_tools(discovered_tools.clone());
                    if let Some(mailbox) = &current_mailbox {
                        agent = agent.with_turn_steer(mailbox.clone());
                    }
                    let mut agent_prompt = format!("{prompt_prefix}{turn_prompt}");
                    if quality == QualityMode::Fast {
                        agent_prompt =
                            format!("Work quickly and keep the response concise.\n{agent_prompt}");
                    }
                    if emit_user_message {
                        let mut content = vec![ContentPart::Text(agent_prompt)];
                        content.extend(current_images.clone());
                        agent.run_turn_with_content(
                            &thread_session,
                            &current_turn_id,
                            content,
                            &mut history,
                            current_cancel.clone(),
                            &sink,
                            &gate,
                        )
                    } else {
                        agent.run_turn_internal(
                            &thread_session,
                            &current_turn_id,
                            &agent_prompt,
                            &mut history,
                            current_cancel.clone(),
                            &sink,
                            &gate,
                        )
                    }
                };

                let mut result = result;
                let mut stop_hook_context = None;
                let mut stop_hook_prompts = Vec::new();
                if !prompt_blocked && !current_cancel.load(Ordering::Relaxed) {
                    if let Some(runner) = &hook_runner {
                        let message = match &result {
                            Ok(turn) => turn.text.clone(),
                            Err(error) => error.to_string(),
                        };
                        match runner.run_stop(
                            &thread_session,
                            &current_turn_id,
                            &message,
                            Path::new(&workspace),
                        ) {
                            Ok(output) if output.blocked => {
                                result = Err(AgentError::Event(format!(
                                    "stop hook blocked: {}",
                                    output
                                        .reason
                                        .as_deref()
                                        .unwrap_or("blocked without a reason")
                                )));
                            }
                            Ok(output) => {
                                let text = output.context_text();
                                if !text.is_empty() {
                                    let block = format!("\n\nHook-provided context:\n\n{text}");
                                    current_system_extras.push_str(&block);
                                    current_system_prompt.push_str(&block);
                                    current_context_sources.push(ContextSource {
                                        kind: ContextSourceKind::Hook,
                                        label: "Stop hook".to_owned(),
                                        path: None,
                                        bytes: text.len(),
                                        truncated: output.truncated,
                                    });
                                }
                                stop_hook_prompts = output.additional_context.clone();
                                stop_hook_context = Some(output);
                            }
                            Err(error) => {
                                result =
                                    Err(AgentError::Event(format!("stop hook failed: {error}")));
                            }
                        }
                    }
                }
                if !stop_hook_prompts.is_empty() {
                    let _ = sink.record_terminal(CoreEvent::HookPrompt {
                        turn_id: Some(current_turn_id.clone()),
                        fragments: stop_hook_prompts,
                    });
                }
                if let Err(error) = &result {
                    let terminal_emitted = !is_deep
                        && matches!(error, AgentError::Provider(_) | AgentError::MaxIterations);
                    if !terminal_emitted {
                        let _ = sink.record_terminal(CoreEvent::TurnFailed {
                            turn_id: current_turn_id.clone(),
                            message: error.to_string(),
                        });
                    }
                }

                if is_subagent {
                    if let Some(parent_id) = parent_session_id.as_deref() {
                        let activity = SubagentActivity {
                            event_id: format!("subagent-completed-{}", current_turn_id),
                            agent_session_id: thread_session.clone(),
                            turn_id: Some(current_turn_id.clone()),
                            kind: SubagentActivityKind::Completed,
                            model: None,
                            reasoning_effort: None,
                            occurred_at_ms: unix_ms().max(0),
                        };
                        let _ = hub.emit(parent_id, CoreEvent::SubagentActivity(activity));
                    }
                }

                let undelivered = current_mailbox
                    .as_ref()
                    .map(|mailbox| mailbox.close_and_take())
                    .unwrap_or_default();
                let cancelled = current_cancel.load(Ordering::Relaxed)
                    || matches!(&result, Ok(turn) if turn.status == TurnStatus::Cancelled);

                let mut next_continuation = None;
                let mut next_history = None;
                let mut goal_changed = false;
                let mut goal_snapshot = None;
                {
                    let mut sessions_guard =
                        sessions.lock().unwrap_or_else(|error| error.into_inner());
                    if let Some(state) = sessions_guard.get_mut(&thread_session) {
                        let prefix_len = state.context_start.min(state.messages.len());
                        let mut messages = state.messages[..prefix_len].to_vec();
                        messages.extend(std::mem::take(&mut history));
                        state.messages = messages;
                        state.context_start = prefix_len;
                        state.active_turn = None;
                        state.meta.turn_state = TURN_STATE_IDLE.to_owned();
                        state.meta.provider = thread_metadata.provider.clone();
                        state.meta.model = thread_metadata.model.clone();
                        if state.meta.status.as_deref() != Some("closed") {
                            state.meta.status = Some(match &result {
                                Ok(turn) => turn.status.as_str().to_owned(),
                                Err(_) => "failed".to_owned(),
                            });
                        }
                        enqueue_steer_messages(state, undelivered);
                        if let Some(stop_context) = stop_hook_context.take() {
                            state.hook_context.merge(stop_context);
                        }

                        if let Some(goal) = state.goal.as_mut() {
                            if let Some(started) = state.goal_turn_started.take() {
                                goal.time_used_seconds = goal
                                    .time_used_seconds
                                    .saturating_add(started.elapsed().as_secs());
                                if let Ok(turn) = &result {
                                    let used = turn
                                        .usage
                                        .input_tokens
                                        .saturating_add(turn.usage.output_tokens);
                                    goal.tokens_used = goal.tokens_used.saturating_add(used);
                                }
                                if goal.status == GoalStatus::Active {
                                    if cancelled {
                                        goal.status = GoalStatus::Paused;
                                    } else if result.is_err() {
                                        goal.status = GoalStatus::Blocked;
                                    } else if goal
                                        .token_budget
                                        .is_some_and(|budget| goal.tokens_used >= budget)
                                    {
                                        goal.status = GoalStatus::BudgetLimited;
                                    }
                                }
                                goal.updated_at_unix_ms = unix_ms().max(0) as u64;
                                goal_changed = true;

                                let can_continue = goal.status == GoalStatus::Active
                                    && !cancelled
                                    && result.is_ok()
                                    && state.queue.is_empty();
                                if can_continue {
                                    let prompt = goal::continuation_prompt(goal);
                                    let next_id = uuid::Uuid::new_v4().to_string();
                                    let next_cancel = Arc::new(AtomicBool::new(false));
                                    let next_mailbox =
                                        (!is_deep).then(|| Arc::new(SteerMailbox::new()));
                                    state.active_turn = Some(next_id.clone());
                                    state.goal_turn_started = Some(Instant::now());
                                    state.meta.turn_state = TURN_STATE_WORKING.to_owned();
                                    if store.save(&session_data(state)).is_ok() {
                                        cancels
                                            .lock()
                                            .unwrap_or_else(|error| error.into_inner())
                                            .insert(next_id.clone(), next_cancel.clone());
                                        if let Some(mailbox) = &next_mailbox {
                                            steers
                                                .lock()
                                                .unwrap_or_else(|error| error.into_inner())
                                                .insert(next_id.clone(), mailbox.clone());
                                        }
                                        next_history = Some(
                                            state.messages
                                                [state.context_start.min(state.messages.len())..]
                                                .to_vec(),
                                        );
                                        next_continuation =
                                            Some((next_id, next_cancel, next_mailbox, prompt));
                                    } else {
                                        state.active_turn = None;
                                        state.goal_turn_started = None;
                                        state.meta.turn_state = TURN_STATE_IDLE.to_owned();
                                    }
                                }
                            }
                        }
                        if next_continuation.is_none() {
                            state.goal_turn_started = None;
                            let _ = store.save(&session_data(state));
                        }
                        goal_snapshot = state.goal.clone();
                    }
                }
                if goal_changed {
                    goal_runtime.emit_update(&thread_session, goal_snapshot);
                }
                cancels
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&current_turn_id);
                steers
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&current_turn_id);
                goal_runtime.unregister_turn(&current_turn_id);
                sink.flush_terminal();

                if let Some((next_id, next_cancel, next_mailbox, next_prompt)) = next_continuation {
                    history = next_history.unwrap_or_default();
                    current_turn_id = next_id;
                    current_cancel = next_cancel;
                    current_mailbox = next_mailbox;
                    current_prompt = next_prompt;
                    current_images.clear();
                    current_attachments.clear();
                    emit_user_message = false;
                    continue;
                }
                break;
            }
        });
        self.threads.push(handle);

        to_value(TurnStartResult {
            turn_id,
            provider: metadata.provider.clone(),
            model: metadata.model.clone(),
            structured_output_mode,
        })
    }

    fn turn_cancel(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: TurnCancelParams = parse_params(params, "turn.cancel")?;
        let cancelled = {
            let cancels = self
                .cancels
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if let Some(flag) = cancels.get(&params.turn_id) {
                flag.store(true, Ordering::Relaxed);
                true
            } else {
                false
            }
        };
        self.approvals.deny_turn(&params.turn_id);
        self.inputs.cancel_turn(&params.turn_id);
        self.permission_requests.cancel_turn(&params.turn_id);
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some((_, state)) = sessions
            .iter_mut()
            .find(|(_, state)| state.active_turn.as_deref() == Some(params.turn_id.as_str()))
        {
            let mailbox = self
                .steers
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&params.turn_id)
                .cloned();
            if let Some(mailbox) = mailbox {
                let undelivered = mailbox.close_and_take();
                if !undelivered.is_empty() {
                    enqueue_steer_messages(state, undelivered);
                    let data = session_data(state);
                    let _ = self.store.save(&data);
                }
            }
        }
        drop(sessions);
        to_value(TurnCancelResult { cancelled })
    }

    fn queue_list(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: QueueListParams = parse_params(params, methods::QUEUE_LIST)?;
        self.ensure_session_loaded(&params.session_id)?;
        let queue = self.queue_snapshot(&params.session_id)?;
        to_value(QueueListResult { queue })
    }

    fn queue_enqueue(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: QueueEnqueueParams = parse_params(params, methods::QUEUE_ENQUEUE)?;
        if params.prompt.trim().is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "queued prompt must not be empty",
            ));
        }
        self.ensure_session_loaded(&params.session_id)?;
        let prepared = self.prepare_turn_attachments(&params.session_id, &params.attachment_ids)?;
        self.ensure_session_supports_images(&params.session_id, !prepared.images.is_empty())?;
        to_value(self.enqueue_queued_turn(params)?)
    }

    fn enqueue_queued_turn(
        &mut self,
        params: QueueEnqueueParams,
    ) -> Result<QueueEnqueueResult, RpcError> {
        let id = params
            .id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let state = sessions.get_mut(&params.session_id).ok_or_else(|| {
            rpc_error(
                error_codes::SESSION_NOT_FOUND,
                format!("session not found: {}", params.session_id),
            )
        })?;
        if let Some(existing) = state.queue.iter().find(|item| item.id == id).cloned() {
            return Ok(QueueEnqueueResult {
                queued: existing,
                queue: state.queue.iter().cloned().collect(),
            });
        }
        let queued = QueuedTurn {
            id,
            prompt: params.prompt,
            attachment_ids: params.attachment_ids,
        };
        state.queue.push_back(queued.clone());
        let data = session_data(state);
        if let Err(error) = self.store.save(&data) {
            state.queue.pop_back();
            return Err(store_error(error));
        }
        Ok(QueueEnqueueResult {
            queued,
            queue: state.queue.iter().cloned().collect(),
        })
    }

    fn queue_remove(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: QueueRemoveParams = parse_params(params, methods::QUEUE_REMOVE)?;
        self.ensure_session_loaded(&params.session_id)?;
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let state = sessions.get_mut(&params.session_id).ok_or_else(|| {
            rpc_error(
                error_codes::SESSION_NOT_FOUND,
                format!("session not found: {}", params.session_id),
            )
        })?;
        let Some(index) = state
            .queue
            .iter()
            .position(|item| item.id == params.queue_id)
        else {
            return to_value(QueueRemoveResult {
                removed: false,
                queue: state.queue.iter().cloned().collect(),
            });
        };
        let queued = state.queue.remove(index).expect("queue index is valid");
        let data = session_data(state);
        if let Err(error) = self.store.save(&data) {
            state.queue.insert(index, queued);
            return Err(store_error(error));
        }
        to_value(QueueRemoveResult {
            removed: true,
            queue: state.queue.iter().cloned().collect(),
        })
    }

    fn queue_run_next(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: QueueRunNextParams = parse_params(params, methods::QUEUE_RUN_NEXT)?;
        self.ensure_session_loaded(&params.session_id)?;
        let item = {
            let mut sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get_mut(&params.session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {}", params.session_id),
                )
            })?;
            if state.active_turn.is_some() {
                return to_value(QueueRunNextResult {
                    started: false,
                    turn: None,
                    queue: state.queue.iter().cloned().collect(),
                });
            }
            let Some(item) = state.queue.pop_front() else {
                return to_value(QueueRunNextResult {
                    started: false,
                    turn: None,
                    queue: Vec::new(),
                });
            };
            let data = session_data(state);
            if let Err(error) = self.store.save(&data) {
                state.queue.push_front(item);
                return Err(store_error(error));
            }
            item
        };
        let started = self.turn_start(json!({
            "session_id": params.session_id,
            "prompt": item.prompt.clone(),
            "attachment_ids": item.attachment_ids.clone(),
        }));
        let turn = match started {
            Ok(value) => serde_json::from_value::<TurnStartResult>(value)
                .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?,
            Err(error) => {
                let mut sessions = self
                    .sessions
                    .lock()
                    .unwrap_or_else(|inner| inner.into_inner());
                if let Some(state) = sessions.get_mut(&params.session_id) {
                    state.queue.push_front(item);
                    let data = session_data(state);
                    let _ = self.store.save(&data);
                }
                return Err(error);
            }
        };
        to_value(QueueRunNextResult {
            started: true,
            turn: Some(turn),
            queue: self.queue_snapshot(&params.session_id)?,
        })
    }

    fn turn_steer(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: TurnSteerParams = parse_params(params, methods::TURN_STEER)?;
        if params.prompt.trim().is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "steering prompt must not be empty",
            ));
        }
        self.ensure_session_loaded(&params.session_id)?;
        let prepared = self.prepare_turn_attachments(&params.session_id, &params.attachment_ids)?;
        self.ensure_session_supports_images(&params.session_id, !prepared.images.is_empty())?;
        let mut model_prompt = params.prompt.clone();
        if !prepared.text.is_empty() {
            model_prompt.push_str("\n\n");
            model_prompt.push_str(&prepared.text);
        }
        if !prepared.image_notes.is_empty() {
            model_prompt.push_str("\n\n");
            model_prompt.push_str(&prepared.image_notes);
        }
        let mut content = vec![ContentPart::Text(model_prompt)];
        content.extend(prepared.images);
        let steer = SteerMessage {
            text: params.prompt.clone(),
            attachments: prepared.refs,
            attachment_ids: params.attachment_ids.clone(),
            message: ChatMessage::user_with_content(content),
        };
        let (active_turn, queue) = {
            let sessions = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = sessions.get(&params.session_id).ok_or_else(|| {
                rpc_error(
                    error_codes::SESSION_NOT_FOUND,
                    format!("session not found: {}", params.session_id),
                )
            })?;
            if state.meta.kind == kl_protocol::SessionKind::Subagent
                && state.meta.status.as_deref() == Some("closed")
            {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    "subagent is closed; resume it before steering",
                ));
            }
            (
                state.active_turn.clone(),
                state.queue.iter().cloned().collect::<Vec<_>>(),
            )
        };
        if let Some(turn_id) = active_turn.clone() {
            let mailbox = self
                .steers
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&turn_id)
                .cloned();
            if let Some(mailbox) = mailbox {
                if mailbox.push(steer) {
                    return to_value(TurnSteerResult {
                        turn_id,
                        steered: true,
                        queued: None,
                        queue,
                    });
                }
            }
        }
        let queued = self.enqueue_queued_turn(QueueEnqueueParams {
            session_id: params.session_id,
            id: params.queue_id,
            prompt: params.prompt,
            attachment_ids: params.attachment_ids,
        })?;
        to_value(TurnSteerResult {
            turn_id: active_turn.unwrap_or_default(),
            steered: false,
            queued: Some(queued.queued),
            queue: queued.queue,
        })
    }

    fn queue_snapshot(&self, session_id: &str) -> Result<Vec<QueuedTurn>, RpcError> {
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let state = sessions.get(session_id).ok_or_else(|| {
            rpc_error(
                error_codes::SESSION_NOT_FOUND,
                format!("session not found: {session_id}"),
            )
        })?;
        Ok(state.queue.iter().cloned().collect())
    }

    fn approval_respond(&self, params: Value) -> Result<Value, RpcError> {
        let params: ApprovalRespondParams = parse_params(params, "tool.approval.respond")?;
        let accepted = self.approvals.resolve(&params.approval_id, params.decision);
        if accepted {
            to_value(kl_protocol::ApprovalRespondResult { accepted })
        } else {
            Err(rpc_error(
                error_codes::APPROVAL_NOT_FOUND,
                format!("approval not pending: {}", params.approval_id),
            ))
        }
    }

    fn user_input_respond(&self, params: Value) -> Result<Value, RpcError> {
        let params: UserInputRespondParams = parse_params(params, methods::USER_INPUT_RESPOND)?;
        let accepted = self.inputs.resolve(
            &params.session_id,
            &params.request_id,
            UserInputResponse {
                action: params.action,
                answers: params.answers,
            },
        );
        if accepted {
            to_value(UserInputRespondResult { accepted })
        } else {
            Err(rpc_error(
                error_codes::APPROVAL_NOT_FOUND,
                format!("user input not pending: {}", params.request_id),
            ))
        }
    }

    fn permissions_request_respond(&self, params: Value) -> Result<Value, RpcError> {
        let params: PermissionsRequestRespondParams =
            parse_params(params, methods::PERMISSIONS_REQUEST_RESPOND)?;
        let accepted = self.permission_requests.resolve(
            &params.session_id,
            &params.request_id,
            PermissionResponse {
                permissions: params.permissions,
                scope: params.scope,
                strict_auto_review: params.strict_auto_review,
            },
        );
        if accepted {
            to_value(PermissionsRequestRespondResult { accepted })
        } else {
            Err(rpc_error(
                error_codes::APPROVAL_NOT_FOUND,
                format!("permission request not pending: {}", params.request_id),
            ))
        }
    }

    fn permissions_get(&self) -> Result<Value, RpcError> {
        to_value(self.permissions_result())
    }

    fn permissions_set(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: PermissionsSetParams = parse_params(params, methods::PERMISSIONS_SET)?;
        config::permissions_set(&self.context.config_path, params.approval_mode)
            .map_err(config_write_error)?;
        self.config.agent.approval_mode = params.approval_mode;
        if let Some((edits, shell, plugins)) = config::approval_flags(params.approval_mode) {
            self.config.policy.auto_approve_edits = edits;
            self.config.policy.auto_approve_shell = shell;
            self.config.policy.auto_approve_plugins = plugins;
        }
        let mut audit = AuditRecord::new(
            "core",
            "",
            "",
            "permissions",
            "set",
            params.approval_mode.as_str(),
            "allow",
        );
        audit.ok = true;
        self.audit
            .record(&audit)
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        to_value(self.permissions_result())
    }

    fn permissions_result(&self) -> PermissionsResult {
        PermissionsResult {
            approval_mode: self.config.agent.approval_mode,
            policy_summary: policy_summary(self.config.agent.approval_mode).to_owned(),
            sandbox: self.sandbox_summary(),
        }
    }

    fn sandbox_summary(&self) -> SandboxSummary {
        let status = self.sandbox.status();
        SandboxSummary {
            backend: status.backend.clone(),
            strict: status.strict,
            capabilities: SandboxCapabilitiesSummary {
                os_isolation: status.capabilities.os_isolation,
                filesystem_read_restriction: status.capabilities.filesystem_read_restriction,
                filesystem_write_restriction: status.capabilities.filesystem_write_restriction,
                child_process_containment: status.capabilities.child_process_containment,
                network_isolation: status.capabilities.network_isolation,
                notes: status.capabilities.notes.clone(),
            },
        }
    }

    fn base_policy_config(&self) -> kl_policy::PolicyConfig {
        let mut policy = self.config.policy.clone();
        policy.deny_network = !self.config.agent.network_access;
        match self.config.agent.approval_mode {
            ApprovalMode::AcceptEdits => {
                policy.auto_approve_edits = true;
                policy.auto_approve_shell = false;
                policy.auto_approve_plugins = false;
            }
            ApprovalMode::DontAsk => {
                policy.auto_approve_edits = true;
                policy.auto_approve_shell = true;
                policy.auto_approve_plugins = true;
            }
            ApprovalMode::Ask
            | ApprovalMode::Plan
            | ApprovalMode::ReadOnly
            | ApprovalMode::Auto => {}
        }
        append_execpolicy_rule_files(&mut policy, &self.context.home.join("rules"));
        policy
    }

    #[cfg(test)]
    fn effective_policy_config(&self) -> kl_policy::PolicyConfig {
        self.base_policy_config()
    }

    fn effective_policy_config_for(&self, workspace: &Path) -> kl_policy::PolicyConfig {
        let mut policy = self.base_policy_config();
        if !self.config.project_trusted(workspace) {
            return policy;
        }
        let project_root =
            config::project_root_with_markers(workspace, &self.config.agent.project_root_markers);
        let mut ancestors = Vec::new();
        for ancestor in workspace.ancestors() {
            ancestors.push(ancestor);
            if ancestor == project_root {
                break;
            }
        }
        ancestors.reverse();
        for ancestor in ancestors {
            append_execpolicy_rule_files(&mut policy, &ancestor.join(".kl").join("rules"));
        }
        policy
    }

    fn tool_access(&self) -> ToolAccess {
        if matches!(
            self.config.agent.approval_mode,
            ApprovalMode::Plan | ApprovalMode::ReadOnly
        ) {
            ToolAccess::ReadOnly
        } else {
            ToolAccess::Full
        }
    }

    fn provider_list(&self) -> Result<Value, RpcError> {
        let models = self
            .router
            .list()
            .into_iter()
            .map(|model| ProviderModelSummary {
                provider: model.provider,
                model: model.model,
                name: model.name,
                protocol: model.protocol.as_str().to_owned(),
                url: model.url,
                context_window: model.context_window,
                compact_threshold: model.compact_threshold,
                max_output_tokens: model.max_output_tokens,
                enabled: model.enabled,
                reasoning_effort: model
                    .reasoning_effort
                    .unwrap_or_else(|| "default".to_owned()),
                reasoning_efforts: model
                    .reasoning_efforts
                    .iter()
                    .filter_map(|effort| ReasoningEffort::parse(effort))
                    .filter(|effort| {
                        *effort != ReasoningEffort::Persistent
                            || supports_persistent_effort(model.protocol)
                    })
                    .collect(),
                capabilities: model.capabilities,
                key_configured: model.key_configured,
                available: model.available,
                detail: model.detail,
            })
            .collect();
        let providers = self
            .catalog
            .providers
            .iter()
            .map(|provider| ProviderProtocolSummary {
                provider: provider.id.clone(),
                protocols: provider.protocols.clone(),
            })
            .collect();
        to_value(ProviderListResult {
            active_provider: self.config.agent.provider.clone(),
            active_model: self.config.agent.model.clone(),
            models,
            providers,
        })
    }

    fn provider_models(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProviderModelsParams = parse_params(params, methods::PROVIDER_MODELS)?;
        let endpoints = config::provider_model_endpoints(
            &self.context.config_path,
            &self.context.home,
            &params.id,
        )
        .map_err(config_write_error)?;

        let mut last_error = "无法获取模型列表".to_owned();
        for endpoint in endpoints {
            for models_url in endpoint.models_urls {
                match kl_provider::fetch_model_ids(
                    &models_url,
                    endpoint.api_key.as_deref(),
                    endpoint.protocol,
                ) {
                    Ok(models) if !models.is_empty() => {
                        return to_value(ProviderModelsResult {
                            provider: params.id,
                            protocol: endpoint.protocol.as_str().to_owned(),
                            url: endpoint.chat_url,
                            models,
                        });
                    }
                    Ok(_) => last_error = "提供商没有返回模型".to_owned(),
                    Err(error) => last_error = error.message,
                }
            }
        }

        Err(rpc_error(error_codes::PROVIDER_UNAVAILABLE, last_error))
    }

    fn provider_delete(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProviderDeleteParams = parse_params(params, methods::PROVIDER_DELETE)?;
        let result =
            config::provider_delete(&self.context.config_path, &self.context.home, &params.id)
                .map_err(config_write_error)?;
        to_value(result)
    }

    fn provider_upsert(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProviderUpsertParams = parse_params(params, methods::PROVIDER_UPSERT)?;
        let result: ProviderUpsertResult =
            provider_upsert(&self.context.config_path, &params).map_err(config_write_error)?;
        to_value(result)
    }

    fn provider_model_upsert(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProviderModelUpsertParams =
            parse_params(params, methods::PROVIDER_MODEL_UPSERT)?;
        let result: ProviderModelUpsertResult =
            provider_model_upsert(&self.context.config_path, &params)
                .map_err(config_write_error)?;
        let config = Config::load(&self.context.config_path).map_err(config_write_error)?;
        let config_dir = Config::config_dir(&self.context.config_path);
        let catalog = ProviderCatalog::load(&config, &config_dir, &self.context.home)
            .map_err(config_write_error)?;
        let routes = build_routes(&catalog, &config, &config_dir)
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        for (metadata, provider) in routes {
            if metadata.provider == params.provider {
                self.router.register(metadata, provider);
            }
        }
        to_value(result)
    }

    fn provider_set_api_key(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProviderSetApiKeyParams = parse_params(params, methods::PROVIDER_SET_API_KEY)?;
        let result: ProviderKeyResult =
            provider_set_api_key(&self.context.config_path, &self.context.home, &params)
                .map_err(config_write_error)?;
        to_value(result)
    }

    fn provider_set_enabled(&self, params: Value) -> Result<Value, RpcError> {
        let params: ProviderSetEnabledParams = parse_params(params, methods::PROVIDER_SET_ENABLED)?;
        let result: ProviderEnabledResult =
            provider_set_enabled(&self.context.config_path, &params).map_err(config_write_error)?;
        to_value(result)
    }

    fn config_set_default_model(&self, params: Value) -> Result<Value, RpcError> {
        let params: SetDefaultModelParams =
            parse_params(params, methods::CONFIG_SET_DEFAULT_MODEL)?;
        let result: DefaultModelResult =
            config_set_default_model(&self.context.config_path, &self.context.home, &params)
                .map_err(config_write_error)?;
        to_value(result)
    }

    fn audit_tail(&self, params: Value) -> Result<Value, RpcError> {
        let params: AuditTailParams =
            serde_json::from_value(params).unwrap_or(AuditTailParams { limit: 20 });
        let records = self
            .audit
            .tail(params.limit.clamp(1, 1000))
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        to_value(kl_protocol::AuditTailResult { records })
    }

    fn review_run(&self, params: Value) -> Result<Value, RpcError> {
        let params: ReviewRunParams = parse_params(params, methods::REVIEW_RUN)?;
        let workspace = dunce::canonicalize(&params.workspace).map_err(|error| {
            rpc_error(
                error_codes::INVALID_PARAMS,
                format!("workspace is not accessible: {error}"),
            )
        })?;
        if !workspace.is_dir() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "workspace must be a directory",
            ));
        }
        let mode = review_mode(&params)?;
        if params
            .base
            .as_deref()
            .is_some_and(|base| base.trim_start().starts_with('-'))
        {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "review base must be a revision, not an option",
            ));
        }
        let context = collect_context(&workspace, params.base.clone()).map_err(review_error)?;
        let mut findings = scan_local(&context);
        let records = self
            .audit
            .tail(1000)
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        findings.extend(runtime_findings(&records));
        findings.extend(self.llm_review(
            &context,
            mode,
            params.instructions.as_deref(),
            params.full_files,
        ));
        let report = finalize(mode, context.changed_files.len(), findings);
        to_value(review_result(report))
    }

    fn llm_review(
        &self,
        context: &ReviewContext,
        mode: ReviewMode,
        instructions: Option<&str>,
        full_files: bool,
    ) -> Vec<Finding> {
        let prompt = model_prompt(context, mode, instructions, full_files);
        let result: Result<String, String> = self
            .router
            .get(None, None)
            .map_err(|error| error.to_string())
            .and_then(|(provider, metadata)| {
                let (available, detail) = provider.available();
                if !available {
                    return Err(format!(
                        "provider `{}` is unavailable: {detail}",
                        provider.id()
                    ));
                }
                let mut request =
                    ChatRequest::new(metadata.model.clone(), vec![ChatMessage::user(prompt)]);
                request.system =
                    "You are a code review model. Return only the requested JSON array.".to_owned();
                request.max_tokens = metadata.max_output_tokens;
                provider.begin_turn();
                stream_review_chat(
                    provider,
                    request,
                    CancellationToken::new(),
                    Duration::from_secs(self.config.agent.review_timeout_secs.max(1)),
                )
                .map(|outcome| outcome.text)
            });
        match result {
            Ok(text) => parse_model_findings(&text).unwrap_or_else(|error| {
                vec![llm_warning(
                    &format!("LLM review response could not be parsed: {error}"),
                    "Run the review again or inspect the raw model response.",
                )]
            }),
            Err(error) => vec![llm_warning(
                &format!("LLM review unavailable: {error}"),
                "Configure an available provider to enable model-assisted review.",
            )],
        }
    }

    fn plugin_list(&self) -> Result<Value, RpcError> {
        let plugins = self
            .plugin_host
            .list()
            .into_iter()
            .map(to_value)
            .collect::<Result<Vec<_>, _>>()?;
        to_value(PluginListResult { plugins })
    }

    fn plugin_install(&self, params: Value) -> Result<Value, RpcError> {
        let params: PluginInstallParams = parse_params(params, "plugin.install")?;
        let info = self
            .plugin_host
            .install_from_dir(Path::new(&params.path))
            .map_err(plugin_error)?;
        self.sync_plugins();
        to_value(info)
    }

    fn plugin_reload(&self, params: Value) -> Result<Value, RpcError> {
        let params: PluginIdParams = parse_params(params, "plugin.reload")?;
        let info = self.plugin_host.reload(&params.id).map_err(plugin_error)?;
        self.sync_plugins();
        to_value(info)
    }

    fn plugin_enable(&self, params: Value) -> Result<Value, RpcError> {
        let params: PluginIdParams = parse_params(params, "plugin.enable")?;
        let info = self.plugin_host.enable(&params.id).map_err(plugin_error)?;
        self.sync_plugins();
        to_value(info)
    }

    fn plugin_disable(&self, params: Value) -> Result<Value, RpcError> {
        let params: PluginIdParams = parse_params(params, "plugin.disable")?;
        let info = self.plugin_host.disable(&params.id).map_err(plugin_error)?;
        self.sync_plugins();
        to_value(info)
    }

    fn sync_plugins(&self) {
        let master = self.config.agent.plugins_enabled;
        for info in self.plugin_host.list() {
            let enabled = info.enabled && master;
            match info.kind {
                PluginKind::Provider => {
                    if enabled {
                        self.router.enable_provider(&info.id);
                        let provider = Arc::new(SidecarProvider::new(
                            self.plugin_host.clone(),
                            info.id.clone(),
                        ));
                        for model in &info.models {
                            let metadata = ModelMetadata::new(
                                info.id.clone(),
                                model.clone(),
                                Protocol::Plugin,
                                format!("plugin://{}/{model}", info.id),
                                8192,
                                0.8,
                                4096,
                            );
                            self.router.register(metadata, provider.clone());
                        }
                    } else {
                        self.router.disable_provider(&info.id);
                    }
                }
                PluginKind::Tool => {
                    if enabled {
                        if let Some(tool) =
                            SidecarTool::new(self.plugin_host.clone(), info.id.clone())
                        {
                            self.tools.register(Arc::new(tool));
                        }
                    } else if let Some(name) = info.tool_name {
                        self.tools.remove(&name);
                    }
                }
            }
        }
    }

    fn config_get(&self) -> Result<Value, RpcError> {
        to_value(json!({
            "path": self.context.config_path,
            "config": self.config.redacted(),
            "providers": self.catalog.redacted(),
        }))
    }

    fn agent_config_get(&self) -> Result<Value, RpcError> {
        to_value(AgentConfigResult {
            reasoning_effort: self.config.agent.reasoning_effort,
            web_search: self.config.agent.web_search,
            network_access: self.config.agent.network_access,
            output_verbosity: self.config.agent.output_verbosity,
            reasoning_summary: self.config.agent.reasoning_summary,
            memory_enabled: self.config.agent.memory_enabled,
            plugins_enabled: self.config.agent.plugins_enabled,
            custom_instructions: self.config.agent.custom_instructions.clone(),
            personal_style: self.config.agent.personal_style,
            warmth: self.config.agent.warmth,
            enthusiasm: self.config.agent.enthusiasm,
            emoji_usage: self.config.agent.emoji_usage,
            visual_answers: self.config.agent.visual_answers,
            heading_style: self.config.agent.heading_style,
            quick_answers: self.config.agent.quick_answers,
        })
    }

    fn agent_config_set(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: AgentConfigSetParams = parse_params(params, methods::AGENT_CONFIG_SET)?;
        config::agent_config_set(&self.context.config_path, &params).map_err(config_write_error)?;
        let agent = &mut self.config.agent;
        if let Some(value) = params.reasoning_effort {
            agent.reasoning_effort = value;
        }
        if let Some(value) = params.web_search {
            agent.web_search = value;
        }
        if let Some(value) = params.network_access {
            agent.network_access = value;
        }
        if let Some(value) = params.output_verbosity {
            agent.output_verbosity = value;
        }
        if let Some(value) = params.reasoning_summary {
            agent.reasoning_summary = value;
        }
        if let Some(value) = params.memory_enabled {
            agent.memory_enabled = value;
        }
        if let Some(value) = params.plugins_enabled {
            agent.plugins_enabled = value;
        }
        if let Some(value) = &params.custom_instructions {
            agent.custom_instructions = config::sanitize_custom_instructions(value);
        }
        if let Some(value) = params.personal_style {
            agent.personal_style = value;
        }
        if let Some(value) = params.warmth {
            agent.warmth = value;
        }
        if let Some(value) = params.enthusiasm {
            agent.enthusiasm = value;
        }
        if let Some(value) = params.emoji_usage {
            agent.emoji_usage = value;
        }
        if let Some(value) = params.visual_answers {
            agent.visual_answers = value;
        }
        if let Some(value) = params.heading_style {
            agent.heading_style = value;
        }
        if let Some(value) = params.quick_answers {
            agent.quick_answers = value;
        }
        self.tools.set_enabled(
            "web_fetch",
            self.config.agent.web_search && self.config.agent.network_access,
        );
        self.tools
            .set_enabled("memory", self.config.agent.memory_enabled);
        self.sync_plugins();
        self.agent_config_get()
    }

    fn personalization_block(&self) -> String {
        let agent = &self.config.agent;
        let mut lines: Vec<&str> = Vec::new();
        match agent.personal_style {
            PersonalStyle::Default => {}
            PersonalStyle::Friendly => lines.push("Use a friendly, approachable tone."),
            PersonalStyle::Professional => lines.push("Use a professional, direct tone."),
        }
        match agent.warmth {
            ToneLevel::Default => {}
            ToneLevel::Low => lines.push("Keep the tone neutral and reserved."),
            ToneLevel::High => lines.push("Be warm and supportive."),
        }
        match agent.enthusiasm {
            ToneLevel::Default => {}
            ToneLevel::Low => lines.push("Keep enthusiasm understated."),
            ToneLevel::High => lines.push("Show enthusiasm where appropriate."),
        }
        match agent.emoji_usage {
            EmojiUsage::Default => {}
            EmojiUsage::Less => lines.push("Use emoji sparingly."),
            EmojiUsage::More => lines.push("Use emoji when they fit the tone."),
        }
        match agent.visual_answers {
            VisualAnswers::Default => {}
            VisualAnswers::Off => {
                lines.push("Prefer prose and avoid visual formatting unless asked.")
            }
            VisualAnswers::On => {
                lines.push("Use tables, diagrams or other visual structure when they help.");
            }
        }
        match agent.heading_style {
            HeadingStyle::Default => {}
            HeadingStyle::Concise => lines.push("Keep headings and lists short and minimal."),
            HeadingStyle::Detailed => {
                lines.push("Use descriptive headings and lists when they improve clarity.");
            }
        }
        if agent.quick_answers {
            lines.push(
                "When general knowledge is sufficient, answer directly without relying on memory.",
            );
        }
        if lines.is_empty() {
            String::new()
        } else {
            format!(
                "

Personalization preferences:
- {}",
                lines.join(
                    "
- "
                )
            )
        }
    }

    fn output_style_block(&self, native: bool) -> String {
        if native {
            return String::new();
        }
        match self.config.agent.output_verbosity {
            OutputVerbosity::Default => String::new(),
            OutputVerbosity::Concise => {
                "\n\nResponse style: keep answers concise and omit unnecessary detail.".to_owned()
            }
            OutputVerbosity::Detailed => {
                "\n\nResponse style: give detailed answers with the relevant context and tradeoffs."
                    .to_owned()
            }
        }
    }

    fn reasoning_summary_block(&self, native: bool) -> String {
        if native {
            return String::new();
        }
        match self.config.agent.reasoning_summary {
            ReasoningSummary::Auto => String::new(),
            ReasoningSummary::Off => {
                "\n\nDo not include a separate reasoning summary in the final answer.".to_owned()
            }
            ReasoningSummary::Detailed => {
                "\n\nBefore the final answer, briefly summarize the reasoning that led to it."
                    .to_owned()
            }
        }
    }

    fn custom_instructions_block(&self) -> String {
        let instructions = self.config.agent.custom_instructions.trim();
        if instructions.is_empty() {
            String::new()
        } else {
            format!("\n\nCustom instructions:\n{instructions}")
        }
    }

    fn agent_list(&self) -> Result<Value, RpcError> {
        let agents = self
            .agent_profiles
            .iter()
            .map(|profile| AgentInfo {
                id: profile.id.clone(),
                name: profile.name.clone(),
                description: profile.description.clone(),
                policy: agents::policy_label(profile.policy).to_owned(),
                source: profile.source.clone(),
                built_in: profile.built_in,
            })
            .collect();
        to_value(AgentListResult { agents })
    }

    fn skill_list(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SkillListParams = parse_params(params, methods::SKILL_LIST)?;
        let SkillListParams {
            session_id,
            workspace,
        } = params;
        let workspace = if let Some(session_id) = session_id.as_deref() {
            self.session_workspace(session_id)?
        } else if let Some(workspace) = workspace {
            let path = PathBuf::from(workspace);
            if !path.is_dir() {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    "skill.list workspace is not a directory",
                ));
            }
            path
        } else {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "skill.list requires session_id or workspace",
            ));
        };
        let skills = skills::discover_all(&self.context.home, &workspace)
            .into_iter()
            .map(|skill| SkillInfo {
                name: skill.name,
                description: skill.description,
                enabled: skill.enabled,
            })
            .collect();
        to_value(SkillListResult { skills })
    }

    fn skill_get(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SkillGetParams = parse_params(params, methods::SKILL_GET)?;
        let workspace = self.session_workspace(&params.session_id)?;
        let content =
            skills::read_body(&self.context.home, &workspace, &params.name).map_err(tool_error)?;
        to_value(SkillGetResult {
            name: params.name,
            content,
        })
    }

    fn skill_set_enabled(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: SkillSetEnabledParams = parse_params(params, methods::SKILL_SET_ENABLED)?;
        let workspace = self.session_workspace(&params.session_id)?;
        let skill = skills::set_enabled(
            &self.context.home,
            Path::new(&workspace),
            &params.name,
            params.enabled,
        )
        .map_err(tool_error)?;
        to_value(SkillSetEnabledResult {
            name: skill.name,
            enabled: skill.enabled,
        })
    }

    /// Resolves the memory store of a session: the workspace store under
    /// `.kl/memory` and the user store under the KL home.
    fn memory_store(&mut self, session_id: &str) -> Result<MemoryStore, RpcError> {
        let workspace = self.session_workspace(session_id)?;
        MemoryStore::resolve(&workspace, Some(&self.context.home)).map_err(tool_error)
    }

    /// Builds the exact system-prompt extras and a traceable source list for
    /// both turn execution and `session.context`.
    fn assemble_context(
        &self,
        session_id: &str,
        workspace: &str,
        metadata: &ModelMetadata,
        audit_memory: bool,
    ) -> (String, Vec<ContextSource>) {
        let workspace_path = Path::new(workspace);
        let hook_context = self
            .sessions
            .lock()
            .ok()
            .and_then(|sessions| {
                sessions
                    .get(session_id)
                    .map(|state| state.hook_context.clone())
            })
            .unwrap_or_default();
        let mut extras = String::new();
        let mut sources = Vec::new();
        for source in kl_agent::project_instruction_sources_with(
            workspace_path,
            self.config.agent.project_doc_max_bytes,
            &self.config.agent.project_doc_fallback_filenames,
            &self.config.agent.project_root_markers,
        ) {
            sources.push(ContextSource {
                kind: ContextSourceKind::Instructions,
                label: source.label,
                path: Some(source.path.display().to_string()),
                bytes: source.content.len(),
                truncated: source.truncated,
            });
        }

        let discovered = skills::discover(&self.context.home, workspace_path);
        let (skills_summary, skills_truncated) =
            skills::summary_prompt_with_truncation(&discovered);
        if !skills_summary.is_empty() {
            extras.push_str(&skills_summary);
            sources.push(ContextSource {
                kind: ContextSourceKind::Skills,
                label: format!("{} enabled skill(s)", discovered.len()),
                path: None,
                bytes: skills_summary.len(),
                truncated: skills_truncated,
            });
        }

        let mut memory_block = String::new();
        if self.config.agent.memory_enabled {
            if let Ok(store) = MemoryStore::resolve(workspace_path, Some(&self.context.home)) {
                let injection = store.injection();
                if !injection.entries.is_empty() {
                    if audit_memory {
                        let mut audit = AuditRecord::new(
                            "core",
                            "",
                            "",
                            "memory",
                            "inject",
                            injection.entries.join(", "),
                            "allow",
                        );
                        audit.ok = true;
                        audit.with_output(&injection.text);
                        let _ = self.audit.record(&audit);
                    }
                    memory_block = format!(
                        "Project memory (from .kl/memory and ~/.kl/memory, {} entr{}):\n\n{}",
                        injection.entries.len(),
                        if injection.entries.len() == 1 {
                            "y"
                        } else {
                            "ies"
                        },
                        injection.text
                    );
                    sources.push(ContextSource {
                        kind: ContextSourceKind::Memory,
                        label: injection.entries.join(", "),
                        path: None,
                        bytes: injection.text.len(),
                        truncated: injection.truncated,
                    });
                }
            }
        }
        if workspace_path != self.context.home {
            if let Some(home) = kl_agent::home_instruction_source(&self.context.home) {
                if !home.content.trim().is_empty() {
                    if !memory_block.is_empty() {
                        memory_block.push_str("\n\n");
                    }
                    memory_block.push_str(&format!("{}:\n", home.label));
                    memory_block.push_str(&home.content);
                    sources.push(ContextSource {
                        kind: ContextSourceKind::Instructions,
                        label: home.label,
                        path: Some(home.path.display().to_string()),
                        bytes: home.content.len(),
                        truncated: home.truncated,
                    });
                }
            }
        }
        extras.push_str(&memory_block);

        let mut append_block = |block: String,
                                kind: ContextSourceKind,
                                label: &str,
                                sources: &mut Vec<ContextSource>| {
            if block.is_empty() {
                return;
            }
            sources.push(ContextSource {
                kind,
                label: label.to_owned(),
                path: None,
                bytes: block.len(),
                truncated: false,
            });
            extras.push_str(&block);
        };
        append_block(
            self.personalization_block(),
            ContextSourceKind::Personalization,
            "Personalization preferences",
            &mut sources,
        );
        let capabilities = metadata.capabilities();
        append_block(
            self.output_style_block(capabilities.output_verbosity),
            ContextSourceKind::OutputStyle,
            "Response style",
            &mut sources,
        );
        append_block(
            self.reasoning_summary_block(capabilities.reasoning_summary),
            ContextSourceKind::ReasoningSummary,
            "Reasoning summary",
            &mut sources,
        );
        append_block(
            self.custom_instructions_block(),
            ContextSourceKind::CustomInstructions,
            "Custom instructions",
            &mut sources,
        );
        if metadata
            .reasoning_effort
            .as_deref()
            .is_some_and(|effort| effort.eq_ignore_ascii_case("persistent"))
        {
            append_block(
                format!("\n\n{PERSISTENT_MODE_INSTRUCTIONS}"),
                ContextSourceKind::PersistentMode,
                "Persistent mode instructions",
                &mut sources,
            );
        }
        let hook_text = hook_context.context_text();
        if !hook_text.is_empty() {
            append_block(
                format!("\n\nHook-provided context:\n\n{hook_text}"),
                ContextSourceKind::Hook,
                "Lifecycle hooks",
                &mut sources,
            );
            if hook_context.truncated {
                if let Some(source) = sources.last_mut() {
                    source.truncated = true;
                }
            }
        }
        let mcp = self.mcp_for_session(session_id);
        if !mcp.context_resources.is_empty() {
            extras.push_str("\n\nMCP resources:\n");
            for resource in &mcp.context_resources {
                extras.push_str(&format!(
                    "\n[{} · {}]\n{}",
                    resource.server, resource.uri, resource.text
                ));
                sources.push(ContextSource {
                    kind: ContextSourceKind::McpResource,
                    label: format!("{} · {}", resource.server, resource.uri),
                    path: None,
                    bytes: resource.text.len(),
                    truncated: resource.truncated,
                });
            }
        }
        (extras, sources)
    }

    fn memory_list(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: MemoryListParams = parse_params(params, methods::MEMORY_LIST)?;
        let scope = memory_scope(params.scope.as_deref())?;
        let store = self.memory_store(&params.session_id)?;
        let entries = store
            .list(scope)
            .into_iter()
            .map(|entry| MemoryEntryInfo {
                name: entry.name,
                scope: entry.scope.as_str().to_owned(),
                size_bytes: entry.bytes,
            })
            .collect();
        to_value(MemoryListResult { entries })
    }

    fn memory_read(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: MemoryReadParams = parse_params(params, methods::MEMORY_READ)?;
        let scope = memory_scope(params.scope.as_deref())?;
        let store = self.memory_store(&params.session_id)?;
        let (scope, content) = match scope {
            Some(scope) => (scope, store.read(scope, &params.name).map_err(tool_error)?),
            None => match store.read(MemoryScope::Workspace, &params.name) {
                Ok(content) => (MemoryScope::Workspace, content),
                Err(ToolError::NotFound(_)) => (
                    MemoryScope::User,
                    store
                        .read(MemoryScope::User, &params.name)
                        .map_err(tool_error)?,
                ),
                Err(error) => return Err(tool_error(error)),
            },
        };
        to_value(MemoryReadResult {
            name: params.name,
            scope: scope.as_str().to_owned(),
            content,
        })
    }

    fn memory_write(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: MemoryWriteParams = parse_params(params, methods::MEMORY_WRITE)?;
        let scope = memory_scope(params.scope.as_deref())?.unwrap_or(MemoryScope::Workspace);
        let workspace = self.session_workspace(&params.session_id)?;
        self.memory_write_allowed(scope, &workspace)?;
        let store = self.memory_store(&params.session_id)?;
        let (_, path) = store
            .write(scope, &params.name, &params.content)
            .map_err(tool_error)?;
        self.record_memory_audit("write", &path, scope)?;
        to_value(MemoryWriteResult {
            name: params.name,
            scope: scope.as_str().to_owned(),
            size_bytes: params.content.len() as u64,
        })
    }

    fn memory_delete(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: MemoryDeleteParams = parse_params(params, methods::MEMORY_DELETE)?;
        let scope = memory_scope(params.scope.as_deref())?;
        let workspace = self.session_workspace(&params.session_id)?;
        self.memory_write_allowed(scope.unwrap_or(MemoryScope::Workspace), &workspace)?;
        let store = self.memory_store(&params.session_id)?;
        let scope = match scope {
            Some(scope) => scope,
            None => {
                if store
                    .list(Some(MemoryScope::Workspace))
                    .iter()
                    .any(|entry| entry.name == params.name)
                {
                    MemoryScope::Workspace
                } else {
                    MemoryScope::User
                }
            }
        };
        let path = store
            .entry_path_for(scope, &params.name)
            .map_err(tool_error)?;
        store.delete(scope, &params.name).map_err(tool_error)?;
        self.record_memory_audit("delete", &path, scope)?;
        to_value(MemoryDeleteResult {
            name: params.name,
            scope: scope.as_str().to_owned(),
            deleted: true,
        })
    }

    /// Writes need an editable mode. The workspace store is additionally
    /// checked against the policy engine so sensitive paths stay blocked.
    ///
    /// The protocol path is driven by the interactive client, so an explicit
    /// user command is the approval; the agent path still goes through the
    /// tool approval gate.
    fn memory_write_allowed(&self, scope: MemoryScope, workspace: &Path) -> Result<(), RpcError> {
        let access = self.tool_access();
        if access != ToolAccess::Full {
            return Err(rpc_error(
                error_codes::POLICY_DENIED,
                "memory writes are not allowed in the current permission mode",
            ));
        }
        if scope == MemoryScope::Workspace {
            let policy = PolicyEngine::new(workspace, self.effective_policy_config_for(workspace))
                .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
            let evaluation =
                policy.evaluate_with_access(access, kl_policy::Action::Edit, ".kl/memory");
            if evaluation.effect == kl_policy::Effect::Deny {
                return Err(rpc_error(error_codes::POLICY_DENIED, evaluation.reason));
            }
        }
        Ok(())
    }

    fn record_memory_audit(
        &self,
        action: &str,
        path: &Path,
        scope: MemoryScope,
    ) -> Result<(), RpcError> {
        let mut audit = AuditRecord::new(
            "core",
            "",
            "",
            "memory",
            action,
            format!("{} ({})", path.display(), scope.as_str()),
            "allow",
        );
        audit.ok = true;
        self.audit
            .record(&audit)
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))
    }

    fn mcp_list(&mut self) -> Result<Value, RpcError> {
        self.ensure_active_mcp();
        let tools = self
            .active_mcp_runtime()
            .tools
            .snapshot()
            .into_iter()
            .filter(|tool| tool.source() == ToolSource::Mcp)
            .map(|tool| McpToolInfo {
                name: tool.name().to_owned(),
                description: tool.description().to_owned(),
                source: "mcp".to_owned(),
            })
            .collect();
        to_value(McpListResult { tools })
    }

    fn mcp_inspect(&mut self) -> Result<Value, RpcError> {
        self.ensure_active_mcp();
        to_value(self.active_mcp_runtime().inspect.clone())
    }

    fn ensure_default_mcp(&mut self) {
        if self.mcp_default_loaded {
            return;
        }
        let workspace = mcp_workspace(&self.context);
        self.mcp = mcp::load_runtime(
            &self.context.home,
            self.tools.clone(),
            Duration::from_secs(self.config.agent.command_timeout_secs.clamp(1, 10)),
            &self.sandbox,
            &workspace,
            &self.hub.emitter,
        );
        self.mcp_default_loaded = true;
    }

    fn ensure_session_mcp(&mut self, session_id: &str, workspace: &Path) {
        let workspace = dunce::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf());
        if self
            .mcp_sessions
            .get(session_id)
            .is_some_and(|runtime| runtime.workspace == workspace)
        {
            return;
        }
        let runtime = mcp::load_runtime(
            &self.context.home,
            Arc::new(ToolRegistry::empty()),
            Duration::from_secs(self.config.agent.command_timeout_secs.clamp(1, 10)),
            &self.sandbox,
            &workspace,
            &self.hub.emitter,
        );
        self.mcp_sessions.insert(session_id.to_owned(), runtime);
    }

    fn mcp_session_workspace(&self, session_id: &str) -> Option<PathBuf> {
        let live = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(session_id)
            .map(|state| state.meta.workspace.clone());
        live.or_else(|| {
            self.store
                .load(session_id)
                .ok()
                .map(|data| data.meta.workspace)
        })
        .and_then(|workspace| dunce::canonicalize(workspace).ok())
        .filter(|workspace| workspace.is_dir())
    }

    fn ensure_active_mcp(&mut self) {
        if let Some(session_id) = self.current_session.clone() {
            if let Some(workspace) = self.mcp_session_workspace(&session_id) {
                self.ensure_session_mcp(&session_id, &workspace);
                return;
            }
        }
        self.ensure_default_mcp();
    }

    fn active_mcp_runtime(&self) -> &mcp::McpRuntime {
        self.current_session
            .as_ref()
            .and_then(|session_id| self.mcp_sessions.get(session_id))
            .unwrap_or(&self.mcp)
    }

    fn active_mcp_runtime_mut(&mut self) -> &mut mcp::McpRuntime {
        let session_id = self
            .current_session
            .as_ref()
            .filter(|session_id| self.mcp_sessions.contains_key(*session_id))
            .cloned();
        match session_id {
            Some(session_id) => self.mcp_sessions.get_mut(&session_id).unwrap(),
            None => &mut self.mcp,
        }
    }

    fn mcp_for_session(&self, session_id: &str) -> &mcp::McpRuntime {
        self.mcp_sessions.get(session_id).unwrap_or(&self.mcp)
    }

    fn tools_for_session(
        &self,
        session_id: &str,
        is_subagent: bool,
        is_side: bool,
    ) -> Arc<ToolRegistry> {
        let registry = ToolRegistry::empty();
        let blocked = |name: &str| {
            ((is_subagent || is_side) && name == "subagent")
                || (is_side && (name == "goal" || message_board::TOOL_NAMES.contains(&name)))
        };
        for tool in self.tools.snapshot() {
            if tool.source() == ToolSource::Mcp || blocked(tool.name()) {
                continue;
            }
            registry.register(tool);
        }
        for tool in self.mcp_for_session(session_id).tools.snapshot() {
            if blocked(tool.name()) {
                continue;
            }
            registry.register(self.wrap_runtime_tool(tool));
        }
        Arc::new(registry)
    }

    fn wrap_runtime_tool(&self, tool: Arc<dyn Tool>) -> Arc<dyn Tool> {
        if let Some(runner) = &self.hooks
            && runner.has_tool_hooks()
        {
            return Arc::new(hooks::HookedTool::new(tool, runner.clone()));
        }
        tool
    }

    fn refresh_mcp_catalogs(&mut self) {
        Self::refresh_mcp_runtime(&mut self.mcp);
        for runtime in self.mcp_sessions.values_mut() {
            Self::refresh_mcp_runtime(runtime);
        }
    }

    fn refresh_mcp_runtime(runtime: &mut mcp::McpRuntime) {
        for server in runtime.take_pending_refresh() {
            let Some(client) = runtime.clients.get(&server).cloned() else {
                continue;
            };
            let capabilities = client.capabilities();
            let mut errors = Vec::new();
            let mut tool_count = None;
            let mut resource_count = None;
            let mut template_count = None;
            let mut prompt_count = None;

            if capabilities.is_empty()
                || capabilities.iter().any(|capability| capability == "tools")
            {
                match client.list_tools() {
                    Ok(specs) => {
                        let old_names = runtime.tool_names.remove(&server).unwrap_or_default();
                        for name in &old_names {
                            runtime.tools.remove(name);
                        }
                        runtime
                            .inspect
                            .tools
                            .retain(|tool| !old_names.contains(&tool.name));
                        let mut names = Vec::with_capacity(specs.len());
                        for spec in specs {
                            let name = mcp::tool_name(&server, &spec.name);
                            let description = spec.description.clone();
                            names.push(name.clone());
                            runtime.tools.register(Arc::new(mcp::McpTool::new(
                                &server,
                                spec,
                                client.clone(),
                            )));
                            runtime.inspect.tools.push(McpToolInfo {
                                name,
                                description,
                                source: "mcp".to_owned(),
                            });
                        }
                        tool_count = Some(names.len());
                        runtime.tool_names.insert(server.clone(), names);
                    }
                    Err(error) => errors.push(format!("tools/list refresh failed: {error}")),
                }
            }
            if capabilities
                .iter()
                .any(|capability| capability == "resources")
            {
                match client.list_resources(&server) {
                    Ok(resources) => {
                        resource_count = Some(resources.len());
                        runtime
                            .inspect
                            .resources
                            .retain(|resource| resource.server != server);
                        runtime.inspect.resources.extend(resources);
                    }
                    Err(error) => errors.push(format!("resources/list refresh failed: {error}")),
                }
                match client.list_resource_templates(&server) {
                    Ok(templates) => {
                        template_count = Some(templates.len());
                        runtime
                            .inspect
                            .templates
                            .retain(|template| template.server != server);
                        runtime.inspect.templates.extend(templates);
                    }
                    Err(error) => {
                        errors.push(format!("resources/templates/list refresh failed: {error}"))
                    }
                }
            }
            if capabilities
                .iter()
                .any(|capability| capability == "prompts")
            {
                match client.list_prompts(&server) {
                    Ok(prompts) => {
                        prompt_count = Some(prompts.len());
                        runtime
                            .inspect
                            .prompts
                            .retain(|prompt| prompt.server != server);
                        runtime.inspect.prompts.extend(prompts);
                    }
                    Err(error) => errors.push(format!("prompts/list refresh failed: {error}")),
                }
            }

            if let Some(info) = runtime
                .inspect
                .servers
                .iter_mut()
                .find(|info| info.name == server)
            {
                if let Some(count) = tool_count {
                    info.tool_count = count;
                }
                if let Some(count) = resource_count {
                    info.resource_count = count;
                }
                if let Some(count) = template_count {
                    info.template_count = count;
                }
                if let Some(count) = prompt_count {
                    info.prompt_count = count;
                }
                info.error = (!errors.is_empty()).then(|| errors.join("; "));
            }
        }
        let resource_updates = runtime.take_pending_resource_updates();
        let bound_update = resource_updates.iter().any(|(server, uris)| {
            runtime
                .context_bindings
                .get(server)
                .is_some_and(|configured| uris.iter().any(|uri| configured.contains(uri)))
        });
        if bound_update {
            runtime.reload_context_resources();
        }
    }

    fn mcp_reload(&mut self) -> Result<Value, RpcError> {
        if let Some(session_id) = self.current_session.clone() {
            let workspace = self.active_mcp_workspace();
            let runtime = mcp::load_runtime(
                &self.context.home,
                Arc::new(ToolRegistry::empty()),
                Duration::from_secs(self.config.agent.command_timeout_secs.clamp(1, 10)),
                &self.sandbox,
                &workspace,
                &self.hub.emitter,
            );
            self.mcp_sessions.insert(session_id, runtime);
            return self.mcp_inspect();
        }
        for tool in self.tools.snapshot() {
            if tool.source() == ToolSource::Mcp {
                self.tools.remove(tool.name());
            }
        }
        let workspace = mcp_workspace(&self.context);
        self.mcp = mcp::load_runtime(
            &self.context.home,
            self.tools.clone(),
            Duration::from_secs(self.config.agent.command_timeout_secs.clamp(1, 10)),
            &self.sandbox,
            &workspace,
            &self.hub.emitter,
        );
        self.mcp_default_loaded = true;
        self.mcp_inspect()
    }

    fn active_mcp_workspace(&self) -> PathBuf {
        self.current_session
            .as_deref()
            .and_then(|session_id| self.mcp_session_workspace(session_id))
            .unwrap_or_else(|| mcp_workspace(&self.context))
    }
    fn mcp_resource_read(&mut self, params: Value) -> Result<Value, RpcError> {
        self.ensure_active_mcp();
        let params: McpResourceReadParams = parse_params(params, methods::MCP_RESOURCE_READ)?;
        let server = params.server.trim();
        let uri = params.uri.trim();
        if server.is_empty() || uri.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "MCP server and resource uri must not be empty",
            ));
        }
        let client = self
            .active_mcp_runtime()
            .clients
            .get(server)
            .cloned()
            .ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("MCP server is not connected: {server}"),
                )
            })?;
        let result = client
            .read_resource(server, uri)
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        to_value(result)
    }

    fn mcp_resource_subscribe(&mut self, params: Value) -> Result<Value, RpcError> {
        self.ensure_active_mcp();
        let params: McpResourceSubscribeParams =
            parse_params(params, methods::MCP_RESOURCE_SUBSCRIBE)?;
        let server = params.server.trim();
        let uri = params.uri.trim();
        if server.is_empty() || uri.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "MCP server and resource uri must not be empty",
            ));
        }
        let client = self
            .active_mcp_runtime()
            .clients
            .get(server)
            .cloned()
            .ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("MCP server is not connected: {server}"),
                )
            })?;
        client
            .subscribe_resource(uri)
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        let runtime = self.active_mcp_runtime_mut();
        if !runtime
            .inspect
            .subscriptions
            .iter()
            .any(|subscription| subscription.server == server && subscription.uri == uri)
        {
            runtime
                .inspect
                .subscriptions
                .push(McpResourceSubscriptionInfo {
                    server: server.to_owned(),
                    uri: uri.to_owned(),
                });
        }
        to_value(McpResourceSubscribeResult {
            server: server.to_owned(),
            uri: uri.to_owned(),
            subscribed: true,
        })
    }

    fn mcp_resource_unsubscribe(&mut self, params: Value) -> Result<Value, RpcError> {
        self.ensure_active_mcp();
        let params: McpResourceUnsubscribeParams =
            parse_params(params, methods::MCP_RESOURCE_UNSUBSCRIBE)?;
        let server = params.server.trim();
        let uri = params.uri.trim();
        if server.is_empty() || uri.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "MCP server and resource uri must not be empty",
            ));
        }
        let client = self
            .active_mcp_runtime()
            .clients
            .get(server)
            .cloned()
            .ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("MCP server is not connected: {server}"),
                )
            })?;
        client
            .unsubscribe_resource(uri)
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        self.active_mcp_runtime_mut()
            .inspect
            .subscriptions
            .retain(|subscription| subscription.server != server || subscription.uri != uri);
        to_value(McpResourceUnsubscribeResult {
            server: server.to_owned(),
            uri: uri.to_owned(),
            subscribed: false,
        })
    }

    fn mcp_prompt_get(&mut self, params: Value) -> Result<Value, RpcError> {
        self.ensure_active_mcp();
        let params: McpPromptGetParams = parse_params(params, methods::MCP_PROMPT_GET)?;
        let server = params.server.trim();
        let name = params.name.trim();
        if server.is_empty() || name.is_empty() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "MCP server and prompt name must not be empty",
            ));
        }
        let client = self
            .active_mcp_runtime()
            .clients
            .get(server)
            .cloned()
            .ok_or_else(|| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("MCP server is not connected: {server}"),
                )
            })?;
        let result = client
            .get_prompt(server, name, &params.arguments)
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        to_value(result)
    }

    fn hook_list(&self, params: Value) -> Result<Value, RpcError> {
        let params: HookListParams = parse_params(params, methods::HOOK_LIST)?;
        let filter = params.event.as_deref().map(normalize_hook_event);
        let hooks = self
            .hooks
            .as_ref()
            .map(|runner| runner.list())
            .unwrap_or_default()
            .into_iter()
            .filter(|hook| filter.as_deref().is_none_or(|event| event == hook.event))
            .map(|hook| HookInfo {
                event: hook.event.to_owned(),
                index: hook.index,
                command: hook.command,
            })
            .collect();
        to_value(HookListResult { hooks })
    }

    fn workspace_diff(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: WorkspaceDiffParams = parse_params(params, methods::WORKSPACE_DIFF)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        let workspace = self.session_workspace(&session_id)?;
        let base = params
            .base
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if base
            .as_deref()
            .is_some_and(|value| value.starts_with('-') || value.chars().any(char::is_control))
        {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "diff base must be a revision, not an option",
            ));
        }
        let diff = collect_unified_diff(&workspace, base).map_err(|error| {
            rpc_error(
                error_codes::INTERNAL_ERROR,
                format!("git diff failed: {error}"),
            )
        })?;
        to_value(WorkspaceDiffResult {
            workspace: workspace.to_string_lossy().into_owned(),
            diff,
        })
    }

    fn workspace_trust(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: WorkspaceTrustParams = parse_params(params, methods::WORKSPACE_TRUST)?;
        let workspace = resolve_trust_workspace(params.workspace.as_deref())?;
        let project_root =
            config::project_root_with_markers(&workspace, &self.config.agent.project_root_markers);
        if self.config.project_explicitly_untrusted(&workspace) {
            return Err(rpc_error(
                error_codes::POLICY_DENIED,
                format!(
                    "{} is marked as untrusted in config.toml",
                    project_root.display()
                ),
            ));
        }
        config::set_project_trusted(&self.context.config_path, &project_root)
            .map_err(config_write_error)?;
        self.config.projects.insert(
            project_root.to_string_lossy().into_owned(),
            config::ProjectConfig {
                trust_level: Some("trusted".to_owned()),
            },
        );
        to_value(WorkspaceTrustResult {
            workspace: workspace.to_string_lossy().into_owned(),
            project_root: project_root.to_string_lossy().into_owned(),
            trusted: self.config.project_trusted(&workspace),
        })
    }

    fn workspace_trust_get(&self, params: Value) -> Result<Value, RpcError> {
        let params: WorkspaceTrustGetParams = parse_params(params, methods::WORKSPACE_TRUST_GET)?;
        let workspace = resolve_trust_workspace(params.workspace.as_deref())?;
        let project_root =
            config::project_root_with_markers(&workspace, &self.config.agent.project_root_markers);
        to_value(WorkspaceTrustGetResult {
            workspace: workspace.to_string_lossy().into_owned(),
            project_root: project_root.to_string_lossy().into_owned(),
            state: self.config.project_trust_state(&workspace),
        })
    }

    fn workspace_worktree(&mut self, params: Value) -> Result<Value, RpcError> {
        let params: WorkspaceWorktreeParams = parse_params(params, methods::WORKSPACE_WORKTREE)?;
        let session_id = self.resolve_session_id(params.session_id.as_deref())?;
        let workspace = self.session_workspace(&session_id)?;
        if params.action != WorkspaceWorktreeAction::List {
            if matches!(self.tool_access(), ToolAccess::ReadOnly) {
                return Err(rpc_error(
                    error_codes::POLICY_DENIED,
                    "worktree mutation is unavailable in read-only permission mode",
                ));
            }
            let active = self
                .sessions
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&session_id)
                .and_then(|state| state.active_turn.clone());
            if let Some(active) = active {
                return Err(rpc_error(
                    error_codes::SESSION_BUSY,
                    format!("cannot change worktrees while turn is running: {active}"),
                ));
            }
        }
        let policy = PolicyEngine::new(&workspace, self.effective_policy_config_for(&workspace))
            .map_err(|error| {
                rpc_error(
                    error_codes::INVALID_PARAMS,
                    format!("worktree policy setup failed: {error}"),
                )
            })?;
        let cancel = AtomicBool::new(false);
        let context = ToolContext {
            policy: &policy,
            cancel: &cancel,
            sandbox: self.sandbox.clone(),
            timeout: Duration::from_secs(30),
            max_output_bytes: 64 * 1024,
            turn_id: "workspace.worktree",
            call_id: "workspace.worktree",
            session_id: &session_id,
            prompt_cache_key: None,
            input: None,
            permissions: None,
        };
        let mut args = json!({"action": params.action.as_str()});
        if let Some(name) = params.name.as_deref() {
            args["name"] = json!(name);
        }
        let outcome = WorktreeTool.execute(&context, &args).map_err(tool_error)?;
        if !outcome.success {
            let detail = if outcome.output.trim().is_empty() {
                outcome.summary
            } else {
                outcome.output
            };
            return Err(rpc_error(
                error_codes::INTERNAL_ERROR,
                format!("git worktree {} failed: {}", params.action.as_str(), detail),
            ));
        }
        let worktrees = if params.action == WorkspaceWorktreeAction::List {
            parse_worktree_entries(&workspace, &outcome.output)
                .into_iter()
                .map(|entry| WorkspaceWorktreeEntry {
                    name: entry.name,
                    path: entry.path,
                    head: entry.head,
                    branch: entry.branch,
                })
                .collect()
        } else {
            Vec::new()
        };
        let name = params.name.as_deref().unwrap_or_default();
        let summary = match params.action {
            WorkspaceWorktreeAction::List => outcome.summary,
            WorkspaceWorktreeAction::Create => {
                let path = workspace.join(".kl").join("worktrees").join(name);
                format!("created worktree {name} at {}", path.display())
            }
            WorkspaceWorktreeAction::Remove => format!("removed worktree {name}"),
        };
        to_value(WorkspaceWorktreeResult {
            workspace: workspace.to_string_lossy().into_owned(),
            action: params.action,
            summary,
            output: outcome.output,
            worktrees,
        })
    }

    fn workspace_init(&self, params: Value) -> Result<Value, RpcError> {
        const AGENTS_TEMPLATE: &str = "# AGENTS.md\n\n## Project Instructions\n\n- Keep changes focused on the requested task.\n- Follow the repository's existing conventions.\n- Run relevant tests before finishing.\n";

        let params: WorkspaceInitParams = parse_params(params, methods::WORKSPACE_INIT)?;
        let (workspace, requested) = match self.loaded_workspace_root() {
            Some(workspace) => {
                let workspace = dunce::canonicalize(&workspace).map_err(|error| {
                    rpc_error(
                        error_codes::INVALID_PARAMS,
                        format!("workspace is not accessible: {error}"),
                    )
                })?;
                let requested = params
                    .path
                    .as_deref()
                    .map(|path| workspace.join(path))
                    .unwrap_or_else(|| workspace.clone());
                (workspace, requested)
            }
            None => {
                let root = match params.path.as_deref() {
                    Some(path) => PathBuf::from(path),
                    None => std::env::current_dir().map_err(|error| {
                        rpc_error(error_codes::INTERNAL_ERROR, error.to_string())
                    })?,
                };
                let root = dunce::canonicalize(&root).map_err(|error| {
                    rpc_error(
                        error_codes::INVALID_PARAMS,
                        format!("workspace is not accessible: {error}"),
                    )
                })?;
                (root.clone(), root)
            }
        };
        let directory = dunce::canonicalize(&requested).map_err(|error| {
            rpc_error(
                error_codes::INVALID_PARAMS,
                format!("workspace path is not accessible: {error}"),
            )
        })?;
        if !directory.starts_with(&workspace) {
            return Err(rpc_error(
                error_codes::POLICY_DENIED,
                "workspace.init path is outside the workspace",
            ));
        }
        if !directory.is_dir() {
            return Err(rpc_error(
                error_codes::INVALID_PARAMS,
                "workspace.init path must be a directory",
            ));
        }
        let agents_path = directory.join("AGENTS.md");
        match std::fs::symlink_metadata(&agents_path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(rpc_error(
                    error_codes::POLICY_DENIED,
                    "AGENTS.md must not be a symlink",
                ));
            }
            Ok(metadata) if !metadata.is_file() => {
                return Err(rpc_error(
                    error_codes::INVALID_PARAMS,
                    "AGENTS.md must be a regular file",
                ));
            }
            Ok(_) if !params.force => {
                return to_value(WorkspaceInitResult {
                    path: agents_path.display().to_string(),
                    created: false,
                });
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(rpc_error(error_codes::INTERNAL_ERROR, error.to_string()));
            }
        }
        write_file_atomic(&agents_path, AGENTS_TEMPLATE.as_bytes())
            .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))?;
        to_value(WorkspaceInitResult {
            path: agents_path.display().to_string(),
            created: true,
        })
    }

    fn loaded_workspace_root(&self) -> Option<PathBuf> {
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(session_id) = &self.current_session {
            if let Some(state) = sessions.get(session_id) {
                return Some(PathBuf::from(&state.meta.workspace));
            }
        }
        sessions
            .values()
            .max_by_key(|state| &state.meta.updated_at)
            .map(|state| PathBuf::from(&state.meta.workspace))
    }

    fn shutdown(&mut self) {
        {
            let cancels = self
                .cancels
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            for flag in cancels.values() {
                flag.store(true, Ordering::Relaxed);
            }
        }
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

fn register_plugin_adapters(
    host: &Arc<PluginHost>,
    router: &ProviderRouter,
    tools: &Arc<ToolRegistry>,
    plugins_enabled: bool,
) {
    if !plugins_enabled {
        return;
    }
    for info in host.list() {
        if !info.enabled {
            continue;
        }
        match info.kind {
            PluginKind::Provider => {
                for model in &info.models {
                    let metadata = ModelMetadata::new(
                        info.id.clone(),
                        model.clone(),
                        Protocol::Plugin,
                        format!("plugin://{}/{model}", info.id),
                        8192,
                        0.8,
                        4096,
                    );
                    router.register(
                        metadata,
                        Arc::new(SidecarProvider::new(host.clone(), info.id.clone())),
                    );
                }
            }
            PluginKind::Tool => {
                if let Some(tool) = SidecarTool::new(host.clone(), info.id.clone()) {
                    tools.register(Arc::new(tool));
                }
            }
        }
    }
}

// Workspace the MCP servers are started in. Sessions pick their own
// workspace later; at startup the process directory is the only known root.
// shortcut: MCP servers use the startup directory as their sandbox workspace;
// move the spawn into the session turn when MCP servers become per-session.
fn mcp_workspace(context: &ServerContext) -> PathBuf {
    std::env::current_dir()
        .ok()
        .and_then(|directory| dunce::canonicalize(directory).ok())
        .unwrap_or_else(|| context.home.clone())
}

fn build_routes(
    catalog: &ProviderCatalog,
    config: &Config,
    config_dir: &Path,
) -> Result<ProviderRoutes, CoreError> {
    let mut routes = Vec::new();
    for provider in &catalog.providers {
        for metadata in &provider.models {
            let metadata = metadata.clone().with_catalog(kl_provider::lookup_model(
                &metadata.provider,
                &metadata.model,
            ));
            let adapter: Arc<dyn ProtocolAdapter> = match metadata.protocol {
                Protocol::OpenAiChat => Arc::new(OpenAiChatAdapter::new(
                    metadata.url.clone(),
                    provider.api_key.clone(),
                )),
                Protocol::Anthropic => Arc::new(AnthropicAdapter::new(
                    metadata.url.clone(),
                    provider.api_key.clone(),
                )),
                Protocol::OpenAiResponses => Arc::new(OpenAiResponsesAdapter::new(
                    metadata.url.clone(),
                    provider.api_key.clone(),
                )),
                protocol => {
                    return Err(CoreError::Config(ConfigError::UnsupportedProtocol {
                        provider: metadata.provider.clone(),
                        model: metadata.model.clone(),
                        protocol: protocol.as_str().to_owned(),
                    }));
                }
            };
            let bound = Arc::new(BoundProvider::new(metadata.clone(), adapter));
            routes.push((metadata, bound as Arc<dyn Provider>));
        }
    }

    if let Some(script_path) = &config.agent.scripted_path {
        let path = Path::new(script_path);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            config_dir.join(path)
        };
        if !path.exists() {
            return Err(CoreError::Config(ConfigError::ScriptedFileMissing(
                path.display().to_string(),
            )));
        }
        let scripted = if config.agent.scripted_sequential {
            ScriptedProvider::from_file_sequential("scripted", &path)
        } else {
            ScriptedProvider::from_file("scripted", &path)
        }
        .map_err(|error| CoreError::Config(ConfigError::Scripted(error.to_string())))?;
        let model = if config.agent.provider == "scripted" && !config.agent.model.is_empty() {
            config.agent.model.clone()
        } else {
            "scripted".to_owned()
        };
        let metadata = ModelMetadata::new(
            "scripted",
            model,
            Protocol::Scripted,
            "offline://scripted",
            8192,
            0.8,
            4096,
        );
        routes.push((metadata, Arc::new(scripted) as Arc<dyn Provider>));
    }

    Ok(routes)
}

fn prompt_cache_key_for_meta(meta: &SessionMeta) -> Option<String> {
    let session_id = meta.parent_session_id.as_deref().unwrap_or(&meta.id);
    meta.prompt_cache_key.resolve(session_id)
}

fn validate_prompt_cache_key_policy(policy: &PromptCacheKeyPolicy) -> Result<(), RpcError> {
    if matches!(policy, PromptCacheKeyPolicy::Custom(key) if key.trim().is_empty()) {
        return Err(rpc_error(
            error_codes::INVALID_PARAMS,
            "prompt_cache_key must not be empty",
        ));
    }
    Ok(())
}

fn session_info(meta: &SessionMeta, message_count: usize, fallback_reasoning: &str) -> SessionInfo {
    SessionInfo {
        session_id: meta.id.clone(),
        workspace: meta.workspace.clone(),
        provider: meta.provider.clone(),
        model: meta.model.clone(),
        name: meta.name.clone(),
        reasoning_effort: meta
            .reasoning_effort
            .clone()
            .unwrap_or_else(|| fallback_reasoning.to_owned()),
        created_at: meta.created_at.clone(),
        updated_at: meta.updated_at.clone(),
        message_count,
        turn_state: meta.turn_state.clone(),
        status: meta.status.clone(),
        task: meta.task.clone(),
        prompt: meta.prompt.clone(),
        last_message: meta.last_message.clone(),
        archived: false,
        pinned: meta.pinned,
        hidden: meta.hidden,
        kind: meta.kind,
        parent_session_id: meta.parent_session_id.clone(),
    }
}

fn parse_params<T: DeserializeOwned>(params: Value, method: &str) -> Result<T, RpcError> {
    serde_json::from_value(params).map_err(|error| {
        rpc_error(
            error_codes::INVALID_PARAMS,
            format!("invalid {method} params: {error}"),
        )
    })
}

fn normalize_hook_event(value: &str) -> String {
    let compact: String = value
        .chars()
        .filter(|character| *character != '_' && *character != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    match compact.as_str() {
        "sessionstart" => "session_start".to_owned(),
        "userpromptsubmit" => "user_prompt_submit".to_owned(),
        "pretooluse" | "pretool" => "pre_tool".to_owned(),
        "posttooluse" | "posttool" => "post_tool".to_owned(),
        "subagentstop" => "subagent_stop".to_owned(),
        "stop" => "stop".to_owned(),
        _ => value.trim().to_ascii_lowercase(),
    }
}

fn to_value<T: Serialize>(value: T) -> Result<Value, RpcError> {
    serde_json::to_value(value)
        .map_err(|error| rpc_error(error_codes::INTERNAL_ERROR, error.to_string()))
}

pub(crate) fn rpc_error(code: i64, message: impl Into<String>) -> RpcError {
    RpcError {
        code,
        message: message.into(),
        data: None,
    }
}

fn plugin_error(error: PluginError) -> RpcError {
    let code = match error {
        PluginError::NotFound(_) => error_codes::PLUGIN_NOT_FOUND,
        PluginError::PermissionDenied(_) => error_codes::PLUGIN_PERMISSION,
        _ => error_codes::PLUGIN_ERROR,
    };
    rpc_error(code, error.to_string())
}

fn config_write_error(error: ConfigError) -> RpcError {
    rpc_error(error_codes::INVALID_PARAMS, error.to_string())
}

fn ensure_images_supported(metadata: &ModelMetadata) -> Result<(), RpcError> {
    if metadata.capabilities().vision {
        return Ok(());
    }
    Err(rpc_error(
        error_codes::INVALID_PARAMS,
        format!(
            "model `{}/{}` does not support image input",
            metadata.provider, metadata.model
        ),
    ))
}

fn provider_error(error: kl_provider::ProviderError) -> RpcError {
    RpcError {
        code: error_codes::PROVIDER_UNAVAILABLE,
        message: error.message.clone(),
        data: Some(json!({
            "kind": format!("{:?}", error.kind),
            "retryable": error.retryable,
        })),
    }
}

fn check_provider_available(provider: &dyn Provider) -> Result<(), RpcError> {
    let (available, detail) = provider.available();
    if available {
        Ok(())
    } else {
        Err(RpcError {
            code: error_codes::PROVIDER_UNAVAILABLE,
            message: format!("provider `{}` is unavailable: {detail}", provider.id()),
            data: Some(json!({"provider": provider.id()})),
        })
    }
}

fn stream_review_chat(
    provider: Arc<dyn Provider>,
    request: ChatRequest,
    cancel: CancellationToken,
    timeout: Duration,
) -> Result<ChatOutcome, String> {
    let (sender, receiver) = mpsc::channel();
    let worker_token = cancel.clone();
    let mut worker = Some(thread::spawn(move || {
        let result = provider.stream_chat(&request, &worker_token, &mut |_event: ChatEvent| {});
        let _ = sender.send(result);
    }));
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.is_cancelled() {
            cancel.cancel();
            join_review_worker(&mut worker, Duration::from_secs(2));
            return Err("review cancelled".to_owned());
        }
        if Instant::now() >= deadline {
            cancel.cancel();
            join_review_worker(&mut worker, Duration::from_secs(2));
            return Err("review timed out".to_owned());
        }
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(Ok(outcome)) => {
                join_review_worker(&mut worker, Duration::from_secs(1));
                return Ok(outcome);
            }
            Ok(Err(error)) => {
                join_review_worker(&mut worker, Duration::from_secs(1));
                return Err(error.to_string());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                cancel.cancel();
                join_review_worker(&mut worker, Duration::from_secs(2));
                return Err("review worker disconnected".to_owned());
            }
        }
    }
}

fn join_review_worker(worker: &mut Option<JoinHandle<()>>, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if worker.as_ref().is_some_and(|handle| handle.is_finished()) {
            if let Some(handle) = worker.take() {
                let _ = handle.join();
            }
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

fn review_mode(params: &ReviewRunParams) -> Result<ReviewMode, RpcError> {
    if params.strict {
        return Ok(ReviewMode::Strict);
    }
    match params.mode.as_deref().unwrap_or("standard") {
        "quick" => Ok(ReviewMode::Quick),
        "standard" => Ok(ReviewMode::Standard),
        "strict" => Ok(ReviewMode::Strict),
        other => Err(rpc_error(
            error_codes::INVALID_PARAMS,
            format!("unknown review mode: {other}"),
        )),
    }
}

fn append_execpolicy_rule_files(policy: &mut kl_policy::PolicyConfig, rules_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(rules_dir) else {
        return;
    };
    let mut files = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path.extension().and_then(|extension| extension.to_str()) == Some("rules")
        })
        .collect::<Vec<_>>();
    files.sort();
    for path in files {
        let path = path.to_string_lossy().into_owned();
        if !policy.execpolicy_rules.contains(&path) {
            policy.execpolicy_rules.push(path);
        }
    }
}

fn resolve_trust_workspace(workspace: Option<&str>) -> Result<PathBuf, RpcError> {
    let requested = workspace.unwrap_or(".").trim();
    if requested.is_empty() {
        return Err(rpc_error(
            error_codes::INVALID_PARAMS,
            "workspace path must not be empty",
        ));
    }
    let requested = expand_user_path(requested)
        .map_err(|message| rpc_error(error_codes::INVALID_PARAMS, message))?;
    let workspace = dunce::canonicalize(requested).map_err(|error| {
        rpc_error(
            error_codes::INVALID_PARAMS,
            format!("workspace path is not accessible: {error}"),
        )
    })?;
    if !workspace.is_dir() {
        return Err(rpc_error(
            error_codes::INVALID_PARAMS,
            "workspace path must be a directory",
        ));
    }
    Ok(workspace)
}

fn review_error(error: ReviewError) -> RpcError {
    rpc_error(error_codes::INVALID_PARAMS, error.to_string())
}

fn review_result(report: ReviewReport) -> ReviewResult {
    ReviewResult {
        mode: report.mode,
        summary: report.summary,
        changed_files: report.changed_files,
        findings: report
            .findings
            .into_iter()
            .map(|finding| ReviewFinding {
                rule: finding.rule,
                source: finding.source,
                file: finding.file,
                line: finding.line,
                severity: finding.severity.as_str().to_owned(),
                confidence: finding.confidence,
                evidence: finding.evidence,
                recommendation: finding.recommendation,
                introduced: finding.introduced,
                low_confidence: finding.low_confidence,
            })
            .collect(),
    }
}

fn tool_error(error: ToolError) -> RpcError {
    let code = match &error {
        ToolError::Policy(_) => error_codes::POLICY_DENIED,
        ToolError::InvalidArgs(_) | ToolError::NotFound(_) => error_codes::INVALID_PARAMS,
        _ => error_codes::INTERNAL_ERROR,
    };
    rpc_error(code, error.to_string())
}

fn process_error(error: ProcessError) -> RpcError {
    let code = match &error {
        ProcessError::Policy(_) => error_codes::POLICY_DENIED,
        ProcessError::NotFound(_)
        | ProcessError::NotRunning(_)
        | ProcessError::NoPty(_)
        | ProcessError::Invalid(_) => error_codes::INVALID_PARAMS,
        ProcessError::Spawn(_) | ProcessError::Io(_) => error_codes::INTERNAL_ERROR,
    };
    rpc_error(code, error.to_string())
}

fn memory_scope(value: Option<&str>) -> Result<Option<MemoryScope>, RpcError> {
    match value {
        None => Ok(None),
        Some(value) => MemoryScope::parse(value).map(Some).ok_or_else(|| {
            rpc_error(
                error_codes::INVALID_PARAMS,
                format!("unknown memory scope: {value}"),
            )
        }),
    }
}

fn expand_user_path(raw: &str) -> Result<PathBuf, String> {
    if raw == "~" || raw.starts_with("~/") || raw.starts_with("~\\") {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .ok_or_else(|| "home directory is not available".to_owned())?;
        let rest = raw[1..].trim_start_matches(['/', '\\']);
        let mut path = PathBuf::from(home);
        if !rest.is_empty() {
            path.push(rest);
        }
        return Ok(path);
    }
    Ok(PathBuf::from(raw))
}

fn store_error(error: StoreError) -> RpcError {
    match error {
        StoreError::NotFound(id) => rpc_error(
            error_codes::SESSION_NOT_FOUND,
            format!("session not found: {id}"),
        ),
        StoreError::InvalidName => rpc_error(
            error_codes::INVALID_PARAMS,
            "session name must be 1-160 characters",
        ),
        StoreError::AttachmentNotFound(id) => rpc_error(
            error_codes::INVALID_PARAMS,
            format!("attachment not found: {id}"),
        ),
        StoreError::InvalidAttachment(id) => rpc_error(
            error_codes::INVALID_PARAMS,
            format!("invalid attachment id: {id}"),
        ),
        other => rpc_error(error_codes::INTERNAL_ERROR, other.to_string()),
    }
}

fn capped_tool_access(global: ToolAccess, preset: ToolAccess) -> ToolAccess {
    if global == ToolAccess::Full {
        preset
    } else {
        global
    }
}

fn policy_summary(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Ask => {
            "Workspace paths are enforced; actions selected by policy can require approval."
        }
        ApprovalMode::Plan => {
            "Planning is read-only; edits, shell commands, plugin actions, and git writes are denied."
        }
        ApprovalMode::AcceptEdits => {
            "Workspace edits are auto-approved; shell commands and plugins still require approval."
        }
        ApprovalMode::DontAsk => {
            "Non-denied edits, shell commands, and plugins proceed without an interactive prompt."
        }
        ApprovalMode::Auto => "Uses the configured policy auto-approval settings.",
        ApprovalMode::ReadOnly => {
            "Reads are allowed; edits, shell commands, plugin actions, and git writes are denied."
        }
    }
}

/// Writes the install metadata that sits beside the sessions: a stable
/// installation id plus the running version.
fn write_install_metadata(home: &Path) {
    let id_path = home.join("installation_id");
    if !id_path.exists() {
        let _ = write_file_atomic(&id_path, uuid::Uuid::new_v4().to_string().as_bytes());
    }
    let payload = json!({
        "version": CORE_VERSION,
        "protocol": PROTOCOL_VERSION,
        "event_schema": EVENT_SCHEMA_VERSION,
    });
    let _ = write_file_atomic(&home.join("version.json"), payload.to_string().as_bytes());
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("AGENTS.md");
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = path.with_file_name(format!(".{name}.{}.{stamp}.tmp", std::process::id()));
    if let Err(error) = std::fs::write(&temporary, bytes) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

fn check_writable_dir(path: &Path, name: &str) -> DoctorCheck {
    let result = std::fs::create_dir_all(path).and_then(|()| {
        let probe = path.join(format!(".write-probe-{}", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&probe)?;
            file.write_all(b"ok")?;
            file.sync_all()?;
            drop(file);
            std::fs::remove_file(&probe)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&probe);
        }
        result
    });
    DoctorCheck {
        name: name.to_owned(),
        ok: result.is_ok(),
        detail: match result {
            Ok(()) => path.display().to_string(),
            Err(error) => format!("{}: {error}", path.display()),
        },
    }
}

fn check_shell() -> DoctorCheck {
    let shell = if cfg!(windows) {
        std::env::var("ComSpec").ok()
    } else {
        std::env::var("SHELL").ok()
    };
    DoctorCheck {
        name: "shell".to_owned(),
        ok: shell.is_some(),
        detail: shell.unwrap_or_else(|| "not found".to_owned()),
    }
}

fn check_git() -> DoctorCheck {
    match std::process::Command::new("git").arg("--version").output() {
        Ok(output) if output.status.success() => DoctorCheck {
            name: "git".to_owned(),
            ok: true,
            detail: String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        },
        Ok(output) => DoctorCheck {
            name: "git".to_owned(),
            ok: false,
            detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        },
        Err(error) => DoctorCheck {
            name: "git".to_owned(),
            ok: false,
            detail: error.to_string(),
        },
    }
}

/// Serve JSON-RPC until EOF.
pub fn run_with_io<R: BufRead>(reader: R, emitter: Emitter) -> Result<(), CoreError> {
    run_with_io_args(reader, emitter, None, None)
}

pub fn run_with_io_args<R: BufRead>(
    reader: R,
    emitter: Emitter,
    config_path: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Result<(), CoreError> {
    let mut core = Core::new(ServerContext::resolve(config_path, home), emitter)?;
    for line in reader.lines() {
        match line {
            Ok(line) => {
                if !line.trim().is_empty() {
                    core.handle_line(&line);
                }
            }
            Err(error) => {
                let _ =
                    core.emitter()
                        .respond_error(None, error_codes::PARSE_ERROR, error.to_string());
            }
        }
    }
    core.shutdown();
    Ok(())
}

#[cfg(test)]
mod tests;
