//! Local trusted hook configuration. Hooks can deny or fail a tool call, but
//! policy and approval still run first; hooks never grant permissions.

use kl_protocol::exec::HookPromptFragment;
use kl_provider::ToolDefinition;
use kl_tools::{
    InterruptBehavior, PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome, ToolSource,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HOOK_TIMEOUT: Duration = Duration::from_secs(5);
const HOOK_OUTPUT_LIMIT: usize = 4 * 1024;
const HOOK_CONTEXT_LIMIT: usize = 16 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
static HOOK_RUN_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct HookConfig {
    pub hooks: HookSet,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct HookSet {
    #[serde(alias = "PreToolUse")]
    pub pre_tool: Vec<String>,
    #[serde(alias = "PostToolUse")]
    pub post_tool: Vec<String>,
    #[serde(alias = "SessionStart")]
    pub session_start: Vec<String>,
    #[serde(alias = "UserPromptSubmit")]
    pub user_prompt_submit: Vec<String>,
    #[serde(alias = "Stop")]
    pub stop: Vec<String>,
    #[serde(alias = "SubagentStop")]
    pub subagent_stop: Vec<String>,
}

impl HookConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => {
                return Err(format!("cannot read {}: {error}", path.display()));
            }
        };
        toml::from_str(&text).map_err(|error| format!("cannot parse {}: {error}", path.display()))
    }

    pub fn is_empty(&self) -> bool {
        self.hooks.pre_tool.is_empty()
            && self.hooks.post_tool.is_empty()
            && self.hooks.session_start.is_empty()
            && self.hooks.user_prompt_submit.is_empty()
            && self.hooks.stop.is_empty()
            && self.hooks.subagent_stop.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookOutput {
    pub blocked: bool,
    pub reason: Option<String>,
    pub additional_context: Vec<HookPromptFragment>,
    pub truncated: bool,
}

impl HookOutput {
    pub fn merge(&mut self, mut other: HookOutput) {
        if !self.blocked && other.blocked {
            self.blocked = true;
            self.reason = other.reason.take();
        }
        self.truncated |= other.truncated;
        let mut current_len = self.context_text().len();
        for fragment in other.additional_context.drain(..) {
            let text = fragment.text.trim();
            if text.is_empty() {
                continue;
            }
            let separator = if self.additional_context.is_empty() {
                0
            } else {
                2
            };
            if current_len.saturating_add(separator) >= HOOK_CONTEXT_LIMIT {
                self.truncated = true;
                break;
            }
            let allowed = HOOK_CONTEXT_LIMIT - current_len - separator;
            let clipped = truncate_utf8(text, allowed);
            if clipped.len() < text.len() {
                self.truncated = true;
            }
            if !clipped.is_empty() {
                current_len += separator + clipped.len();
                self.additional_context.push(HookPromptFragment {
                    text: clipped.to_owned(),
                    hook_run_id: fragment.hook_run_id,
                });
            }
            if clipped.len() < text.len() {
                break;
            }
        }
    }

    pub fn context_text(&self) -> String {
        self.additional_context
            .iter()
            .map(|fragment| fragment.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfiguredHook {
    pub event: &'static str,
    pub index: usize,
    pub command: String,
}

#[derive(Debug, Clone)]
pub struct HookRunner {
    hooks: HookSet,
}

impl HookRunner {
    pub fn new(config: HookConfig) -> Self {
        Self {
            hooks: config.hooks,
        }
    }

    pub fn has_tool_hooks(&self) -> bool {
        !self.hooks.pre_tool.is_empty() || !self.hooks.post_tool.is_empty()
    }

    pub fn list(&self) -> Vec<ConfiguredHook> {
        let groups = [
            ("session_start", &self.hooks.session_start),
            ("user_prompt_submit", &self.hooks.user_prompt_submit),
            ("pre_tool", &self.hooks.pre_tool),
            ("post_tool", &self.hooks.post_tool),
            ("stop", &self.hooks.stop),
            ("subagent_stop", &self.hooks.subagent_stop),
        ];
        groups
            .into_iter()
            .flat_map(|(event, hooks)| {
                hooks
                    .iter()
                    .enumerate()
                    .map(move |(index, command)| ConfiguredHook {
                        event,
                        index,
                        command: command.clone(),
                    })
            })
            .collect()
    }

    pub fn run_session_start(
        &self,
        session_id: &str,
        source: &str,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        let payload = json!({
            "event": "SessionStart",
            "event_key": "session_start",
            "session_id": session_id,
            "source": source,
            "cwd": workspace.display().to_string(),
        });
        self.run_scripts(
            &self.hooks.session_start,
            "session_start",
            "SessionStart",
            &payload,
            workspace,
        )
    }

    pub fn run_user_prompt_submit(
        &self,
        session_id: &str,
        turn_id: &str,
        prompt: &str,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        let payload = json!({
            "event": "UserPromptSubmit",
            "event_key": "user_prompt_submit",
            "session_id": session_id,
            "turn_id": turn_id,
            "prompt": prompt,
            "cwd": workspace.display().to_string(),
        });
        self.run_scripts(
            &self.hooks.user_prompt_submit,
            "user_prompt_submit",
            "UserPromptSubmit",
            &payload,
            workspace,
        )
    }

    #[cfg(test)]
    pub fn run_pre(
        &self,
        tool: &str,
        args: &Value,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        self.run_pre_for(tool, args, "", "", "", workspace)
    }

    pub fn run_pre_for(
        &self,
        tool: &str,
        args: &Value,
        session_id: &str,
        turn_id: &str,
        call_id: &str,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        let payload = json!({
            "event": "PreToolUse",
            "event_key": "pre_tool",
            "session_id": session_id,
            "turn_id": turn_id,
            "call_id": call_id,
            "tool_name": tool,
            "tool_input": args,
            "cwd": workspace.display().to_string(),
        });
        self.run_scripts(
            &self.hooks.pre_tool,
            "pre_tool",
            "PreToolUse",
            &payload,
            workspace,
        )
    }

    #[allow(dead_code)]
    pub fn run_post(
        &self,
        tool: &str,
        outcome: &ToolOutcome,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        self.run_post_for(tool, &Value::Null, "", "", "", outcome, workspace)
    }

    pub fn run_post_for(
        &self,
        tool: &str,
        args: &Value,
        session_id: &str,
        turn_id: &str,
        call_id: &str,
        outcome: &ToolOutcome,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        let payload = json!({
            "event": "PostToolUse",
            "event_key": "post_tool",
            "session_id": session_id,
            "turn_id": turn_id,
            "call_id": call_id,
            "tool_name": tool,
            "tool_input": args,
            "tool_ok": outcome.success,
            "tool_summary": outcome.summary,
            "tool_output": outcome.output,
            "cwd": workspace.display().to_string(),
        });
        self.run_scripts(
            &self.hooks.post_tool,
            "post_tool",
            "PostToolUse",
            &payload,
            workspace,
        )
    }

    pub fn run_stop(
        &self,
        session_id: &str,
        turn_id: &str,
        last_assistant_message: &str,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        let payload = json!({
            "event": "Stop",
            "event_key": "stop",
            "session_id": session_id,
            "turn_id": turn_id,
            "last_assistant_message": last_assistant_message,
            "cwd": workspace.display().to_string(),
        });
        self.run_scripts(&self.hooks.stop, "stop", "Stop", &payload, workspace)
    }

    pub fn run_subagent_stop(
        &self,
        session_id: &str,
        turn_id: &str,
        agent_id: &str,
        last_assistant_message: &str,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        let payload = json!({
            "event": "SubagentStop",
            "event_key": "subagent_stop",
            "session_id": session_id,
            "turn_id": turn_id,
            "agent_id": agent_id,
            "last_assistant_message": last_assistant_message,
            "cwd": workspace.display().to_string(),
        });
        self.run_scripts(
            &self.hooks.subagent_stop,
            "subagent_stop",
            "SubagentStop",
            &payload,
            workspace,
        )
    }

    fn run_scripts(
        &self,
        hooks: &[String],
        event_key: &str,
        event_name: &str,
        payload: &Value,
        workspace: &Path,
    ) -> Result<HookOutput, String> {
        let mut combined = HookOutput::default();
        for (index, hook) in hooks.iter().enumerate() {
            let mut output = run_hook(hook, event_key, event_name, payload, workspace)
                .map_err(|error| format!("{event_name} hook #{} failed: {error}", index + 1))?;
            let run_id = format!(
                "{event_key}-{}",
                HOOK_RUN_COUNTER.fetch_add(1, Ordering::Relaxed) + 1
            );
            for fragment in &mut output.additional_context {
                if fragment.hook_run_id.is_empty() {
                    fragment.hook_run_id = run_id.clone();
                }
            }
            combined.merge(output);
            if combined.blocked {
                break;
            }
        }
        Ok(combined)
    }
}

pub struct HookedTool {
    inner: Arc<dyn Tool>,
    runner: Arc<HookRunner>,
}

impl HookedTool {
    pub fn new(inner: Arc<dyn Tool>, runner: Arc<HookRunner>) -> Self {
        Self { inner, runner }
    }
}

impl Tool for HookedTool {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn description(&self) -> &str {
        self.inner.description()
    }

    fn parameters(&self) -> Value {
        self.inner.parameters()
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        self.inner.policy_request(args)
    }

    fn policy_request_for(
        &self,
        workspace: &Path,
        args: &Value,
    ) -> Result<PolicyRequest, ToolError> {
        self.inner.policy_request_for(workspace, args)
    }

    fn policy_requests_for(
        &self,
        workspace: &Path,
        args: &Value,
    ) -> Result<Vec<PolicyRequest>, ToolError> {
        self.inner.policy_requests_for(workspace, args)
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        self.inner.validate(args)
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let workspace = context.policy.workspace();
        let pre = self
            .runner
            .run_pre_for(
                self.name(),
                args,
                context.session_id,
                context.turn_id,
                context.call_id,
                workspace,
            )
            .map_err(|reason| ToolError::Policy(format!("hook denied: {reason}")))?;
        if pre.blocked {
            return Err(ToolError::Policy(format!(
                "hook denied: {}",
                pre.reason.as_deref().unwrap_or("blocked without a reason")
            )));
        }

        let mut outcome = self.inner.execute(context, args)?;
        let post = self
            .runner
            .run_post_for(
                self.name(),
                args,
                context.session_id,
                context.turn_id,
                context.call_id,
                &outcome,
                workspace,
            )
            .map_err(|reason| ToolError::Execution(format!("post hook denied: {reason}")))?;
        if post.blocked {
            return Err(ToolError::Execution(format!(
                "post hook denied: {}",
                post.reason.as_deref().unwrap_or("blocked without a reason")
            )));
        }
        let hook_prompts: Vec<_> = pre
            .additional_context
            .into_iter()
            .chain(post.additional_context)
            .collect();
        let additional_context = HookOutput {
            additional_context: hook_prompts.clone(),
            truncated: pre.truncated || post.truncated,
            ..HookOutput::default()
        }
        .context_text();
        if !additional_context.is_empty() {
            if !outcome.output.is_empty() {
                outcome.output.push_str("\n\n");
            }
            outcome.output.push_str("<hook_context>\n");
            outcome.output.push_str(&additional_context);
            outcome.output.push_str("\n</hook_context>");
        }
        outcome.hook_prompts.extend(hook_prompts);
        Ok(outcome)
    }

    fn read_only(&self, args: &Value) -> bool {
        self.inner.read_only(args)
    }

    fn destructive(&self, args: &Value) -> bool {
        self.inner.destructive(args)
    }

    fn concurrency_safe(&self, args: &Value) -> bool {
        self.inner.concurrency_safe(args)
    }

    fn should_defer(&self, args: &Value) -> bool {
        self.inner.should_defer(args)
    }

    fn defer_loading(&self) -> bool {
        self.inner.defer_loading()
    }

    fn always_ask(&self) -> bool {
        self.inner.always_ask()
    }

    fn requires_vision(&self) -> bool {
        self.inner.requires_vision()
    }

    fn interactive_input(&self) -> bool {
        self.inner.interactive_input()
    }

    fn interrupt_behavior(&self) -> InterruptBehavior {
        self.inner.interrupt_behavior()
    }

    fn max_result_chars(&self) -> usize {
        self.inner.max_result_chars()
    }

    fn source(&self) -> ToolSource {
        self.inner.source()
    }

    fn definition(&self) -> ToolDefinition {
        self.inner.definition()
    }
}

fn run_hook(
    script: &str,
    event_key: &str,
    event_name: &str,
    payload: &Value,
    workspace: &Path,
) -> Result<HookOutput, String> {
    let mut files = OutputFiles::new()?;
    let payload_text = serde_json::to_string(payload)
        .map_err(|error| format!("cannot encode hook input: {error}"))?;
    let tool_name = payload
        .get("tool_name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let tool_args = payload
        .get("tool_input")
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| format!("cannot encode tool arguments: {error}"))?
        .unwrap_or_default();
    let tool_ok = payload
        .get("tool_ok")
        .and_then(Value::as_bool)
        .map(|ok| if ok { "true" } else { "false" })
        .unwrap_or("");
    let tool_summary = payload
        .get("tool_summary")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut command = shell_command(script);
    command
        .env("KL_HOOK_EVENT", event_key)
        .env("KL_HOOK_EVENT_NAME", event_name)
        .env(
            "KL_SESSION_ID",
            payload
                .get("session_id")
                .and_then(Value::as_str)
                .unwrap_or(""),
        )
        .env(
            "KL_TURN_ID",
            payload.get("turn_id").and_then(Value::as_str).unwrap_or(""),
        )
        .env("KL_TOOL_NAME", tool_name)
        .env("KL_TOOL_ARGS", tool_args)
        .env("KL_WORKSPACE", workspace)
        .env("KL_TOOL_OK", tool_ok)
        .env("KL_TOOL_SUMMARY", tool_summary);
    if let Some(prompt) = payload.get("prompt").and_then(Value::as_str) {
        command.env("KL_PROMPT", prompt);
    }
    let (stdout, stderr) = files.take_stdio()?;
    command.stdin(Stdio::piped()).stdout(stdout).stderr(stderr);

    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot start hook: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload_text.as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    let deadline = Instant::now() + HOOK_TIMEOUT;
    let (status, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status, false),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let status = child
                    .wait()
                    .map_err(|error| format!("cannot wait for timed-out hook: {error}"))?;
                break (status, true);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("cannot wait for hook: {error}"));
            }
        }
    };

    let stdout = read_capped(&files.stdout);
    let stderr = read_capped(&files.stderr);
    if timed_out {
        return Err(stream_reason("hook timed out after 5s", &stdout, &stderr));
    }
    if !status.success() {
        return Err(exit_reason(status, &stdout, &stderr));
    }
    parse_hook_output(&stdout)
}

fn parse_hook_output(stdout: &str) -> Result<HookOutput, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() || !trimmed.starts_with('{') {
        return Ok(HookOutput::default());
    }
    let value: Value =
        serde_json::from_str(trimmed).map_err(|error| format!("invalid JSON output: {error}"))?;
    let mut output = HookOutput::default();
    if let Some(decision) = value.get("decision").and_then(Value::as_str) {
        match decision.to_ascii_lowercase().as_str() {
            "block" | "deny" => output.blocked = true,
            "allow" | "approve" | "allow_session" => {}
            other => return Err(format!("unsupported decision: {other}")),
        }
    }
    if value.get("continue").and_then(Value::as_bool) == Some(false) {
        output.blocked = true;
    }
    let specific = value
        .get("hookSpecificOutput")
        .or_else(|| value.get("hook_specific_output"));
    if let Some(permission) = specific.and_then(|specific| {
        specific
            .get("permissionDecision")
            .or_else(|| specific.get("permission_decision"))
    }) {
        if permission
            .as_str()
            .is_some_and(|decision| decision.eq_ignore_ascii_case("deny"))
        {
            output.blocked = true;
        }
    }
    let reason = value
        .get("reason")
        .or_else(|| value.get("stopReason"))
        .or_else(|| value.get("stop_reason"))
        .or_else(|| {
            specific.and_then(|specific| {
                specific
                    .get("permissionDecisionReason")
                    .or_else(|| specific.get("permission_decision_reason"))
            })
        })
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
        .map(str::to_owned);
    if output.blocked {
        output.reason =
            Some(reason.ok_or_else(|| "blocked without a non-empty reason".to_owned())?);
    }
    for context in [
        value.get("additionalContext"),
        value.get("additional_context"),
        specific.and_then(|specific| {
            specific
                .get("additionalContext")
                .or_else(|| specific.get("additional_context"))
        }),
    ] {
        collect_additional_context(context, &mut output);
    }
    Ok(output)
}

fn collect_additional_context(value: Option<&Value>, output: &mut HookOutput) {
    let texts: Vec<&str> = match value {
        Some(Value::String(text)) => vec![text.as_str()],
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    for text in texts {
        output.merge(HookOutput {
            additional_context: vec![HookPromptFragment {
                text: text.to_owned(),
                hook_run_id: String::new(),
            }],
            ..HookOutput::default()
        });
    }
}

fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    &text[..end]
}

fn shell_command(script: &str) -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.arg("/C");
        command.raw_arg(script);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new("sh");
        command.arg("-c").arg(script);
        command
    }
}

fn exit_reason(status: ExitStatus, stdout: &str, stderr: &str) -> String {
    let message = match status.code() {
        Some(code) => format!("hook exited with code {code}"),
        None => "hook terminated without an exit code".to_owned(),
    };
    stream_reason(&message, stdout, stderr)
}

fn stream_reason(message: &str, stdout: &str, stderr: &str) -> String {
    let mut reason = message.to_owned();
    if !stdout.is_empty() {
        reason.push_str(&format!("; stdout: {stdout}"));
    }
    if !stderr.is_empty() {
        reason.push_str(&format!("; stderr: {stderr}"));
    }
    reason
}

fn read_capped(path: &Path) -> String {
    let Ok(file) = File::open(path) else {
        return String::new();
    };
    let mut bytes = Vec::with_capacity(HOOK_OUTPUT_LIMIT);
    if file
        .take(HOOK_OUTPUT_LIMIT as u64)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

struct OutputFiles {
    stdout: PathBuf,
    stderr: PathBuf,
    stdout_file: Option<File>,
    stderr_file: Option<File>,
}

impl OutputFiles {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir();
        let stdout = base.join(format!("kl-hook-{}-{stamp}-{id}.out", std::process::id()));
        let stderr = base.join(format!("kl-hook-{}-{stamp}-{id}.err", std::process::id()));
        let stdout_file = create_temp_file(&stdout)?;
        let stderr_file = match create_temp_file(&stderr) {
            Ok(file) => file,
            Err(error) => {
                let _ = std::fs::remove_file(&stdout);
                return Err(error);
            }
        };
        Ok(Self {
            stdout,
            stderr,
            stdout_file: Some(stdout_file),
            stderr_file: Some(stderr_file),
        })
    }

    fn take_stdio(&mut self) -> Result<(Stdio, Stdio), String> {
        let Some(stdout) = self.stdout_file.take() else {
            return Err("hook stdout capture was already consumed".to_owned());
        };
        let Some(stderr) = self.stderr_file.take() else {
            return Err("hook stderr capture was already consumed".to_owned());
        };
        Ok((Stdio::from(stdout), Stdio::from(stderr)))
    }
}

impl Drop for OutputFiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.stdout);
        let _ = std::fs::remove_file(&self.stderr);
    }
}

fn create_temp_file(path: &Path) -> Result<File, String> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("cannot create hook capture {}: {error}", path.display()))
}

#[cfg(test)]
mod tests;
