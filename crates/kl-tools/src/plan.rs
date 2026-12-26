//! Codex-compatible `update_plan` task checklist control tool.

use crate::{PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome};
use kl_policy::Action;
use kl_protocol::exec::{PlanItemArg, StepStatus, UPDATE_PLAN_TOOL_NAME, UpdatePlanArgs};
use serde_json::{Value, json};

const MAX_PLAN_STEPS: usize = 64;
const MAX_STEP_CHARS: usize = 1_000;
const MAX_EXPLANATION_CHARS: usize = 4_000;
const MAX_PLAN_ARGS_BYTES: usize = 64 * 1024;

pub struct PlanTool;

impl Tool for PlanTool {
    fn name(&self) -> &str {
        UPDATE_PLAN_TOOL_NAME
    }

    fn description(&self) -> &str {
        "Updates the task plan.\nProvide an optional explanation and a list of plan items, each with a step and status.\nAt most one step can be in_progress at a time.\n"
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "explanation": {
                    "type": "string",
                    "description": "Optional explanation for this plan update."
                },
                "plan": {
                    "type": "array",
                    "description": "The list of steps",
                    "items": {
                        "type": "object",
                        "properties": {
                            "step": {
                                "type": "string",
                                "description": "Task step text."
                            },
                            "status": {
                                "type": "string",
                                "enum": ["pending", "in_progress", "completed"],
                                "description": "Step status."
                            }
                        },
                        "required": ["step", "status"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["plan"],
            "additionalProperties": false
        })
    }

    fn policy_request(&self, _args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Read,
            resource: ".".to_owned(),
        })
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        parse_update(args).map(|_| ())
    }

    fn execute(&self, _context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let update = parse_update(args)?;
        Ok(ToolOutcome::ok("Plan updated", "").with_plan_update(update))
    }

    fn read_only(&self, _args: &Value) -> bool {
        true
    }

    fn concurrency_safe(&self, _args: &Value) -> bool {
        false
    }

    fn max_result_chars(&self) -> usize {
        2_048
    }
}

fn parse_update(args: &Value) -> Result<UpdatePlanArgs, ToolError> {
    let encoded_bytes = serde_json::to_vec(args)
        .map_err(|error| {
            ToolError::InvalidArgs(format!("cannot encode update_plan arguments: {error}"))
        })?
        .len();
    if encoded_bytes > MAX_PLAN_ARGS_BYTES {
        return Err(ToolError::InvalidArgs(format!(
            "update_plan arguments exceed {MAX_PLAN_ARGS_BYTES} bytes"
        )));
    }
    let update: UpdatePlanArgs = serde_json::from_value(args.clone()).map_err(|error| {
        ToolError::InvalidArgs(format!("invalid update_plan arguments: {error}"))
    })?;
    if update.plan.len() > MAX_PLAN_STEPS {
        return Err(ToolError::InvalidArgs(format!(
            "plan exceeds {MAX_PLAN_STEPS} steps"
        )));
    }
    if update
        .explanation
        .as_deref()
        .is_some_and(|text| text.chars().count() > MAX_EXPLANATION_CHARS)
    {
        return Err(ToolError::InvalidArgs(format!(
            "explanation exceeds {MAX_EXPLANATION_CHARS} characters"
        )));
    }
    let mut in_progress = 0usize;
    for PlanItemArg { step, status } in &update.plan {
        if step.trim().is_empty() {
            return Err(ToolError::InvalidArgs(
                "plan step must not be empty".to_owned(),
            ));
        }
        if step.chars().count() > MAX_STEP_CHARS {
            return Err(ToolError::InvalidArgs(format!(
                "plan step exceeds {MAX_STEP_CHARS} characters"
            )));
        }
        if *status == StepStatus::InProgress {
            in_progress += 1;
        }
    }
    if in_progress > 1 {
        return Err(ToolError::InvalidArgs(
            "at most one plan step may be in_progress".to_owned(),
        ));
    }
    Ok(update)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kl_policy::{PolicyConfig, PolicyEngine};
    use kl_sandbox::SandboxManager;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    fn context<'a>(policy: &'a PolicyEngine, cancel: &'a AtomicBool) -> ToolContext<'a> {
        ToolContext {
            policy,
            cancel,
            sandbox: Arc::new(SandboxManager::policy_only()),
            timeout: Duration::from_secs(20),
            max_output_bytes: 64 * 1024,
            turn_id: "turn-1",
            call_id: "call-1",
            session_id: "session-1",
            prompt_cache_key: None,
            input: None,
            permissions: None,
        }
    }

    #[test]
    fn emits_bounded_structured_plan_update() {
        let workspace = tempfile::tempdir().unwrap();
        let policy = PolicyEngine::new(workspace.path(), PolicyConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let context = context(&policy, &cancel);
        let args = json!({
            "explanation": "Track the migration",
            "plan": [
                {"step": "update protocol", "status": "completed"},
                {"step": "wire TUI", "status": "in_progress"}
            ]
        });

        let outcome = PlanTool.execute(&context, &args).unwrap();
        assert!(outcome.success);
        assert_eq!(outcome.summary, "Plan updated");
        assert_eq!(outcome.plan_update, Some(parse_update(&args).unwrap()));
        assert!(PlanTool.read_only(&args));
        assert!(!PlanTool.concurrency_safe(&args));
    }

    #[test]
    fn rejects_invalid_plan_shapes() {
        let too_many = (0..=MAX_PLAN_STEPS)
            .map(|index| json!({"step": format!("step {index}"), "status": "pending"}))
            .collect::<Vec<_>>();
        let invalid = [
            json!({}),
            json!({"plan": [], "extra": true}),
            json!({"plan": [{"step": "x", "status": "blocked"}]}),
            json!({"plan": [{"step": "   ", "status": "pending"}]}),
            json!({"plan": [
                {"step": "a", "status": "in_progress"},
                {"step": "b", "status": "in_progress"}
            ]}),
            json!({"explanation": "x".repeat(MAX_EXPLANATION_CHARS + 1), "plan": []}),
            json!({"plan": too_many}),
        ];
        for args in invalid {
            assert!(
                matches!(PlanTool.validate(&args), Err(ToolError::InvalidArgs(_))),
                "{args}"
            );
        }
    }
}
