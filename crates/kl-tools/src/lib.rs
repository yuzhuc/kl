//! Built-in tools. Tools evaluate policy again before touching the
//! filesystem so a direct call cannot bypass the agent's approval gate.

mod apply_patch;
mod ask_user;
mod diff;
mod files;
mod jobs;
mod memory;
mod plan;
mod process;
mod pty;
mod request_permissions;
mod search;
mod shell;
mod todo;
mod tool_search;
mod view_image;
mod web_fetch;
mod worktree;

pub mod permissions;

pub use apply_patch::ApplyPatchTool;
pub use ask_user::AskUserTool;
pub use files::{EditFileTool, ReadFileTool, WriteFileTool};
pub use jobs::{JobTool, ManagedJobTool};
pub use memory::{MemoryEntry, MemoryInjection, MemoryScope, MemoryStore, MemoryTool};
pub use plan::PlanTool;
pub use process::{ProcessError, ProcessManager};
pub use request_permissions::RequestPermissionsTool;
pub use search::{GlobTool, GrepTool};
pub use shell::{GitTool, ShellTool};
pub use todo::TodoTool;
pub use tool_search::{TOOL_SEARCH_NAME, ToolSearchTool, tool_search_definition};
pub use view_image::ViewImageTool;
pub use web_fetch::WebFetchTool;
pub use worktree::{WorktreeEntry, WorktreeTool, parse_worktree_entries};

use kl_policy::{Action, PolicyEngine};
use kl_protocol::{
    PermissionGrantScope, RequestPermissionProfile, UserInputAction, UserInputAnswer, UserQuestion,
    exec::{HookPromptFragment, UpdatePlanArgs},
};
use kl_provider::ToolDefinition;
use kl_sandbox::SandboxManager;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};
use std::time::Duration;

pub struct ToolContext<'a> {
    pub policy: &'a PolicyEngine,
    pub cancel: &'a AtomicBool,
    pub sandbox: Arc<SandboxManager>,
    pub timeout: Duration,
    pub max_output_bytes: usize,
    pub turn_id: &'a str,
    pub call_id: &'a str,
    pub session_id: &'a str,
    pub prompt_cache_key: Option<&'a str>,
    pub input: Option<&'a dyn UserInputGate>,
    pub permissions: Option<&'a dyn PermissionGate>,
}

#[derive(Debug, Clone)]
pub struct UserInputRequest {
    pub request_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub source: String,
    pub title: String,
    pub questions: Vec<UserQuestion>,
}

#[derive(Debug, Clone)]
pub struct UserInputResponse {
    pub action: UserInputAction,
    pub answers: BTreeMap<String, UserInputAnswer>,
}

pub trait UserInputGate: Send + Sync {
    fn request(&self, request: UserInputRequest) -> UserInputResponse;
}

#[derive(Debug, Clone)]
pub struct PermissionRequest {
    pub request_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub environment_id: Option<String>,
    pub reason: Option<String>,
    pub permissions: RequestPermissionProfile,
    pub cwd: String,
}

#[derive(Debug, Clone)]
pub struct PermissionResponse {
    pub permissions: RequestPermissionProfile,
    pub scope: PermissionGrantScope,
    pub strict_auto_review: bool,
}

pub trait PermissionGate: Send + Sync {
    fn request(&self, request: PermissionRequest) -> PermissionResponse;
}

#[derive(Debug, Clone)]
pub struct PolicyRequest {
    pub action: Action,
    pub resource: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolImage {
    pub name: String,
    pub media_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ToolOutcome {
    pub success: bool,
    pub summary: String,
    pub output: String,
    pub diff: Option<String>,
    pub images: Vec<ToolImage>,
    pub plan_update: Option<UpdatePlanArgs>,
    pub hook_prompts: Vec<HookPromptFragment>,
}

impl ToolOutcome {
    pub fn ok(summary: impl Into<String>, output: impl Into<String>) -> Self {
        Self {
            success: true,
            summary: summary.into(),
            output: output.into(),
            diff: None,
            images: Vec::new(),
            plan_update: None,
            hook_prompts: Vec::new(),
        }
    }

    pub fn with_images(mut self, images: Vec<ToolImage>) -> Self {
        self.images = images;
        self
    }

    pub fn with_diff(mut self, diff: Option<String>) -> Self {
        self.diff = diff;
        self
    }

    pub fn with_plan_update(mut self, update: UpdatePlanArgs) -> Self {
        self.plan_update = Some(update);
        self
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("invalid arguments: {0}")]
    InvalidArgs(String),
    #[error("policy denied: {0}")]
    Policy(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("execution error: {0}")]
    Execution(String),
    #[error("sandbox violation: {0}")]
    Sandbox(kl_sandbox::SandboxViolation),
    #[error("not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterruptBehavior {
    Cancel,
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSource {
    Builtin,
    Sidecar,
    Wasm,
    Mcp,
}

pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters(&self) -> Value;
    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError>;
    fn policy_request_for(
        &self,
        _workspace: &Path,
        args: &Value,
    ) -> Result<PolicyRequest, ToolError> {
        self.policy_request(args)
    }
    fn policy_requests_for(
        &self,
        workspace: &Path,
        args: &Value,
    ) -> Result<Vec<PolicyRequest>, ToolError> {
        Ok(vec![self.policy_request_for(workspace, args)?])
    }
    fn validate(&self, _args: &Value) -> Result<(), ToolError> {
        Ok(())
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError>;

    fn read_only(&self, _args: &Value) -> bool {
        false
    }

    fn destructive(&self, _args: &Value) -> bool {
        false
    }

    fn concurrency_safe(&self, args: &Value) -> bool {
        self.read_only(args)
    }

    /// Contract flag for tools that belong outside the current turn's tool
    /// batch.
    fn should_defer(&self, _args: &Value) -> bool {
        false
    }

    /// Hides a dynamic tool definition until `tool_search` activates it for
    /// the current session.
    fn defer_loading(&self) -> bool {
        false
    }

    /// Tools that must always ask the user, even when policy would allow them.
    fn always_ask(&self) -> bool {
        false
    }

    /// Tools that collect structured input directly instead of using the
    /// generic allow/deny approval channel.
    fn interactive_input(&self) -> bool {
        false
    }

    /// Tools that return inline images require a vision-capable route.
    fn requires_vision(&self) -> bool {
        false
    }

    fn interrupt_behavior(&self) -> InterruptBehavior {
        InterruptBehavior::Cancel
    }

    fn max_result_chars(&self) -> usize {
        30_000
    }

    fn source(&self) -> ToolSource {
        ToolSource::Builtin
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_owned(),
            description: self.description().to_owned(),
            parameters: self.parameters(),
        }
    }
}

pub struct ToolRegistry {
    tools: RwLock<HashMap<String, Arc<dyn Tool>>>,
    disabled: RwLock<HashSet<String>>,
}

impl ToolRegistry {
    pub fn empty() -> Self {
        Self {
            tools: RwLock::new(HashMap::new()),
            disabled: RwLock::new(HashSet::new()),
        }
    }

    pub fn builtin() -> Self {
        let tools: Vec<Arc<dyn Tool>> = vec![
            Arc::new(ReadFileTool),
            Arc::new(WriteFileTool),
            Arc::new(EditFileTool),
            Arc::new(ApplyPatchTool),
            Arc::new(GrepTool),
            Arc::new(GlobTool),
            Arc::new(ShellTool),
            Arc::new(GitTool),
            Arc::new(WorktreeTool),
            Arc::new(JobTool::new()),
            Arc::new(MemoryTool),
            Arc::new(TodoTool),
            Arc::new(PlanTool),
            Arc::new(ViewImageTool),
            Arc::new(AskUserTool),
            Arc::new(RequestPermissionsTool),
            Arc::new(WebFetchTool),
        ];
        Self {
            tools: RwLock::new(
                tools
                    .into_iter()
                    .map(|tool| (tool.name().to_owned(), tool))
                    .collect(),
            ),
            disabled: RwLock::new(HashSet::new()),
        }
    }

    /// Hides a tool from Core and model definitions without dropping its
    /// registration, so toggling it back on needs no rebuild.
    pub fn set_enabled(&self, name: &str, enabled: bool) {
        let mut disabled = self
            .disabled
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if enabled {
            disabled.remove(name);
        } else {
            disabled.insert(name.to_owned());
        }
    }

    fn is_disabled(&self, name: &str) -> bool {
        self.disabled
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .contains(name)
    }

    pub fn register(&self, tool: Arc<dyn Tool>) {
        self.tools
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .insert(tool.name().to_owned(), tool);
    }

    pub fn remove(&self, name: &str) -> bool {
        self.disabled
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .remove(name);
        self.tools
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .remove(name)
            .is_some()
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        if self.is_disabled(name) {
            return None;
        }
        self.tools
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .get(name)
            .cloned()
    }

    pub fn snapshot(&self) -> Vec<Arc<dyn Tool>> {
        let tools = self.tools.read().unwrap_or_else(|error| error.into_inner());
        let mut snapshot: Vec<Arc<dyn Tool>> = tools
            .iter()
            .filter(|(name, _)| !self.is_disabled(name))
            .map(|(_, tool)| tool.clone())
            .collect();
        snapshot.sort_by(|left, right| left.name().cmp(right.name()));
        snapshot
    }

    pub fn definitions(&self) -> Vec<ToolDefinition> {
        let tools = self.tools.read().unwrap_or_else(|error| error.into_inner());
        let mut definitions: Vec<ToolDefinition> = tools
            .iter()
            .filter(|(name, _)| !self.is_disabled(name))
            .map(|(_, tool)| tool.definition())
            .collect();
        definitions.sort_by(|left, right| left.name.cmp(&right.name));
        definitions
    }

    pub fn names(&self) -> Vec<String> {
        let tools = self.tools.read().unwrap_or_else(|error| error.into_inner());
        let mut names: Vec<String> = tools
            .keys()
            .filter(|name| !self.is_disabled(name))
            .cloned()
            .collect();
        names.sort_unstable();
        names
    }

    pub fn definitions_for(&self, activated: &HashSet<String>) -> Vec<ToolDefinition> {
        let tools = self.tools.read().unwrap_or_else(|error| error.into_inner());
        let mut definitions: Vec<ToolDefinition> = tools
            .iter()
            .filter(|(name, tool)| {
                !self.is_disabled(name) && (!tool.defer_loading() || activated.contains(*name))
            })
            .map(|(_, tool)| tool.definition())
            .collect();
        definitions.sort_by(|left, right| left.name.cmp(&right.name));
        definitions
    }

    pub fn has_deferred(&self) -> bool {
        let tools = self.tools.read().unwrap_or_else(|error| error.into_inner());
        tools
            .iter()
            .any(|(name, tool)| !self.is_disabled(name) && tool.defer_loading())
    }

    pub fn is_deferred(&self, name: &str) -> bool {
        if self.is_disabled(name) {
            return false;
        }
        self.tools
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .get(name)
            .is_some_and(|tool| tool.defer_loading())
    }

    pub fn search_deferred(&self, query: &str, limit: usize) -> DeferredToolSearch {
        let tokens = search_tokens(query);
        let normalized_query = normalize_search_text(query);
        let mut matches = self
            .snapshot()
            .into_iter()
            .filter(|tool| tool.defer_loading())
            .filter_map(|tool| {
                let definition = tool.definition();
                search_score(&definition, &normalized_query, &tokens)
                    .map(|score| (score, definition))
            })
            .collect::<Vec<_>>();
        matches.sort_by(|(left_score, left), (right_score, right)| {
            right_score
                .cmp(left_score)
                .then_with(|| left.name.cmp(&right.name))
        });
        let total = matches.len();
        let tools = matches
            .into_iter()
            .take(limit.clamp(1, 20))
            .map(|(_, definition)| definition)
            .collect();
        DeferredToolSearch { total, tools }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeferredToolSearch {
    pub total: usize,
    pub tools: Vec<ToolDefinition>,
}

fn search_tokens(query: &str) -> Vec<String> {
    let text = normalize_search_text(query);
    let mut tokens = text
        .split_whitespace()
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    tokens.sort();
    tokens.dedup();
    tokens
}

fn normalize_search_text(value: &str) -> String {
    value
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn search_score(
    definition: &ToolDefinition,
    normalized_query: &str,
    tokens: &[String],
) -> Option<usize> {
    let name = normalize_search_text(&definition.name);
    let description = normalize_search_text(&definition.description);
    let parameters =
        normalize_search_text(&serde_json::to_string(&definition.parameters).unwrap_or_default());
    let haystack = format!("{name} {description} {parameters}");
    if normalized_query.is_empty() {
        return Some(1);
    }
    if !tokens.iter().all(|token| haystack.contains(token)) {
        return None;
    }
    let mut score = 10usize;
    if name == normalized_query {
        score += 1_000;
    } else if name.contains(normalized_query) {
        score += 300;
    } else if haystack.contains(normalized_query) {
        score += 100;
    }
    for token in tokens {
        if name.contains(token) {
            score += 40;
        } else if haystack.contains(token) {
            score += 10;
        }
    }
    Some(score)
}

fn string_arg<'a>(args: &'a Value, name: &str) -> Result<&'a str, ToolError> {
    args.get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::InvalidArgs(format!("`{name}` must be a string")))
}

fn optional_string<'a>(args: &'a Value, name: &str) -> Option<&'a str> {
    args.get(name).and_then(Value::as_str)
}

fn optional_usize(args: &Value, name: &str) -> Option<usize> {
    args.get(name)
        .and_then(Value::as_u64)
        .map(|value| value as usize)
}

fn optional_bool(args: &Value, name: &str) -> bool {
    args.get(name).and_then(Value::as_bool).unwrap_or(false)
}

fn truncate_text(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n... [output truncated at {limit} bytes]", &text[..end])
}

#[cfg(test)]
mod tests;
