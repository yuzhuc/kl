//! Explicit agent loop. Provider differences never appear here: the loop sees
//! one neutral chat request/stream and one neutral tool call type.

use kl_audit::{AuditRecord, AuditSink};
use kl_policy::{Effect, PolicyEngine, ToolAccess};
use kl_protocol::{ApprovalDecision, AttachmentRef, CoreEvent, exec::UPDATE_PLAN_TOOL_NAME};
use kl_provider::{
    CancellationToken, ChatEvent, ChatMessage, ChatOutcome, ChatRequest, ContentPart,
    ImageAttachment, ModelMetadata, Protocol, Provider, ProviderError, ProviderErrorKind, Role,
    ToolCall, ToolDefinition, Usage,
};
use kl_sandbox::SandboxManager;
use kl_tools::{
    PermissionGate, TOOL_SEARCH_NAME, Tool, ToolContext, ToolError, ToolImage, ToolOutcome,
    ToolRegistry, ToolSearchTool, UserInputGate, tool_search_definition,
};
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod proposed_plan;
use proposed_plan::{PlanSegment, ProposedPlanParser, strip_proposed_plan_blocks};

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub max_iterations: usize,
    pub max_tool_calls_per_turn: usize,
    pub max_tool_output_bytes: usize,
    pub command_timeout: Duration,
    /// Zero means unlimited. Providers that omit usage are estimated conservatively.
    pub max_total_tokens: u64,
    pub tool_access: ToolAccess,
    /// Mirrors Codex Plan mode: the checklist control tool is rejected.
    pub plan_mode: bool,
    /// Maximum total bytes of project instructions injected into the system prompt.
    pub project_doc_max_bytes: usize,
    /// Additional filenames searched after AGENTS.override.md and AGENTS.md.
    pub project_doc_fallback_filenames: Vec<String>,
    /// Directory markers that bound ancestor instruction discovery; empty disables traversal.
    pub project_root_markers: Vec<String>,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_iterations: 12,
            max_tool_calls_per_turn: 32,
            max_tool_output_bytes: 32 * 1024,
            command_timeout: Duration::from_secs(120),
            max_total_tokens: 0,
            tool_access: ToolAccess::Full,
            plan_mode: false,
            project_doc_max_bytes: DEFAULT_PROJECT_DOC_MAX_BYTES,
            project_doc_fallback_filenames: Vec::new(),
            project_root_markers: DEFAULT_PROJECT_ROOT_MARKERS
                .iter()
                .map(|marker| (*marker).to_owned())
                .collect(),
        }
    }
}

/// Retry policy for transient provider failures.
#[derive(Debug, Clone, Copy)]
struct RetryPolicy {
    /// Provider attempts per request, including the first one.
    max_attempts: u32,
    /// Nominal wait before the second attempt; every further wait doubles it.
    base_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay: Duration::from_millis(250),
        }
    }
}

impl RetryPolicy {
    /// Nominal cap of the wait before the attempt that follows `retry`
    /// retries (0-based).
    fn cap(&self, retry: u32) -> Duration {
        self.base_delay.saturating_mul(1u32 << retry.min(16))
    }

    /// Wait before the attempt that follows `retry` retries (0-based). Equal
    /// jitter spreads retries out while staying under the nominal delay.
    fn delay(&self, retry: u32) -> Duration {
        let cap = self.cap(retry);
        cap / 2 + jitter(cap / 2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnStatus {
    Completed,
    Cancelled,
}

impl TurnStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TurnResult {
    pub status: TurnStatus,
    pub text: String,
    pub usage: Usage,
}

#[derive(Debug, Clone)]
pub struct CompactionResult {
    pub history: Vec<ChatMessage>,
    pub omitted_messages: usize,
    pub estimated_tokens: u64,
    /// True when a model written summary replaced the omitted rounds.
    pub summary_used: bool,
    /// The summary that replaced the omitted rounds, when one was produced.
    pub summary: Option<String>,
}

#[derive(Debug, Clone)]
struct CompactionNotice {
    omitted_messages: usize,
    estimated_tokens: u64,
    summary_used: bool,
    summary: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ApprovalRequest {
    pub approval_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub tool: String,
    pub action: String,
    pub resource: String,
    pub resources: Vec<String>,
    pub args: Value,
    pub reason: String,
    pub remember: bool,
    pub proposed_execpolicy_amendment: Option<Vec<String>>,
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: CoreEvent) -> Result<(), AgentError>;
}

pub trait ApprovalGate: Send + Sync {
    fn request(&self, request: ApprovalRequest) -> ApprovalDecision;
}

pub trait AttachmentLoader: Send + Sync {
    fn load(&self, attachment_id: &str) -> Result<kl_provider::ImageData, String>;
}

pub trait AttachmentSink: Send + Sync {
    fn save_image(&self, session_id: &str, image: ToolImage) -> Result<ImageAttachment, String>;
}

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),
    #[error("event sink error: {0}")]
    Event(String),
    #[error("audit error: {0}")]
    Audit(String),
    #[error("tool error: {0}")]
    Tool(String),
    #[error("maximum iterations reached")]
    MaxIterations,
    #[error("token budget exceeded")]
    TokenBudgetExceeded,
    #[error("context window exceeded: {0}")]
    ContextWindowExceeded(String),
    #[error("attachment error: {0}")]
    Attachment(String),
}

enum ProviderMessage {
    Event(ChatEvent),
    Done(Result<ChatOutcome, ProviderError>),
}

/// Explicit agent-loop states. Terminal transitions (completion, cancellation,
/// failure and max iterations) return from the loop directly.
#[derive(Debug)]
enum TurnState {
    Model {
        iteration: usize,
    },
    Tools {
        iteration: usize,
        calls: Vec<ToolCall>,
        index: usize,
    },
}

#[derive(Debug, Clone)]
pub struct SteerMessage {
    pub text: String,
    pub attachments: Vec<AttachmentRef>,
    pub attachment_ids: Vec<String>,
    pub message: ChatMessage,
}

pub trait TurnSteer: Send + Sync {
    fn drain(&self) -> Vec<SteerMessage>;
    fn take_or_close(&self) -> Option<Vec<SteerMessage>>;
    fn close_and_take(&self) -> Vec<SteerMessage>;
    fn close(&self);
}

#[derive(Default)]
struct SteerMailboxState {
    open: bool,
    pending: VecDeque<SteerMessage>,
}

pub struct SteerMailbox {
    state: Mutex<SteerMailboxState>,
}

impl SteerMailbox {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(SteerMailboxState {
                open: true,
                pending: VecDeque::new(),
            }),
        }
    }

    pub fn push(&self, message: SteerMessage) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if !state.open {
            return false;
        }
        state.pending.push_back(message);
        true
    }
}

impl TurnSteer for SteerMailbox {
    fn drain(&self) -> Vec<SteerMessage> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if !state.open {
            return Vec::new();
        }
        state.pending.drain(..).collect()
    }

    fn take_or_close(&self) -> Option<Vec<SteerMessage>> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if !state.open {
            return None;
        }
        if state.pending.is_empty() {
            state.open = false;
            return None;
        }
        Some(state.pending.drain(..).collect())
    }

    fn close_and_take(&self) -> Vec<SteerMessage> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.open = false;
        state.pending.drain(..).collect()
    }

    fn close(&self) {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .open = false;
    }
}

pub struct Agent {
    provider: Arc<dyn Provider>,
    metadata: ModelMetadata,
    tools: Arc<ToolRegistry>,
    policy: Arc<PolicyEngine>,
    sandbox: Arc<SandboxManager>,
    audit: Arc<dyn AuditSink>,
    config: AgentConfig,
    retry: RetryPolicy,
    system_prompt: String,
    attachment_loader: Option<Arc<dyn AttachmentLoader>>,
    attachment_sink: Option<Arc<dyn AttachmentSink>>,
    user_input_gate: Option<Arc<dyn UserInputGate>>,
    permission_gate: Option<Arc<dyn PermissionGate>>,
    turn_steer: Option<Arc<dyn TurnSteer>>,
    output_schema: Option<Value>,
    reasoning_summary: Option<String>,
    output_verbosity: Option<String>,
    prompt_cache_key: Option<String>,
    prompt_cache_ttl: Option<String>,
    web_search: bool,
    discovered_tools: Arc<Mutex<HashSet<String>>>,
}

impl Agent {
    pub fn new(
        provider: Arc<dyn Provider>,
        metadata: ModelMetadata,
        tools: Arc<ToolRegistry>,
        policy: Arc<PolicyEngine>,
        sandbox: Arc<SandboxManager>,
        audit: Arc<dyn AuditSink>,
        config: AgentConfig,
    ) -> Self {
        let mut system_prompt = system_prompt_with_config(policy.workspace(), &config);
        if !config.plan_mode && tools.get(UPDATE_PLAN_TOOL_NAME).is_some() {
            system_prompt.push_str(
                "\n\nUse update_plan to track non-trivial multi-step work. Keep at most one step \
                 in_progress, mark completed steps before moving on, and do not repeat the full \
                 plan after calling the tool.",
            );
        }
        if config.plan_mode {
            system_prompt.push_str(
                "\n\nPlan mode: inspect and design without modifying files. When ready, present the \
                 complete implementation plan inside a standalone <proposed_plan> block with one \
                 tag per line. Do not call update_plan in Plan mode.",
            );
        }
        Self {
            provider,
            metadata,
            tools,
            policy,
            sandbox,
            audit,
            config,
            retry: RetryPolicy::default(),
            system_prompt,
            attachment_loader: None,
            attachment_sink: None,
            user_input_gate: None,
            permission_gate: None,
            turn_steer: None,
            output_schema: None,
            reasoning_summary: None,
            output_verbosity: None,
            prompt_cache_key: None,
            prompt_cache_ttl: None,
            web_search: false,
            discovered_tools: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn with_discovered_tools(mut self, discovered: Arc<Mutex<HashSet<String>>>) -> Self {
        self.discovered_tools = discovered;
        self
    }

    pub fn metadata(&self) -> &ModelMetadata {
        &self.metadata
    }

    pub fn with_attachment_loader(mut self, loader: Arc<dyn AttachmentLoader>) -> Self {
        self.attachment_loader = Some(loader);
        self
    }

    pub fn with_attachment_sink(mut self, sink: Arc<dyn AttachmentSink>) -> Self {
        self.attachment_sink = Some(sink);
        self
    }

    pub fn with_user_input_gate(mut self, gate: Arc<dyn UserInputGate>) -> Self {
        self.user_input_gate = Some(gate);
        self
    }

    pub fn with_permission_gate(mut self, gate: Arc<dyn PermissionGate>) -> Self {
        self.permission_gate = Some(gate);
        self
    }

    pub fn with_turn_steer(mut self, steer: Arc<dyn TurnSteer>) -> Self {
        self.turn_steer = Some(steer);
        self
    }

    pub fn with_output_schema(mut self, schema: Option<Value>) -> Self {
        self.output_schema = schema;
        self
    }

    pub fn with_reasoning_summary(mut self, summary: Option<String>) -> Self {
        self.reasoning_summary = summary;
        self
    }

    pub fn with_output_verbosity(mut self, verbosity: Option<String>) -> Self {
        self.output_verbosity = verbosity;
        self
    }

    pub fn with_prompt_cache_key(mut self, key: Option<String>) -> Self {
        self.prompt_cache_key = key;
        self
    }

    pub fn with_prompt_cache_ttl(mut self, ttl: Option<String>) -> Self {
        self.prompt_cache_ttl = ttl;
        self
    }

    pub fn with_web_search(mut self, enabled: bool) -> Self {
        self.web_search = enabled;
        self
    }

    fn inject_steers(
        &self,
        steers: Vec<SteerMessage>,
        turn_id: &str,
        history: &mut Vec<ChatMessage>,
        sink: &dyn EventSink,
    ) -> Result<(), AgentError> {
        for steer in steers {
            sink.emit(CoreEvent::UserMessage {
                turn_id: turn_id.to_owned(),
                text: steer.text,
                attachments: steer.attachments,
            })?;
            history.push(steer.message);
        }
        Ok(())
    }

    /// Appends extra instructions to the system prompt.
    pub fn with_system_prompt(mut self, extra: &str) -> Self {
        let extra = extra.trim();
        if !extra.is_empty() {
            self.system_prompt.push_str("\n\n");
            self.system_prompt.push_str(extra);
            self.system_prompt.push('\n');
        }
        self
    }

    /// Compacts a session history to fit the context budget.
    ///
    /// Rounds that no longer fit are replaced by a model written summary
    /// while the most recent rounds stay verbatim. When the provider call
    /// fails the mechanical trim is used instead, so a session is never lost.
    pub fn compact_history(&self, history: &[ChatMessage]) -> Result<CompactionResult, AgentError> {
        let request = self.request_for(history);
        if !history.iter().any(|message| message.role == Role::User) {
            return Ok(CompactionResult {
                history: history.to_vec(),
                omitted_messages: 0,
                estimated_tokens: estimate_history_tokens(
                    &self.system_prompt,
                    &request.tools,
                    history,
                ),
                summary_used: false,
                summary: None,
            });
        }
        let budget = effective_context_budget(&self.metadata);
        let mechanical = compact_history(history, &self.system_prompt, &request.tools, budget);
        // The mechanical trim drops whole rounds and leaves a marker behind.
        // That loses the content, so the model is asked to summarize them.
        let loses_rounds = match &mechanical {
            None => true,
            Some(compacted) => compacted
                .iter()
                .any(|message| compaction_omitted(message).is_some()),
        };
        if loses_rounds {
            if let Some((compacted, summary, omitted)) =
                self.summarize_history(history, &request.tools, budget)
            {
                let estimated_tokens =
                    estimate_history_tokens(&self.system_prompt, &request.tools, &compacted);
                return Ok(CompactionResult {
                    history: compacted,
                    omitted_messages: omitted,
                    estimated_tokens,
                    summary_used: true,
                    summary: Some(summary),
                });
            }
        }
        let compacted = mechanical.ok_or_else(|| {
            AgentError::ContextWindowExceeded(format!(
                "history cannot be compacted within budget {budget}"
            ))
        })?;
        let previous_omitted = history
            .iter()
            .filter_map(compaction_omitted)
            .fold(0usize, usize::saturating_add);
        let total_omitted = compacted
            .iter()
            .filter_map(compaction_omitted)
            .fold(0usize, usize::saturating_add);
        let estimated_tokens =
            estimate_history_tokens(&self.system_prompt, &request.tools, &compacted);
        Ok(CompactionResult {
            history: compacted,
            omitted_messages: total_omitted.saturating_sub(previous_omitted),
            estimated_tokens,
            summary_used: false,
            summary: None,
        })
    }

    /// Replaces the oldest rounds with a model written summary and keeps the
    /// most recent rounds verbatim. Returns None when the provider cannot be
    /// reached or when the summarized history would not fit the budget, so
    /// the caller can fall back to the mechanical trim.
    fn summarize_history(
        &self,
        history: &[ChatMessage],
        tools: &[ToolDefinition],
        budget: u64,
    ) -> Option<(Vec<ChatMessage>, String, usize)> {
        let mut systems: Vec<ChatMessage> = Vec::new();
        let mut previous_summaries: Vec<String> = Vec::new();
        let mut conversation: Vec<ChatMessage> = Vec::new();
        for message in history {
            if compaction_omitted(message).is_some() {
                continue;
            }
            match message.role {
                Role::System if message.text().starts_with(SUMMARY_HEADER) => {
                    previous_summaries.push(message.text().to_owned());
                }
                Role::System => systems.push(message.clone()),
                _ => conversation.push(message.clone()),
            }
        }
        let rounds = split_rounds(&conversation);
        if rounds.len() < 2 {
            return None;
        }
        let summary_tokens = (budget / 4).clamp(64, SUMMARY_MAX_OUTPUT_TOKENS);
        let allowance = summary_tokens.saturating_add(SUMMARY_TOKEN_MARGIN);
        let max_keep = rounds
            .len()
            .saturating_sub(1)
            .min(SUMMARY_KEEP_RECENT_ROUNDS);
        let mut keep = 0usize;
        let mut tail: Vec<ChatMessage> = Vec::new();
        for candidate in 1..=max_keep {
            let candidate_tail: Vec<ChatMessage> = rounds[rounds.len() - candidate..]
                .iter()
                .flatten()
                .cloned()
                .collect();
            let mut probe = systems.clone();
            probe.extend(candidate_tail.iter().cloned());
            let tokens = estimate_history_tokens(&self.system_prompt, tools, &probe);
            if tokens.saturating_add(allowance) <= budget {
                keep = candidate;
                tail = candidate_tail;
            } else {
                break;
            }
        }
        if keep == 0 {
            return None;
        }
        let old = &rounds[..rounds.len() - keep];
        let dropped: usize = old.iter().map(|round| round.len()).sum();
        let previously_omitted = history
            .iter()
            .filter_map(compaction_omitted)
            .fold(0usize, usize::saturating_add);
        let mut transcript = String::new();
        for previous in &previous_summaries {
            transcript.push_str(previous);
            transcript.push('\n');
        }
        transcript.push_str(&render_rounds(old));
        let summary = self.request_summary(&transcript, summary_tokens)?;
        let summary =
            truncate_chars_keep_ends(&summary, (summary_tokens as usize).saturating_mul(3));
        let mut compacted = systems;
        compacted.push(ChatMessage::system(format!("{SUMMARY_HEADER}\n{summary}")));
        if previously_omitted.saturating_add(dropped) > 0 {
            compacted.push(compaction_marker(
                previously_omitted.saturating_add(dropped),
            ));
        }
        compacted.extend(tail);
        if estimate_history_tokens(&self.system_prompt, tools, &compacted) >= budget {
            return None;
        }
        Some((compacted, summary, dropped))
    }

    /// Summarizes the visible conversation without mutating history or tools.
    pub fn recap_history(&self, history: &[ChatMessage]) -> Result<String, AgentError> {
        let rounds = split_rounds(history);
        let transcript = render_rounds(&rounds);
        let max_tokens = RECAP_MAX_OUTPUT_TOKENS
            .min(u64::from(self.metadata.max_output_tokens))
            .max(1);
        let input_tokens = u64::from(self.metadata.context_window)
            .saturating_sub(max_tokens)
            .saturating_sub(64)
            .max(256);
        let transcript =
            truncate_chars_keep_ends(&transcript, (input_tokens as usize).saturating_mul(3));
        let mut request = ChatRequest::new(
            self.metadata.model.clone(),
            vec![ChatMessage::user(transcript)],
        );
        request.system = RECAP_INSTRUCTIONS.to_owned();
        request.max_tokens = max_tokens as u32;
        self.provider.begin_turn();
        let cancel = CancellationToken::new();
        let outcome = stream_with_retry(
            self.provider.as_ref(),
            &request,
            &cancel,
            &self.retry,
            &mut |_event| {},
        )?;
        let summary = outcome.text.trim();
        if summary.is_empty() {
            return Err(AgentError::Provider(ProviderError::new(
                ProviderErrorKind::InvalidResponse,
                "recap returned an empty response",
            )));
        }
        Ok(summary.to_owned())
    }

    /// Asks the model for a summary of the older rounds. The request is not
    /// part of the conversation and never reaches the user interface.
    fn request_summary(&self, transcript: &str, max_tokens: u64) -> Option<String> {
        let input_budget = u64::from(self.metadata.context_window)
            .saturating_sub(u64::from(self.metadata.max_output_tokens))
            .saturating_sub(max_tokens)
            .saturating_sub(SUMMARY_TOKEN_MARGIN);
        // shortcut: a transcript longer than one context window is summarized
        // from its head and tail only, upgrade to chunked summaries when
        // sessions regularly exceed the window.
        let transcript =
            truncate_chars_keep_ends(transcript, (input_budget as usize).saturating_mul(3));
        let mut request = ChatRequest::new(
            self.metadata.model.clone(),
            vec![ChatMessage::user(transcript)],
        );
        request.system = SUMMARY_INSTRUCTIONS.to_owned();
        request.max_tokens = max_tokens.min(u32::MAX as u64) as u32;
        let cancel = CancellationToken::new();
        let mut ignore = |_event: ChatEvent| {};
        let outcome = self
            .provider
            .stream_chat(&request, &cancel, &mut ignore)
            .ok()?;
        let text = outcome.text.trim();
        if text.is_empty() {
            return None;
        }
        Some(text.to_owned())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        prompt: &str,
        history: &mut Vec<ChatMessage>,
        cancel: Arc<AtomicBool>,
        sink: &dyn EventSink,
        approvals: &dyn ApprovalGate,
    ) -> Result<TurnResult, AgentError> {
        self.run_turn_message(
            session_id,
            turn_id,
            ChatMessage::user(prompt),
            history,
            cancel,
            sink,
            approvals,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_turn_with_content(
        &self,
        session_id: &str,
        turn_id: &str,
        content: Vec<ContentPart>,
        history: &mut Vec<ChatMessage>,
        cancel: Arc<AtomicBool>,
        sink: &dyn EventSink,
        approvals: &dyn ApprovalGate,
    ) -> Result<TurnResult, AgentError> {
        self.run_turn_message(
            session_id,
            turn_id,
            ChatMessage::user_with_content(content),
            history,
            cancel,
            sink,
            approvals,
        )
    }

    /// Runs an automatic continuation turn. The prompt remains in model history
    /// for continuity but is marked internal so transcript projection hides it.
    #[allow(clippy::too_many_arguments)]
    pub fn run_turn_internal(
        &self,
        session_id: &str,
        turn_id: &str,
        prompt: &str,
        history: &mut Vec<ChatMessage>,
        cancel: Arc<AtomicBool>,
        sink: &dyn EventSink,
        approvals: &dyn ApprovalGate,
    ) -> Result<TurnResult, AgentError> {
        self.run_turn_message(
            session_id,
            turn_id,
            ChatMessage::internal_user(prompt),
            history,
            cancel,
            sink,
            approvals,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn run_turn_message(
        &self,
        session_id: &str,
        turn_id: &str,
        user_message: ChatMessage,
        history: &mut Vec<ChatMessage>,
        cancel: Arc<AtomicBool>,
        sink: &dyn EventSink,
        approvals: &dyn ApprovalGate,
    ) -> Result<TurnResult, AgentError> {
        self.provider.begin_turn();
        let mut usage = Usage::default();
        history.push(user_message);
        sink.emit(CoreEvent::TurnStarted {
            turn_id: turn_id.to_owned(),
        })?;

        let mut plan_parser = self.config.plan_mode.then(ProposedPlanParser::new);
        let mut state = TurnState::Model { iteration: 0 };
        loop {
            if cancel.load(Ordering::Relaxed) {
                return self.finish_cancelled(turn_id, history, sink, usage);
            }
            if let Some(steer) = &self.turn_steer {
                let pending = steer.drain();
                if !pending.is_empty() {
                    self.inject_steers(pending, turn_id, history, sink)?;
                }
            }

            state = match state {
                TurnState::Model { iteration } => {
                    if iteration >= self.config.max_iterations {
                        let message = format!(
                            "agent stopped after {} iterations without a final answer",
                            self.config.max_iterations
                        );
                        sink.emit(CoreEvent::TurnFailed {
                            turn_id: turn_id.to_owned(),
                            message: message.clone(),
                        })?;
                        return Err(AgentError::MaxIterations);
                    }

                    let (request, compaction) = self.prepare_request(history)?;
                    if let Some(compaction) = compaction {
                        sink.emit(CoreEvent::ContextCompacted {
                            trigger: "turn.auto".to_owned(),
                            omitted_messages: compaction.omitted_messages,
                            estimated_tokens: compaction.estimated_tokens,
                            summary_used: compaction.summary_used,
                            summary: compaction.summary,
                        })?;
                    }

                    let estimated_input = estimate_request_tokens(&request);
                    let (outcome, history_text) = match self.stream_provider(
                        request,
                        cancel.clone(),
                        sink,
                        turn_id,
                        plan_parser.as_mut(),
                    ) {
                        Ok(outcome) => outcome,
                        Err(AgentError::Provider(error))
                            if error.kind == ProviderErrorKind::Cancelled =>
                        {
                            return self.finish_cancelled(turn_id, history, sink, usage);
                        }
                        Err(error) => {
                            let _ = sink.emit(CoreEvent::TurnFailed {
                                turn_id: turn_id.to_owned(),
                                message: error.to_string(),
                            });
                            return Err(error);
                        }
                    };

                    if outcome.usage.input_tokens + outcome.usage.output_tokens == 0 {
                        usage.input_tokens += estimated_input;
                        usage.output_tokens += estimate_outcome_tokens(&outcome);
                    } else {
                        usage.input_tokens += outcome.usage.input_tokens;
                        usage.output_tokens += outcome.usage.output_tokens;
                    }
                    if self.config.max_total_tokens > 0
                        && usage.input_tokens + usage.output_tokens > self.config.max_total_tokens
                    {
                        let message = format!(
                            "token budget exceeded: {} > {}",
                            usage.input_tokens + usage.output_tokens,
                            self.config.max_total_tokens
                        );
                        sink.emit(CoreEvent::TurnFailed {
                            turn_id: turn_id.to_owned(),
                            message: message.clone(),
                        })?;
                        return Err(AgentError::TokenBudgetExceeded);
                    }
                    if cancel.load(Ordering::Relaxed) {
                        return self.finish_cancelled(turn_id, history, sink, usage);
                    }

                    if outcome.tool_calls.is_empty() {
                        let pending = self
                            .turn_steer
                            .as_ref()
                            .and_then(|steer| steer.take_or_close());
                        if let Some(pending) = pending {
                            history.push(ChatMessage::assistant_with_text(
                                history_text.unwrap_or(outcome.text),
                                Vec::new(),
                            ));
                            self.inject_steers(pending, turn_id, history, sink)?;
                            state = TurnState::Model {
                                iteration: iteration + 1,
                            };
                            continue;
                        }
                        history.push(ChatMessage::assistant_with_text(
                            history_text.unwrap_or_else(|| outcome.text.clone()),
                            Vec::new(),
                        ));
                        let cost_usd = usage_cost_usd(&self.metadata, &usage);
                        sink.emit(CoreEvent::TurnCompleted {
                            turn_id: turn_id.to_owned(),
                            status: TurnStatus::Completed.as_str().to_owned(),
                            text: outcome.text.clone(),
                            input_tokens: usage.input_tokens,
                            output_tokens: usage.output_tokens,
                            cost_usd,
                        })?;
                        return Ok(TurnResult {
                            status: TurnStatus::Completed,
                            text: outcome.text,
                            usage,
                        });
                    }

                    if outcome.tool_calls.len() > self.config.max_tool_calls_per_turn {
                        let message = format!(
                            "tool call limit exceeded: {} > {}",
                            outcome.tool_calls.len(),
                            self.config.max_tool_calls_per_turn
                        );
                        sink.emit(CoreEvent::TurnFailed {
                            turn_id: turn_id.to_owned(),
                            message: message.clone(),
                        })?;
                        return Err(AgentError::Tool(message));
                    }
                    let calls = outcome.tool_calls.clone();
                    history.push(ChatMessage::assistant_with_text(
                        history_text.unwrap_or(outcome.text),
                        outcome.tool_calls,
                    ));
                    TurnState::Tools {
                        iteration,
                        calls,
                        index: 0,
                    }
                }
                TurnState::Tools {
                    iteration,
                    calls,
                    index,
                } => {
                    if index == 0 && calls.len() > 1 && self.can_parallelize(&calls) {
                        let results = self.execute_tool_batch(
                            session_id, turn_id, &calls, &cancel, sink, approvals,
                        );
                        history.extend(results);
                        if cancel.load(Ordering::Relaxed) {
                            return self.finish_cancelled(turn_id, history, sink, usage);
                        }
                        TurnState::Model {
                            iteration: iteration + 1,
                        }
                    } else if index >= calls.len() {
                        TurnState::Model {
                            iteration: iteration + 1,
                        }
                    } else {
                        let call = &calls[index];
                        let result = self
                            .execute_tool_call(session_id, turn_id, call, &cancel, sink, approvals);
                        history.push(result);
                        if cancel.load(Ordering::Relaxed) {
                            return self.finish_cancelled(turn_id, history, sink, usage);
                        }
                        TurnState::Tools {
                            iteration,
                            calls,
                            index: index + 1,
                        }
                    }
                }
            };
        }
    }

    fn stream_provider(
        &self,
        request: ChatRequest,
        cancel: Arc<AtomicBool>,
        sink: &dyn EventSink,
        turn_id: &str,
        mut plan_parser: Option<&mut ProposedPlanParser>,
    ) -> Result<(ChatOutcome, Option<String>), AgentError> {
        let mut saw_text_delta = false;
        let mut streamed_text = String::new();
        let (sender, receiver) = mpsc::channel();
        let provider = self.provider.clone();
        let token = CancellationToken::from_arc(cancel.clone());
        let worker_token = token.clone();
        let retry = self.retry;
        let mut worker = Some(std::thread::spawn(move || {
            let result = stream_with_retry(
                provider.as_ref(),
                &request,
                &worker_token,
                &retry,
                &mut |event| {
                    let _ = sender.send(ProviderMessage::Event(event));
                },
            );
            let _ = sender.send(ProviderMessage::Done(result));
        }));

        loop {
            if cancel.load(Ordering::Relaxed) {
                token.cancel();
                if !join_worker(&mut worker, Duration::from_secs(2)) {
                    return Err(AgentError::Provider(ProviderError::new(
                        ProviderErrorKind::Transport,
                        "provider worker did not stop within 2 seconds",
                    )));
                }
                return Err(AgentError::Provider(ProviderError::cancelled()));
            }
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(ProviderMessage::Event(event)) => {
                    let mapped = match event {
                        ChatEvent::TextDelta(text) => {
                            if let Some(parser) = plan_parser.as_deref_mut() {
                                saw_text_delta |= !text.is_empty();
                                streamed_text.push_str(&text);
                                emit_plan_segments(parser.push_str(&text), turn_id, sink)?;
                                None
                            } else if text.is_empty() {
                                None
                            } else {
                                Some(CoreEvent::TurnDelta {
                                    turn_id: turn_id.to_owned(),
                                    text,
                                })
                            }
                        }
                        ChatEvent::ReasoningDelta(text) => Some(CoreEvent::TurnReasoning {
                            turn_id: turn_id.to_owned(),
                            text,
                        }),
                        ChatEvent::WebSearch {
                            call_id,
                            status,
                            query,
                        } => Some(CoreEvent::WebSearch {
                            turn_id: turn_id.to_owned(),
                            call_id,
                            status: match status.as_str() {
                                "completed" => kl_protocol::exec::WebSearchStatus::Completed,
                                "failed" | "cancelled" => {
                                    kl_protocol::exec::WebSearchStatus::Failed
                                }
                                _ => kl_protocol::exec::WebSearchStatus::InProgress,
                            },
                            query,
                        }),
                        ChatEvent::ToolCallDelta { .. } | ChatEvent::Usage(_) => None,
                    };
                    if let Some(mapped) = mapped {
                        sink.emit(mapped)?;
                    }
                }
                Ok(ProviderMessage::Done(Ok(mut outcome))) => {
                    join_worker(&mut worker, Duration::from_secs(1));
                    let mut history_text = None;
                    if let Some(parser) = plan_parser.as_deref_mut() {
                        let segments = if saw_text_delta {
                            parser.finish()
                        } else {
                            let mut segments = parser.push_str(&outcome.text);
                            segments.extend(parser.finish());
                            segments
                        };
                        emit_plan_segments(segments, turn_id, sink)?;
                        history_text = Some(if outcome.text.is_empty() {
                            std::mem::take(&mut streamed_text)
                        } else {
                            outcome.text.clone()
                        });
                        outcome.text = strip_proposed_plan_blocks(&outcome.text);
                    }
                    return Ok((outcome, history_text));
                }
                Ok(ProviderMessage::Done(Err(error))) => {
                    join_worker(&mut worker, Duration::from_secs(1));
                    if cancel.load(Ordering::Relaxed) {
                        return Err(AgentError::Provider(ProviderError::cancelled()));
                    }
                    return Err(error.into());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    token.cancel();
                    join_worker(&mut worker, Duration::from_secs(2));
                    return Err(AgentError::Provider(ProviderError::new(
                        ProviderErrorKind::Transport,
                        "provider stream disconnected",
                    )));
                }
            }
        }
    }

    fn request_for(&self, history: &[ChatMessage]) -> ChatRequest {
        // The compaction summary is a system message, but some providers
        // ignore system messages inside the message list, so it is folded
        // into the system prompt.
        let mut system = self.system_prompt.clone();
        let mut messages = Vec::with_capacity(history.len());
        for message in history {
            if message.role == Role::System && message.text().starts_with(SUMMARY_HEADER) {
                if !system.is_empty() {
                    system.push_str("\n\n");
                }
                system.push_str(&message.text());
            } else {
                messages.push(message.clone());
            }
        }
        let mut request = ChatRequest::new(self.metadata.model.clone(), messages);
        request.max_tokens = self.metadata.max_output_tokens;
        request.system = system;
        let capabilities = self.metadata.capabilities();
        if capabilities.tools {
            let discovered = self
                .discovered_tools
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone();
            request.tools = self.tools.definitions_for(&discovered);
            if !capabilities.vision {
                request.tools.retain(|definition| {
                    !self
                        .tools
                        .get(&definition.name)
                        .is_some_and(|tool| tool.requires_vision())
                });
            }
            if self.tools.has_deferred() {
                request.tools.push(tool_search_definition());
                request
                    .tools
                    .sort_by(|left, right| left.name.cmp(&right.name));
            }
        }
        request.reasoning_effort = self.metadata.reasoning_effort.clone();
        request.output_schema = self.output_schema.clone();
        if capabilities.reasoning_summary {
            request.reasoning_summary = self.reasoning_summary.clone();
        }
        if capabilities.output_verbosity {
            request.output_verbosity = self.output_verbosity.clone();
        }
        if capabilities.prompt_cache {
            request.prompt_cache_key = self.prompt_cache_key.clone();
            if self.metadata.protocol == Protocol::OpenAiResponses {
                request.prompt_cache_ttl = self.prompt_cache_ttl.clone();
            }
        }
        request.web_search = self.web_search && capabilities.search_tool;
        request
    }

    fn hydrate_images(&self, request: &mut ChatRequest) -> Result<(), AgentError> {
        for message in &request.messages {
            for part in &message.content {
                if let ContentPart::Image(image) = part {
                    if request.images.contains_key(&image.attachment_id) {
                        continue;
                    }
                    let loader = self.attachment_loader.as_ref().ok_or_else(|| {
                        AgentError::Attachment(format!(
                            "no attachment loader for {}",
                            image.attachment_id
                        ))
                    })?;
                    let data = loader
                        .load(&image.attachment_id)
                        .map_err(AgentError::Attachment)?;
                    request.images.insert(image.attachment_id.clone(), data);
                }
            }
        }
        Ok(())
    }

    fn prepare_request(
        &self,
        history: &mut Vec<ChatMessage>,
    ) -> Result<(ChatRequest, Option<CompactionNotice>), AgentError> {
        let mut request = self.request_for(history);
        if !self.metadata.capabilities().vision
            && request.messages.iter().any(|message| {
                message
                    .content
                    .iter()
                    .any(|part| matches!(part, ContentPart::Image(_)))
            })
        {
            return Err(AgentError::Attachment(format!(
                "model `{}/{}` does not support image input",
                self.metadata.provider, self.metadata.model
            )));
        }
        let budget = effective_context_budget(&self.metadata);
        let estimated = estimate_context_tokens(&request);
        if estimated <= budget {
            self.hydrate_images(&mut request)?;
            return Ok((request, None));
        }

        let compacted = self.compact_history(history)?;
        let mut request = self.request_for(&compacted.history);
        if compacted.estimated_tokens >= budget {
            return Err(AgentError::ContextWindowExceeded(format!(
                "compacted request uses {} input tokens, budget is {budget}",
                compacted.estimated_tokens
            )));
        }
        let notice = CompactionNotice {
            omitted_messages: compacted.omitted_messages,
            estimated_tokens: compacted.estimated_tokens,
            summary_used: compacted.summary_used,
            summary: compacted.summary,
        };
        *history = compacted.history;
        self.hydrate_images(&mut request)?;
        Ok((request, Some(notice)))
    }

    fn finish_cancelled(
        &self,
        turn_id: &str,
        history: &mut Vec<ChatMessage>,
        sink: &dyn EventSink,
        usage: Usage,
    ) -> Result<TurnResult, AgentError> {
        history.push(ChatMessage::assistant_with_text(
            "Cancelled by user.",
            Vec::new(),
        ));
        sink.emit(CoreEvent::TurnCompleted {
            turn_id: turn_id.to_owned(),
            status: TurnStatus::Cancelled.as_str().to_owned(),
            text: "Cancelled by user.".to_owned(),
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cost_usd: usage_cost_usd(&self.metadata, &usage),
        })?;
        Ok(TurnResult {
            status: TurnStatus::Cancelled,
            text: "Cancelled by user.".to_owned(),
            usage,
        })
    }

    fn can_parallelize(&self, calls: &[ToolCall]) -> bool {
        if !self.metadata.capabilities().parallel_tools {
            return false;
        }
        calls.iter().all(|call| {
            let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
                return false;
            };
            self.tools
                .get(&call.name)
                .is_some_and(|tool| tool.concurrency_safe(&args))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_tool_batch(
        &self,
        session_id: &str,
        turn_id: &str,
        calls: &[ToolCall],
        cancel: &AtomicBool,
        sink: &dyn EventSink,
        approvals: &dyn ApprovalGate,
    ) -> Vec<ChatMessage> {
        const MAX_WORKERS: usize = 10;
        let results: Vec<Mutex<Option<ChatMessage>>> =
            (0..calls.len()).map(|_| Mutex::new(None)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..calls.len().min(MAX_WORKERS) {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(call) = calls.get(index) else {
                            break;
                        };
                        let result = self
                            .execute_tool_call(session_id, turn_id, call, cancel, sink, approvals);
                        *results[index]
                            .lock()
                            .unwrap_or_else(|error| error.into_inner()) = Some(result);
                    }
                });
            }
        });
        results
            .into_iter()
            .enumerate()
            .map(|(index, result)| {
                result
                    .into_inner()
                    .unwrap_or_else(|error| error.into_inner())
                    .unwrap_or_else(|| {
                        ChatMessage::tool(
                            &calls[index].id,
                            error_payload("parallel tool did not run"),
                        )
                    })
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_tool_call(
        &self,
        session_id: &str,
        turn_id: &str,
        call: &ToolCall,
        cancel: &AtomicBool,
        sink: &dyn EventSink,
        approvals: &dyn ApprovalGate,
    ) -> ChatMessage {
        let error_message = |payload: String| ChatMessage::tool(&call.id, payload);
        if !self.metadata.capabilities().tools {
            return error_message(error_payload("model does not support tool calls"));
        }
        let args: Value = match serde_json::from_str(&call.arguments) {
            Ok(args) => args,
            Err(error) => {
                let message = format!("invalid JSON arguments: {error}");
                if let Err(audit_error) = self.record_failure(
                    session_id,
                    turn_id,
                    call,
                    "invalid",
                    "",
                    "invalid",
                    &Value::Null,
                    &message,
                    sink,
                ) {
                    return error_message(error_payload(&audit_error.to_string()));
                }
                return error_message(error_payload(&message));
            }
        };

        let tool: Option<Arc<dyn Tool>> = if call.name == TOOL_SEARCH_NAME
            && self.tools.has_deferred()
        {
            Some(Arc::new(ToolSearchTool::new(
                self.tools.clone(),
                self.discovered_tools.clone(),
            )))
        } else {
            let active = self
                .discovered_tools
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .contains(&call.name);
            if self.tools.is_deferred(&call.name) && !active {
                let message = format!(
                    "tool `{}` is deferred; call {TOOL_SEARCH_NAME} before using it",
                    call.name
                );
                if let Err(audit_error) = self.record_failure(
                    session_id, turn_id, call, "deferred", "", "deferred", &args, &message, sink,
                ) {
                    return error_message(error_payload(&audit_error.to_string()));
                }
                return error_message(error_payload(&message));
            }
            self.tools.get(&call.name)
        };
        let Some(tool) = tool else {
            let message = format!("unknown tool: {}", call.name);
            if let Err(audit_error) = self.record_failure(
                session_id, turn_id, call, "unknown", "", "unknown", &args, &message, sink,
            ) {
                return error_message(error_payload(&audit_error.to_string()));
            }
            return error_message(error_payload(&message));
        };

        if call.name == UPDATE_PLAN_TOOL_NAME && self.config.plan_mode {
            let message =
                "update_plan is a TODO/checklist tool and is not allowed in Plan mode".to_owned();
            if let Err(audit_error) = self.record_failure(
                session_id,
                turn_id,
                call,
                tool.name(),
                "read",
                "plan_mode",
                &args,
                &message,
                sink,
            ) {
                return error_message(error_payload(&audit_error.to_string()));
            }
            return error_message(error_payload(&message));
        }

        if tool.requires_vision() && !self.metadata.capabilities().vision {
            let message = format!(
                "{} is not allowed because this model does not support image inputs",
                tool.name()
            );
            if let Err(audit_error) = self.record_failure(
                session_id,
                turn_id,
                call,
                tool.name(),
                "unsupported",
                "deny",
                &args,
                &message,
                sink,
            ) {
                return error_message(error_payload(&audit_error.to_string()));
            }
            return error_message(error_payload(&message));
        }

        if let Err(error) = tool.validate(&args) {
            let message = error.to_string();
            if let Err(audit_error) = self.record_failure(
                session_id,
                turn_id,
                call,
                tool.name(),
                "invalid",
                "invalid",
                &args,
                &message,
                sink,
            ) {
                return error_message(error_payload(&audit_error.to_string()));
            }
            return error_message(error_payload(&message));
        }

        let requests = tool
            .policy_requests_for(self.policy.workspace(), &args)
            .and_then(|requests| {
                if requests.is_empty() {
                    Err(ToolError::InvalidArgs(
                        "tool returned no policy requests".to_owned(),
                    ))
                } else {
                    Ok(requests)
                }
            });
        let requests = match requests {
            Ok(requests) => requests,
            Err(error) => {
                let message = error.to_string();
                if let Err(audit_error) = self.record_failure(
                    session_id,
                    turn_id,
                    call,
                    tool.name(),
                    "invalid",
                    "invalid",
                    &args,
                    &message,
                    sink,
                ) {
                    return error_message(error_payload(&audit_error.to_string()));
                }
                return error_message(error_payload(&message));
            }
        };

        let evaluations = requests
            .iter()
            .map(|request| {
                self.policy.evaluate_with_access(
                    self.config.tool_access,
                    request.action,
                    &request.resource,
                )
            })
            .collect::<Vec<_>>();
        let denied = requests
            .iter()
            .zip(&evaluations)
            .find(|(_, evaluation)| evaluation.effect == Effect::Deny);
        let (audit_request, audit_evaluation) = denied.unwrap_or((&requests[0], &evaluations[0]));
        let audit_resource = if requests.len() == 1 || denied.is_some() {
            audit_evaluation
                .resolved
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| audit_request.resource.clone())
        } else {
            requests
                .iter()
                .map(|request| request.resource.clone())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut audit = AuditRecord::new(
            session_id,
            turn_id,
            call.id.clone(),
            tool.name(),
            audit_request.action.as_str(),
            &audit_resource,
            audit_evaluation.effect.as_str(),
        );
        audit.with_args(&args);

        let mut approved: Option<bool> = None;
        if audit_evaluation.effect == Effect::Deny {
            let message = format!("policy denied: {}", audit_evaluation.reason);
            let _ = sink.emit(CoreEvent::SandboxViolation {
                turn_id: turn_id.to_owned(),
                call_id: call.id.clone(),
                kind: "policy_denied".to_owned(),
                resource: audit_resource.clone(),
                message: message.clone(),
            });
            audit.ok = false;
            audit.error = Some(message.clone());
            audit.with_output("");
            if let Err(error) = self.emit_audit(&audit, turn_id, sink) {
                return error_message(error_payload(&error.to_string()));
            }
            let _ = sink.emit(CoreEvent::ToolCompleted {
                turn_id: turn_id.to_owned(),
                call_id: call.id.clone(),
                name: call.name.clone(),
                ok: false,
                summary: message.clone(),
                output: None,
                diff: None,
            });
            return error_message(error_payload(&message));
        }

        let always_ask = tool.always_ask();
        let mut approval_resources = Vec::new();
        for (request, evaluation) in requests.iter().zip(&evaluations) {
            if (always_ask || evaluation.effect == Effect::Ask)
                && !approval_resources.contains(&request.resource)
            {
                approval_resources.push(request.resource.clone());
            }
        }
        let ask_evaluation = requests
            .iter()
            .zip(&evaluations)
            .find(|(_, evaluation)| evaluation.effect == Effect::Ask);
        if !tool.interactive_input() && !approval_resources.is_empty() {
            let reason = ask_evaluation
                .map(|(_, evaluation)| evaluation.reason.clone())
                .unwrap_or_else(|| "user interaction requires approval".to_owned());
            let remember = !always_ask;
            let proposed_execpolicy_amendment = ask_evaluation
                .filter(|_| remember && approval_resources.len() == 1)
                .and_then(|(request, _)| {
                    self.policy
                        .proposed_allow_prefix(request.action, &request.resource)
                });
            let approval_id = format!("{turn_id}:{}", call.id);
            let decision = approvals.request(ApprovalRequest {
                approval_id,
                turn_id: turn_id.to_owned(),
                call_id: call.id.clone(),
                tool: call.name.clone(),
                action: audit_request.action.as_str().to_owned(),
                resource: approval_resources[0].clone(),
                resources: approval_resources.clone(),
                args: args.clone(),
                reason,
                remember,
                proposed_execpolicy_amendment,
            });
            approved = Some(decision != ApprovalDecision::Deny);
            if decision == ApprovalDecision::Deny {
                let message = "approval denied by user".to_owned();
                audit.approved = Some(false);
                audit.ok = false;
                audit.error = Some(message.clone());
                audit.with_output("");
                if let Err(error) = self.emit_audit(&audit, turn_id, sink) {
                    return error_message(error_payload(&error.to_string()));
                }
                let _ = sink.emit(CoreEvent::ToolCompleted {
                    turn_id: turn_id.to_owned(),
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    ok: false,
                    summary: message.clone(),
                    output: None,
                    diff: None,
                });
                return error_message(error_payload(&message));
            }
        }
        audit.approved = approved;

        if cancel.load(Ordering::Relaxed) {
            audit.ok = false;
            audit.error = Some("cancelled".to_owned());
            audit.with_output("");
            let _ = self.emit_audit(&audit, turn_id, sink);
            return error_message(error_payload("cancelled"));
        }

        let _ = sink.emit(CoreEvent::ToolStarted {
            turn_id: turn_id.to_owned(),
            call_id: call.id.clone(),
            name: call.name.clone(),
            args: args.clone(),
        });

        let started = Instant::now();
        let context = ToolContext {
            policy: &self.policy,
            cancel,
            sandbox: self.sandbox.clone(),
            timeout: self.config.command_timeout,
            max_output_bytes: self.config.max_tool_output_bytes,
            turn_id,
            call_id: &call.id,
            session_id,
            prompt_cache_key: self.prompt_cache_key.as_deref(),
            input: self.user_input_gate.as_deref(),
            permissions: if self.config.tool_access == ToolAccess::Full {
                self.permission_gate.as_deref()
            } else {
                None
            },
        };
        let outcome = tool.execute(&context, &args);
        audit.duration_ms = started.elapsed().as_millis() as u64;

        match outcome {
            Ok(outcome) => {
                let ToolOutcome {
                    success,
                    summary,
                    output: raw_output,
                    diff,
                    images,
                    plan_update,
                    hook_prompts,
                } = outcome;
                let images = match self.save_tool_images(session_id, images) {
                    Ok(images) => images,
                    Err(error) => {
                        let message = format!("failed to save tool image: {error}");
                        audit.ok = false;
                        audit.error = Some(message.clone());
                        audit.with_output("");
                        if let Err(audit_error) = self.emit_audit(&audit, turn_id, sink) {
                            return error_message(error_payload(&audit_error.to_string()));
                        }
                        let _ = sink.emit(CoreEvent::ToolCompleted {
                            turn_id: turn_id.to_owned(),
                            call_id: call.id.clone(),
                            name: call.name.clone(),
                            ok: false,
                            summary: message.clone(),
                            output: None,
                            diff: None,
                        });
                        if !hook_prompts.is_empty() {
                            let _ = sink.emit(CoreEvent::HookPrompt {
                                turn_id: Some(turn_id.to_owned()),
                                fragments: hook_prompts,
                            });
                        }
                        return error_message(error_payload(&message));
                    }
                };
                audit.ok = success;
                let output = truncate_chars_keep_ends(
                    &truncate(&raw_output, self.config.max_tool_output_bytes),
                    tool.max_result_chars(),
                );
                audit.with_output(&output);
                if let Err(error) = self.emit_audit(&audit, turn_id, sink) {
                    return error_message(error_payload(&error.to_string()));
                }
                if let Err(error) = self.emit_tool_output(turn_id, &call.id, &output, sink) {
                    return error_message(error_payload(&format!("event sink error: {error}")));
                }
                if let Some(update) = plan_update.filter(|_| success) {
                    let _ = sink.emit(CoreEvent::PlanUpdated {
                        turn_id: turn_id.to_owned(),
                        explanation: update.explanation,
                        plan: update.plan,
                    });
                }
                let _ = sink.emit(CoreEvent::ToolCompleted {
                    turn_id: turn_id.to_owned(),
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    ok: success,
                    summary: summary.clone(),
                    output: Some(truncate(&output, 8192)),
                    diff: diff.clone(),
                });
                if !hook_prompts.is_empty() {
                    let _ = sink.emit(CoreEvent::HookPrompt {
                        turn_id: Some(turn_id.to_owned()),
                        fragments: hook_prompts,
                    });
                }
                let payload = result_payload(success, &summary, &output, diff.as_deref());
                ChatMessage::tool_with_images(&call.id, payload, images)
            }
            Err(error) => {
                let message = error.to_string();
                let kind = match &error {
                    ToolError::Sandbox(violation) => Some(violation.kind.as_str().to_owned()),
                    ToolError::Policy(_) => Some("policy_denied".to_owned()),
                    _ => None,
                };
                if let Some(kind) = kind {
                    let _ = sink.emit(CoreEvent::SandboxViolation {
                        turn_id: turn_id.to_owned(),
                        call_id: call.id.clone(),
                        kind,
                        resource: args
                            .get("path")
                            .and_then(Value::as_str)
                            .unwrap_or(&call.name)
                            .to_owned(),
                        message: message.clone(),
                    });
                }
                audit.ok = false;
                audit.error = Some(message.clone());
                audit.with_output("");
                if let Err(audit_error) = self.emit_audit(&audit, turn_id, sink) {
                    return error_message(error_payload(&audit_error.to_string()));
                }
                let _ = sink.emit(CoreEvent::ToolCompleted {
                    turn_id: turn_id.to_owned(),
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    ok: false,
                    summary: message.clone(),
                    output: None,
                    diff: None,
                });
                error_message(error_payload(&message))
            }
        }
    }

    fn save_tool_images(
        &self,
        session_id: &str,
        images: Vec<ToolImage>,
    ) -> Result<Vec<ImageAttachment>, String> {
        if images.is_empty() {
            return Ok(Vec::new());
        }
        let sink = self
            .attachment_sink
            .as_ref()
            .ok_or_else(|| "attachment store unavailable".to_owned())?;
        images
            .into_iter()
            .map(|image| sink.save_image(session_id, image))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn record_failure(
        &self,
        session_id: &str,
        turn_id: &str,
        call: &ToolCall,
        tool_name: &str,
        action: &str,
        decision: &str,
        args: &Value,
        message: &str,
        sink: &dyn EventSink,
    ) -> Result<(), String> {
        let mut audit = AuditRecord::new(
            session_id,
            turn_id,
            call.id.clone(),
            tool_name,
            action,
            call.name.clone(),
            decision,
        );
        audit.with_args(args);
        audit.ok = false;
        audit.error = Some(message.to_owned());
        audit.with_output("");
        self.emit_audit(&audit, turn_id, sink)
            .map_err(|error| error.to_string())?;
        let _ = sink.emit(CoreEvent::ToolCompleted {
            turn_id: turn_id.to_owned(),
            call_id: call.id.clone(),
            name: call.name.clone(),
            ok: false,
            summary: message.to_owned(),
            output: None,
            diff: None,
        });
        Ok(())
    }

    fn emit_audit(
        &self,
        audit: &AuditRecord,
        turn_id: &str,
        sink: &dyn EventSink,
    ) -> Result<(), AgentError> {
        self.audit
            .record(audit)
            .map_err(|error| AgentError::Audit(error.to_string()))?;
        sink.emit(CoreEvent::AuditRecorded {
            turn_id: Some(turn_id.to_owned()),
            record_id: audit.id.clone(),
        })?;
        Ok(())
    }

    fn emit_tool_output(
        &self,
        turn_id: &str,
        call_id: &str,
        output: &str,
        sink: &dyn EventSink,
    ) -> Result<(), AgentError> {
        if output.is_empty() {
            return Ok(());
        }
        for chunk in output.as_bytes().chunks(8192) {
            let text = String::from_utf8_lossy(chunk).into_owned();
            sink.emit(CoreEvent::ToolOutput {
                turn_id: turn_id.to_owned(),
                call_id: call_id.to_owned(),
                stream: "combined".to_owned(),
                chunk: text,
            })?;
        }
        Ok(())
    }
}

fn join_worker(worker: &mut Option<std::thread::JoinHandle<()>>, timeout: Duration) -> bool {
    let started = Instant::now();
    loop {
        let Some(handle) = worker.as_ref() else {
            return true;
        };
        if handle.is_finished() {
            let handle = worker.take().expect("worker exists");
            let _ = handle.join();
            return true;
        }
        if started.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs one provider attempt and retries transient failures with exponential
/// backoff. A retry is skipped once the attempt streamed a delta, so a
/// partially delivered answer is never duplicated.
fn emit_plan_segments(
    segments: Vec<PlanSegment>,
    turn_id: &str,
    sink: &dyn EventSink,
) -> Result<(), AgentError> {
    for segment in segments {
        match segment {
            PlanSegment::Visible(text) if !text.is_empty() => sink.emit(CoreEvent::TurnDelta {
                turn_id: turn_id.to_owned(),
                text,
            })?,
            PlanSegment::Plan(text) if !text.is_empty() => sink.emit(CoreEvent::PlanDelta {
                turn_id: turn_id.to_owned(),
                delta: text,
            })?,
            _ => {}
        }
    }
    Ok(())
}

fn stream_with_retry(
    provider: &dyn Provider,
    request: &ChatRequest,
    cancel: &CancellationToken,
    policy: &RetryPolicy,
    on_event: &mut dyn FnMut(ChatEvent),
) -> Result<ChatOutcome, ProviderError> {
    let mut attempt = 0u32;
    loop {
        let mut emitted_delta = false;
        let result = {
            let mut forward = |event: ChatEvent| {
                if is_delta(&event) {
                    emitted_delta = true;
                }
                on_event(event);
            };
            provider.stream_chat(request, cancel, &mut forward)
        };

        let error = match result {
            Ok(outcome) => return Ok(outcome),
            Err(error) => error,
        };
        // A streamed delta is already on its way to the sink, so retrying
        // would duplicate output.
        if emitted_delta
            || !error.retryable
            || error.kind == ProviderErrorKind::Cancelled
            || attempt + 1 >= policy.max_attempts
        {
            return Err(error);
        }
        if !sleep_cancellable(cancel, policy.delay(attempt)) {
            return Err(ProviderError::cancelled());
        }
        attempt += 1;
    }
}

/// True for events that carry model output to the sink.
fn is_delta(event: &ChatEvent) -> bool {
    matches!(
        event,
        ChatEvent::TextDelta(_) | ChatEvent::ReasoningDelta(_) | ChatEvent::ToolCallDelta { .. }
    )
}

/// Sleeps for `total`, returning false as soon as the wait is cancelled.
fn sleep_cancellable(cancel: &CancellationToken, total: Duration) -> bool {
    let deadline = Instant::now() + total;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return !cancel.is_cancelled();
        }
        if cancel.is_cancelled() {
            return false;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(20)));
    }
}

/// Random wait in `[0, cap]`.
fn jitter(cap: Duration) -> Duration {
    let span = cap.as_nanos() as u64;
    if span == 0 {
        return Duration::ZERO;
    }
    let mut state = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    // xorshift64 keeps the jitter cheap and dependency-free.
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    Duration::from_nanos(state % span)
}

const AGENTS_MD_LIMIT: usize = 16 * 1024;
pub const DEFAULT_PROJECT_DOC_MAX_BYTES: usize = 32 * 1024;
pub const DEFAULT_PROJECT_ROOT_MARKERS: &[&str] = &[".git"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstructionSource {
    pub label: String,
    pub path: std::path::PathBuf,
    pub content: String,
    pub truncated: bool,
}

fn read_agents_md(path: &std::path::Path) -> Option<String> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if !metadata.file_type().is_file() {
        return None;
    }
    let content = std::fs::read_to_string(path).ok()?;
    Some(truncate_agents_content(content, AGENTS_MD_LIMIT))
}

fn truncate_agents_content(mut content: String, limit: usize) -> String {
    if content.len() > limit {
        let mut end = limit;
        while !content.is_char_boundary(end) {
            end -= 1;
        }
        content.truncate(end);
        content.push_str("\n[AGENTS.md truncated]");
    }
    content
}

fn project_doc_names(fallback_filenames: &[String]) -> Vec<&str> {
    let mut names = vec!["AGENTS.override.md", "AGENTS.md"];
    for candidate in fallback_filenames {
        let candidate = candidate.as_str();
        if candidate.is_empty()
            || matches!(candidate, "." | "..")
            || candidate.contains(['/', '\\', '\0'])
            || (cfg!(windows) && candidate.contains(':'))
        {
            continue;
        }
        if !names.contains(&candidate) {
            names.push(candidate);
        }
    }
    names
}

fn project_doc_in(
    directory: &std::path::Path,
    names: &[&str],
) -> Option<(std::path::PathBuf, String)> {
    for name in names {
        let path = directory.join(name);
        if !is_regular_file(&path) {
            continue;
        }
        return read_agents_md(&path)
            .filter(|content| !content.trim().is_empty())
            .map(|content| (path, content));
    }
    None
}

fn is_regular_file(path: &std::path::Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_file())
}

fn project_agents_chain(
    workspace: &std::path::Path,
    root_markers: &[String],
    fallback_filenames: &[String],
) -> Vec<(std::path::PathBuf, String)> {
    let ancestors: Vec<&std::path::Path> = workspace.ancestors().collect();
    let root_index = if root_markers.is_empty() {
        0
    } else {
        ancestors
            .iter()
            .position(|directory| {
                root_markers
                    .iter()
                    .any(|marker| !marker.is_empty() && directory.join(marker).exists())
            })
            .unwrap_or(0)
    };
    let names = project_doc_names(fallback_filenames);
    ancestors[..=root_index]
        .iter()
        .rev()
        .filter_map(|directory| project_doc_in(directory, &names))
        .collect()
}

fn home_agents_doc(home: &std::path::Path) -> Option<(std::path::PathBuf, String)> {
    for name in ["AGENTS.override.md", "AGENTS.md"] {
        let path = home.join(name);
        if let Some(content) = read_agents_md(&path).filter(|content| !content.trim().is_empty()) {
            return Some((path, content));
        }
    }
    None
}

/// Global instructions from `<home>/AGENTS.override.md` or `<home>/AGENTS.md`.
/// Core reads them on every turn, so an edit applies to the next message.
pub fn home_instructions(home: &std::path::Path) -> Option<String> {
    home_agents_doc(home).map(|(_, content)| content)
}

/// Global instructions with the same bounded content that is injected into the
/// model prompt, annotated with its source path and truncation state.
pub fn home_instruction_source(home: &std::path::Path) -> Option<InstructionSource> {
    let (path, content) = home_agents_doc(home)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("AGENTS.md");
    let truncated = content.ends_with("\n[AGENTS.md truncated]");
    Some(InstructionSource {
        label: format!("Global instructions from {name}"),
        path,
        content,
        truncated,
    })
}

fn agents_label(path: &std::path::Path, workspace: &std::path::Path) -> String {
    if path.parent() == Some(workspace) {
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("AGENTS.md")
            .to_owned()
    } else {
        path.display().to_string()
    }
}

/// Project instruction files in injection order with bounded content and
/// truncation metadata for context source reporting.
pub fn project_instruction_sources(workspace: &std::path::Path) -> Vec<InstructionSource> {
    let markers = DEFAULT_PROJECT_ROOT_MARKERS
        .iter()
        .map(|marker| (*marker).to_owned())
        .collect::<Vec<_>>();
    project_instruction_sources_with(workspace, DEFAULT_PROJECT_DOC_MAX_BYTES, &[], &markers)
}

/// Project instruction files with explicit Codex-compatible discovery settings.
pub fn project_instruction_sources_with(
    workspace: &std::path::Path,
    max_bytes: usize,
    fallback_filenames: &[String],
    root_markers: &[String],
) -> Vec<InstructionSource> {
    let mut sources = Vec::new();
    let mut remaining = max_bytes;
    if remaining == 0 {
        return sources;
    }
    for (path, content) in project_agents_chain(workspace, root_markers, fallback_filenames) {
        if remaining == 0 {
            break;
        }
        let truncated = content.ends_with("\n[AGENTS.md truncated]") || content.len() > remaining;
        let content = truncate_agents_content(content, remaining);
        remaining = remaining.saturating_sub(content.len());
        sources.push(InstructionSource {
            label: agents_label(&path, workspace),
            path,
            content,
            truncated,
        });
    }
    sources
}

#[cfg(test)]
fn system_prompt(workspace: &std::path::Path) -> String {
    system_prompt_with_config(workspace, &AgentConfig::default())
}

fn system_prompt_with_config(workspace: &std::path::Path, config: &AgentConfig) -> String {
    let mut prompt = format!(
        "You are KL, a terminal coding agent. Work only inside the workspace at {}.\n\
         Inspect before editing. Use read_file, grep and glob to gather evidence; use edit_file \
         for exact replacements and write_file for new files. Use shell for builds/tests and git \
         for repository operations. Keep changes minimal, match existing style, and verify with \
         tests when practical. Never claim success without evidence.",
        workspace.display()
    );
    for source in project_instruction_sources_with(
        workspace,
        config.project_doc_max_bytes,
        &config.project_doc_fallback_filenames,
        &config.project_root_markers,
    ) {
        prompt.push_str(&format!(
            "\n\nProject instructions from {}:\n",
            source.label
        ));
        prompt.push_str(&source.content);
        prompt.push('\n');
    }
    prompt
}

fn result_payload(ok: bool, summary: &str, output: &str, diff: Option<&str>) -> String {
    let mut payload = json!({
        "ok": ok,
        "summary": summary,
        "output": output,
    });
    if let Some(diff) = diff {
        payload["diff"] = json!(diff);
    }
    truncate(
        &serde_json::to_string(&payload).unwrap_or_else(|_| "{\"ok\":false}".to_owned()),
        48 * 1024,
    )
}

fn error_payload(message: &str) -> String {
    serde_json::to_string(&json!({"ok": false, "error": message}))
        .unwrap_or_else(|_| "{\"ok\":false}".to_owned())
}

const MESSAGE_OVERHEAD_TOKENS: u64 = 8;
const COMPACTION_MARKER_PREFIX: &str = "[KL context compacted: omitted ";
const COMPACTION_MARKER_SUFFIX: &str = " older message(s)]";
const TOOL_PRUNE_MARKER_PREFIX: &str = "[KL tool result pruned: ";
const TOOL_PRUNE_MARKER_SUFFIX: &str = " chars]";
const TOOL_PRUNE_THRESHOLD: usize = 2 * 1024;
const SUMMARY_HEADER: &str = "[KL conversation summary]";
const SUMMARY_INSTRUCTIONS: &str = "Summarize the earlier part of a coding session. Keep decisions, file paths, commands, results and open questions. Reply with the summary only.";
const RECAP_INSTRUCTIONS: &str = "Summarize this coding session for a user resuming work. Cover the objective, decisions, changes, verification, unresolved issues and next steps. Use only the transcript and do not invent results. Reply with concise Markdown only.";
const RECAP_MAX_OUTPUT_TOKENS: u64 = 768;
const IMAGE_TOKEN_ESTIMATE: u64 = 1_500;
const SUMMARY_KEEP_RECENT_ROUNDS: usize = 2;
const SUMMARY_MAX_OUTPUT_TOKENS: u64 = 1024;
const SUMMARY_TOKEN_MARGIN: u64 = 64;

pub fn effective_context_budget(metadata: &ModelMetadata) -> u64 {
    let window = u64::from(metadata.context_window);
    let threshold = f64::from(metadata.compact_threshold).clamp(0.0, 1.0);
    let threshold_budget = (window as f64 * threshold).floor() as u64;
    let output_budget = window.saturating_sub(u64::from(metadata.max_output_tokens));
    threshold_budget.min(output_budget).max(1)
}

fn compact_history(
    history: &[ChatMessage],
    system: &str,
    tools: &[ToolDefinition],
    budget: u64,
) -> Option<Vec<ChatMessage>> {
    let systems = history
        .iter()
        .filter(|message| message.role == Role::System)
        .cloned()
        .collect::<Vec<_>>();
    let previously_omitted = history
        .iter()
        .filter_map(compaction_omitted)
        .fold(0usize, usize::saturating_add);
    let mut conversation = history
        .iter()
        .filter(|message| message.role != Role::System && compaction_omitted(message).is_none())
        .cloned()
        .collect::<Vec<_>>();
    let mut pruned = Vec::with_capacity(systems.len() + conversation.len());
    pruned.extend(systems.iter().cloned());
    pruned.extend(conversation.iter().cloned());
    if estimate_history_tokens(system, tools, &pruned) < budget {
        return Some(pruned);
    }
    prune_tool_results(&mut conversation);
    pruned.clear();
    pruned.extend(systems.iter().cloned());
    pruned.extend(conversation.iter().cloned());
    if estimate_history_tokens(system, tools, &pruned) < budget {
        return Some(pruned);
    }
    let round_starts = conversation
        .iter()
        .enumerate()
        .filter_map(|(index, message)| (message.role == Role::User).then_some(index))
        .collect::<Vec<_>>();
    if round_starts.is_empty() {
        return None;
    }

    for start in round_starts.into_iter().rev() {
        let omitted = previously_omitted.saturating_add(start);
        let mut candidate = Vec::with_capacity(systems.len() + 1 + conversation.len() - start);
        candidate.extend(systems.iter().cloned());
        if omitted > 0 {
            candidate.push(compaction_marker(omitted));
        }
        candidate.extend(conversation[start..].iter().cloned());
        if estimate_history_tokens(system, tools, &candidate) < budget {
            return Some(candidate);
        }
    }
    None
}

fn estimate_history_tokens(system: &str, tools: &[ToolDefinition], history: &[ChatMessage]) -> u64 {
    let mut request = ChatRequest::new("", history.to_vec());
    request.system = system.to_owned();
    request.tools = tools.to_vec();
    estimate_context_tokens(&request)
}

/// Splits a conversation into rounds. A round starts at a user message and
/// holds every assistant and tool message that answers it, so a tool call
/// and its result always stay in the same round.
fn split_rounds(conversation: &[ChatMessage]) -> Vec<Vec<ChatMessage>> {
    let mut rounds: Vec<Vec<ChatMessage>> = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    for message in conversation {
        // A tool call and its result must not end up in different rounds, so
        // a round only closes while no tool call is unanswered.
        let starts_round = message.role == Role::User && pending.is_empty();
        if starts_round {
            rounds.push(Vec::new());
        }
        if rounds.is_empty() {
            rounds.push(Vec::new());
        }
        if message.role == Role::Assistant {
            for call in &message.tool_calls {
                pending.push(call.id.clone());
            }
        }
        if message.role == Role::Tool {
            if let Some(id) = message.tool_call_id.as_deref() {
                pending.retain(|open| open != id);
            }
        }
        rounds
            .last_mut()
            .expect("round exists")
            .push(message.clone());
    }
    rounds
}

/// Renders rounds as plain text for the summary request.
fn render_rounds(rounds: &[Vec<ChatMessage>]) -> String {
    let mut text = String::new();
    for round in rounds {
        for message in round {
            let role = match message.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
                Role::Tool => "tool",
            };
            text.push_str(role);
            text.push_str(": ");
            text.push_str(&message.text());
            for part in &message.content {
                if let ContentPart::Image(image) = part {
                    text.push_str(&format!(" [image: {} {}]", image.name, image.media_type));
                }
            }
            if !message.tool_calls.is_empty() {
                let names: Vec<&str> = message
                    .tool_calls
                    .iter()
                    .map(|call| call.name.as_str())
                    .collect();
                text.push_str(&format!(" [tools: {}]", names.join(", ")));
            }
            text.push('\n');
        }
        text.push('\n');
    }
    text
}

fn prune_tool_results(conversation: &mut [ChatMessage]) {
    for message in conversation {
        if message.role != Role::Tool {
            continue;
        }
        let length = message.text().chars().count();
        if length <= TOOL_PRUNE_THRESHOLD {
            continue;
        }
        message.content = vec![ContentPart::Text(format!(
            "{TOOL_PRUNE_MARKER_PREFIX}{length}{TOOL_PRUNE_MARKER_SUFFIX}"
        ))];
    }
}

fn compaction_marker(omitted: usize) -> ChatMessage {
    ChatMessage::user(format!(
        "{COMPACTION_MARKER_PREFIX}{omitted}{COMPACTION_MARKER_SUFFIX}"
    ))
}

fn compaction_omitted(message: &ChatMessage) -> Option<usize> {
    let text = message.text();
    let count = text
        .strip_prefix(COMPACTION_MARKER_PREFIX)?
        .strip_suffix(COMPACTION_MARKER_SUFFIX)?;
    count.parse().ok()
}

fn usage_cost_usd(metadata: &ModelMetadata, usage: &Usage) -> Option<f64> {
    let catalog = metadata.catalog?;
    let input = usage.input_tokens as f64 * catalog.input_price_per_million;
    let output = usage.output_tokens as f64 * catalog.output_price_per_million;
    Some((input + output) / 1_000_000.0)
}

fn estimate_tokens(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(3)
}

fn estimate_request_tokens(request: &ChatRequest) -> u64 {
    let mut total = estimate_tokens(&request.system);
    for message in &request.messages {
        total += estimate_tokens(&message.text()) + 4;
        total += message
            .content
            .iter()
            .filter(|part| matches!(part, ContentPart::Image(_)))
            .count() as u64
            * IMAGE_TOKEN_ESTIMATE;
    }
    if let Ok(tools) = serde_json::to_string(&request.tools) {
        total += estimate_tokens(&tools);
    }
    total
}

fn estimate_context_text_tokens(text: &str) -> u64 {
    (text.len() as u64).div_ceil(3)
}

fn estimate_message_tokens(message: &ChatMessage) -> u64 {
    let serialized = serde_json::to_string(message).unwrap_or_else(|_| message.text());
    estimate_context_text_tokens(&serialized)
        .saturating_add(MESSAGE_OVERHEAD_TOKENS)
        .saturating_add(
            message
                .content
                .iter()
                .filter(|part| matches!(part, ContentPart::Image(_)))
                .count() as u64
                * IMAGE_TOKEN_ESTIMATE,
        )
}

pub fn estimate_conversation_tokens(history: &[ChatMessage]) -> u64 {
    history
        .iter()
        .map(estimate_message_tokens)
        .fold(0u64, u64::saturating_add)
}

fn estimate_context_tokens(request: &ChatRequest) -> u64 {
    let mut total =
        estimate_context_text_tokens(&request.system).saturating_add(MESSAGE_OVERHEAD_TOKENS);
    for message in &request.messages {
        total = total.saturating_add(estimate_message_tokens(message));
    }
    if !request.tools.is_empty() {
        if let Ok(tools) = serde_json::to_string(&request.tools) {
            total = total
                .saturating_add(estimate_context_text_tokens(&tools))
                .saturating_add(MESSAGE_OVERHEAD_TOKENS);
        }
    }
    total
}

fn estimate_outcome_tokens(outcome: &ChatOutcome) -> u64 {
    let mut total = estimate_tokens(&outcome.text) + 4;
    for call in &outcome.tool_calls {
        total += estimate_tokens(&call.name) + estimate_tokens(&call.arguments) + 4;
    }
    total
}

fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}... [truncated]", &text[..end])
}

fn truncate_chars_keep_ends(text: &str, limit: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_owned();
    }

    const MARKER: &str = "\n... [truncated] ...\n";
    let marker_len = MARKER.chars().count();
    if limit <= marker_len {
        return MARKER.chars().take(limit).collect();
    }

    let keep = limit - marker_len;
    let head_len = keep / 2;
    let tail_len = keep - head_len;
    let head: String = chars[..head_len].iter().collect();
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    format!("{head}{MARKER}{tail}")
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod violation_tests;
