//! Minimal sequential sub-agent tool. Child agents are read-only and cannot
//! call `subagent` again, while their tool calls still use policy and audit.

use kl_agent::{
    Agent, AgentConfig, AgentError, ApprovalGate, ApprovalRequest, EventSink, TurnStatus,
};
use kl_audit::AuditLog;
use kl_policy::{Action, PolicyEngine, ToolAccess};
use kl_protocol::{ApprovalDecision, CoreEvent};
use kl_provider::{ChatMessage, ProviderRouter};
use kl_sandbox::SandboxManager;
use kl_tools::{PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome, ToolRegistry};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::hooks::HookRunner;

const MAX_ITERATIONS: usize = 8;

pub struct SubagentTool {
    router: ProviderRouter,
    tools: Arc<ToolRegistry>,
    sandbox: Arc<SandboxManager>,
    audit: Arc<AuditLog>,
    config: AgentConfig,
    web_search: bool,
    hooks: Option<Arc<HookRunner>>,
    next_turn: AtomicU64,
}

impl SubagentTool {
    pub fn new(
        router: ProviderRouter,
        tools: Arc<ToolRegistry>,
        sandbox: Arc<SandboxManager>,
        audit: Arc<AuditLog>,
        config: AgentConfig,
    ) -> Self {
        Self {
            router,
            tools,
            sandbox,
            audit,
            config,
            web_search: false,
            hooks: None,
            next_turn: AtomicU64::new(0),
        }
    }

    pub fn with_hooks(mut self, hooks: Option<Arc<HookRunner>>) -> Self {
        self.hooks = hooks;
        self
    }

    pub fn with_web_search(mut self, enabled: bool) -> Self {
        self.web_search = enabled;
        self
    }

    fn child_registry(&self) -> ToolRegistry {
        let registry = ToolRegistry::empty();
        for tool in self.tools.snapshot() {
            if tool.name() != "subagent" {
                registry.register(tool);
            }
        }
        registry
    }
}

impl Tool for SubagentTool {
    fn name(&self) -> &str {
        "subagent"
    }

    fn description(&self) -> &str {
        "Run a read-only sequential sub-agent for a focused investigation."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "prompt": {
                    "type": "string",
                    "description": "Task for the read-only sub-agent."
                }
            },
            "required": ["prompt"],
            "additionalProperties": false
        })
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        prompt_arg(args)?;
        Ok(PolicyRequest {
            action: Action::Plugin,
            resource: "subagent".to_owned(),
        })
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        prompt_arg(args).map(|_| ())
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let prompt = prompt_arg(args)?;
        let (provider, metadata) = self
            .router
            .get(None, None)
            .map_err(|error| ToolError::Execution(error.to_string()))?;
        let policy = PolicyEngine::new(context.policy.workspace(), context.policy.config().clone())
            .map_err(|error| ToolError::Execution(error.to_string()))?;
        let mut config = self.config.clone();
        config.max_iterations = config.max_iterations.clamp(1, MAX_ITERATIONS);
        config.tool_access = ToolAccess::ReadOnly;

        let agent = Agent::new(
            provider,
            metadata,
            Arc::new(self.child_registry()),
            Arc::new(policy),
            self.sandbox.clone(),
            self.audit.clone(),
            config,
        )
        .with_prompt_cache_key(context.prompt_cache_key.map(str::to_owned))
        .with_web_search(self.web_search);
        let mut history: Vec<ChatMessage> = Vec::new();
        // shortcut: child cancellation only inherits the current flag; live parent cancellation needs a shared token.
        let cancel = Arc::new(AtomicBool::new(context.cancel.load(Ordering::Relaxed)));
        let turn_id = format!(
            "subagent-{}",
            self.next_turn.fetch_add(1, Ordering::Relaxed)
        );
        let result = agent.run_turn(
            "subagent",
            &turn_id,
            prompt,
            &mut history,
            cancel,
            &SilentSink,
            &DenyApprovals,
        );
        let last_message = match &result {
            Ok(turn) => turn.text.clone(),
            Err(error) => error.to_string(),
        };
        let hook_context = if let Some(runner) = &self.hooks {
            let output = runner
                .run_subagent_stop(
                    context.session_id,
                    &turn_id,
                    &turn_id,
                    &last_message,
                    context.policy.workspace(),
                )
                .map_err(|error| {
                    ToolError::Execution(format!("subagent stop hook failed: {error}"))
                })?;
            if output.blocked {
                return Err(ToolError::Execution(format!(
                    "subagent stop hook blocked: {}",
                    output
                        .reason
                        .as_deref()
                        .unwrap_or("blocked without a reason")
                )));
            }
            Some(output)
        } else {
            None
        };
        let result = result.map_err(|error| ToolError::Execution(error.to_string()))?;
        if result.status != TurnStatus::Completed {
            return Err(ToolError::Execution(format!(
                "subagent {}",
                result.status.as_str()
            )));
        }
        let mut output = result.text;
        let mut hook_prompts = Vec::new();
        if let Some(hook_context) = hook_context {
            let text = hook_context.context_text();
            if !text.is_empty() {
                if !output.is_empty() {
                    output.push_str("\n\n");
                }
                output.push_str("<hook_context>\n");
                output.push_str(&text);
                output.push_str("\n</hook_context>");
            }
            hook_prompts = hook_context.additional_context;
        }
        let mut outcome = ToolOutcome::ok("subagent completed", output);
        outcome.hook_prompts = hook_prompts;
        Ok(outcome)
    }
}

fn prompt_arg(args: &Value) -> Result<&str, ToolError> {
    args.get("prompt")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::InvalidArgs("`prompt` must be a string".to_owned()))
}

struct SilentSink;

impl EventSink for SilentSink {
    fn emit(&self, _event: CoreEvent) -> Result<(), AgentError> {
        Ok(())
    }
}

struct DenyApprovals;

impl ApprovalGate for DenyApprovals {
    fn request(&self, _request: ApprovalRequest) -> ApprovalDecision {
        ApprovalDecision::Deny
    }
}

#[cfg(test)]
mod tests;
