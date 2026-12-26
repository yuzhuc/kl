use super::*;
use kl_policy::{Action, PolicyConfig, PolicyEngine};
use kl_sandbox::SandboxManager;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicUsize};

#[derive(Clone)]
struct CountingTool {
    calls: Arc<AtomicUsize>,
    deferred: bool,
    always_ask: bool,
    should_defer: bool,
}

impl CountingTool {
    fn new() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
            deferred: false,
            always_ask: false,
            should_defer: false,
        }
    }

    fn with_flags(mut self) -> Self {
        self.deferred = true;
        self.always_ask = true;
        self.should_defer = true;
        self
    }
}

impl Tool for CountingTool {
    fn name(&self) -> &str {
        "count"
    }

    fn description(&self) -> &str {
        "count calls"
    }

    fn parameters(&self) -> Value {
        json!({"type": "object"})
    }

    fn policy_request(&self, _args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Read,
            resource: ".".to_owned(),
        })
    }

    fn execute(&self, _context: &ToolContext<'_>, _args: &Value) -> Result<ToolOutcome, ToolError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(ToolOutcome::ok("ok", "result"))
    }

    fn should_defer(&self, _args: &Value) -> bool {
        self.should_defer
    }

    fn defer_loading(&self) -> bool {
        self.deferred
    }

    fn always_ask(&self) -> bool {
        self.always_ask
    }
}

fn runner(pre_tool: Vec<String>, post_tool: Vec<String>) -> HookRunner {
    HookRunner::new(HookConfig {
        hooks: HookSet {
            pre_tool,
            post_tool,
            ..HookSet::default()
        },
    })
}

#[cfg(not(windows))]
fn escape_single(text: &str) -> String {
    text.replace('\'', "'\\''")
}

fn json_hook_script(
    dir: &Path,
    name: &str,
    context: &str,
    marker: Option<(&Path, &str)>,
) -> String {
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        let mut body = String::from("@echo off\r\n");
        if let Some((marker_path, label)) = marker {
            body.push_str(&format!(
                ">>\"{}\" echo {}\r\n",
                marker_path.display(),
                label
            ));
        }
        body.push_str(&format!(
            "echo {{\"additionalContext\":\"{}\"}}\r\n",
            context
        ));
        std::fs::write(&path, body).unwrap();
        format!("call \"{}\"", path.display())
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(format!("{name}.sh"));
        let mut body = String::from("#!/bin/sh\n");
        if let Some((marker_path, label)) = marker {
            body.push_str(&format!(
                "printf '%s\\n' '{}' >> '{}'\n",
                escape_single(label),
                escape_single(&marker_path.to_string_lossy())
            ));
        }
        body.push_str(&format!(
            "printf '%s\\n' '{{\"additionalContext\":\"{}\"}}'\n",
            escape_single(context)
        ));
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        format!("call \"{}\"", path.display())
    }
}

fn json_stdin_capture_script(dir: &Path, name: &str, capture: &Path, context: &str) -> String {
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        let body = format!(
            "@echo off\r\nfindstr \"^\" > \"{}\"\r\necho {{\"additionalContext\":\"{}\"}}\r\n",
            capture.display(),
            context
        );
        std::fs::write(&path, body).unwrap();
        format!("call \"{}\"", path.display())
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(format!("{name}.sh"));
        let body = format!(
            "#!/bin/sh\ncat > '{}'\nprintf '%s\\n' '{{\"additionalContext\":\"{}\"}}'\n",
            escape_single(&capture.to_string_lossy()),
            escape_single(context)
        );
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        format!("\"{}\"", path.display())
    }
}

fn raw_output_script(dir: &Path, name: &str, output: &str) -> String {
    #[cfg(windows)]
    {
        let path = dir.join(format!("{name}.cmd"));
        std::fs::write(&path, format!("@echo off\r\necho {output}\r\n")).unwrap();
        format!("\"{}\"", path.display())
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(format!("{name}.sh"));
        std::fs::write(
            &path,
            format!("#!/bin/sh\nprintf '%s\\n' '{}'\n", escape_single(output)),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        format!("\"{}\"", path.display())
    }
}

fn exit_hook(code: i32) -> String {
    #[cfg(windows)]
    {
        format!("cmd /C exit {code}")
    }
    #[cfg(not(windows))]
    {
        format!("exit {code}")
    }
}

fn tool_context<'a>(policy: &'a PolicyEngine, cancel: &'a AtomicBool) -> ToolContext<'a> {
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
fn empty_config_succeeds() {
    let runner = runner(Vec::new(), Vec::new());
    let outcome = ToolOutcome::ok("ok", "result");
    assert!(runner.run_pre("count", &json!({}), Path::new(".")).is_ok());
    assert!(runner.run_post("count", &outcome, Path::new(".")).is_ok());
}

#[test]
fn missing_config_file_is_empty() {
    let temp = tempfile::tempdir().unwrap();
    let config = HookConfig::load(&temp.path().join("hooks.toml")).unwrap();
    assert!(config.is_empty());
}

#[test]
fn wrapped_tool_preserves_scheduling_metadata() {
    let wrapped = HookedTool::new(
        Arc::new(CountingTool::new().with_flags()),
        Arc::new(runner(Vec::new(), Vec::new())),
    );
    assert!(wrapped.defer_loading());
    assert!(wrapped.always_ask());
    assert!(wrapped.should_defer(&json!({})));
}

#[test]
fn wrapped_tool_preserves_multi_resource_policy_requests() {
    let wrapped = HookedTool::new(
        Arc::new(kl_tools::ApplyPatchTool),
        Arc::new(runner(Vec::new(), Vec::new())),
    );
    let requests = wrapped
        .policy_requests_for(
            Path::new("."),
            &json!({
                "patch": "*** Begin Patch\n*** Update File: one.txt\n*** Move to: two.txt\n@@\n-old\n+new\n*** End Patch"
            }),
        )
        .unwrap();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.resource.as_str())
            .collect::<Vec<_>>(),
        vec!["one.txt", "two.txt"]
    );
}

#[test]
fn pre_hook_failure_does_not_execute_inner_tool() {
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = tool_context(&policy, &cancel);
    let inner = CountingTool::new();
    let wrapped = HookedTool::new(
        Arc::new(inner.clone()),
        Arc::new(runner(vec![exit_hook(1)], Vec::new())),
    );

    let error = wrapped.execute(&context, &json!({})).unwrap_err();
    assert!(matches!(error, ToolError::Policy(message) if message.contains("hook denied")));
    assert_eq!(inner.calls.load(Ordering::Relaxed), 0);
}

#[test]
fn post_hook_failure_returns_execution_error() {
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = tool_context(&policy, &cancel);
    let inner = CountingTool::new();
    let wrapped = HookedTool::new(
        Arc::new(inner.clone()),
        Arc::new(runner(Vec::new(), vec![exit_hook(1)])),
    );

    let error = wrapped.execute(&context, &json!({})).unwrap_err();
    assert!(matches!(error, ToolError::Execution(message) if message.contains("post hook denied")));
    assert_eq!(inner.calls.load(Ordering::Relaxed), 1);
}

#[test]
fn successful_hooks_preserve_tool_result() {
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = tool_context(&policy, &cancel);
    let inner = CountingTool::new();
    let wrapped = HookedTool::new(
        Arc::new(inner.clone()),
        Arc::new(runner(vec![exit_hook(0)], vec![exit_hook(0)])),
    );

    let outcome = wrapped.execute(&context, &json!({})).unwrap();
    assert_eq!(outcome.summary, "ok");
    assert_eq!(outcome.output, "result");
    assert_eq!(inner.calls.load(Ordering::Relaxed), 1);
}

#[test]
fn hook_timeout_is_reported() {
    let timeout_hook = if cfg!(windows) {
        "ping -n 6 127.0.0.1 >nul"
    } else {
        "sleep 6"
    };
    let runner = runner(vec![timeout_hook.to_owned()], Vec::new());
    let started = Instant::now();
    let error = runner
        .run_pre("count", &json!({}), Path::new("."))
        .unwrap_err();
    assert!(error.contains("timed out"));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn lifecycle_hooks_run_in_order_and_receive_json_on_stdin() {
    let temp = tempfile::tempdir().unwrap();
    let order = temp.path().join("order.txt");
    let first = json_hook_script(
        temp.path(),
        "first",
        "first context",
        Some((&order, "first")),
    );
    let second = json_hook_script(
        temp.path(),
        "second",
        "second context",
        Some((&order, "second")),
    );
    let runner = HookRunner::new(HookConfig {
        hooks: HookSet {
            session_start: vec![first, second],
            ..HookSet::default()
        },
    });
    let output = runner
        .run_session_start("session-1", "startup", temp.path())
        .unwrap();
    assert!(!output.blocked);
    assert_eq!(output.context_text(), "first context\n\nsecond context");
    let run_ids = output
        .additional_context
        .iter()
        .map(|fragment| fragment.hook_run_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(run_ids.len(), 2);
    assert!(run_ids.iter().all(|id| id.starts_with("session_start-")));
    assert_ne!(run_ids[0], run_ids[1]);
    let order_text = std::fs::read_to_string(order).unwrap();
    assert_eq!(
        order_text.lines().collect::<Vec<_>>(),
        vec!["first", "second"]
    );

    let capture = temp.path().join("input.json");
    let prompt_hook = json_stdin_capture_script(temp.path(), "prompt", &capture, "prompt context");
    let runner = HookRunner::new(HookConfig {
        hooks: HookSet {
            user_prompt_submit: vec![prompt_hook],
            ..HookSet::default()
        },
    });
    let output = runner
        .run_user_prompt_submit("session-1", "turn-1", "fix it", temp.path())
        .unwrap();
    assert_eq!(output.context_text(), "prompt context");
    let input: Value = serde_json::from_str(&std::fs::read_to_string(capture).unwrap()).unwrap();
    assert_eq!(input["event"], "UserPromptSubmit");
    assert_eq!(input["session_id"], "session-1");
    assert_eq!(input["turn_id"], "turn-1");
    assert_eq!(input["prompt"], "fix it");
    assert_eq!(input["cwd"], temp.path().display().to_string());
}

#[test]
fn blocked_hook_stops_later_hooks_and_requires_a_reason() {
    let temp = tempfile::tempdir().unwrap();
    let marker = temp.path().join("later.txt");
    let first = raw_output_script(
        temp.path(),
        "block",
        r#"{"decision":"block","reason":"writes disabled"}"#,
    );
    let second = json_hook_script(
        temp.path(),
        "later",
        "should not run",
        Some((&marker, "ran")),
    );
    let runner = HookRunner::new(HookConfig {
        hooks: HookSet {
            pre_tool: vec![first, second],
            ..HookSet::default()
        },
    });
    let output = runner
        .run_pre("write_file", &json!({}), temp.path())
        .unwrap();
    assert!(output.blocked);
    assert_eq!(output.reason.as_deref(), Some("writes disabled"));
    assert!(!marker.exists());

    let no_reason = raw_output_script(temp.path(), "no-reason", r#"{"decision":"block"}"#);
    let runner = HookRunner::new(HookConfig {
        hooks: HookSet {
            stop: vec![no_reason],
            ..HookSet::default()
        },
    });
    let error = runner
        .run_stop("session-1", "turn-1", "done", temp.path())
        .unwrap_err();
    assert!(error.contains("non-empty reason"), "{error}");
}

#[test]
fn tool_hooks_append_additional_context_and_fail_closed_on_invalid_json() {
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = tool_context(&policy, &cancel);
    let inner = CountingTool::new();
    let pre = json_hook_script(temp.path(), "pre-context", "pre note", None);
    let wrapped = HookedTool::new(
        Arc::new(inner.clone()),
        Arc::new(runner(vec![pre], Vec::new())),
    );
    let outcome = wrapped.execute(&context, &json!({})).unwrap();
    assert!(
        outcome
            .output
            .contains("<hook_context>\npre note\n</hook_context>")
    );
    assert_eq!(outcome.hook_prompts.len(), 1);
    assert_eq!(outcome.hook_prompts[0].text, "pre note");
    assert!(outcome.hook_prompts[0].hook_run_id.starts_with("pre_tool-"));

    let invalid = raw_output_script(temp.path(), "invalid", "{not json");
    let runner = HookRunner::new(HookConfig {
        hooks: HookSet {
            post_tool: vec![invalid],
            ..HookSet::default()
        },
    });
    let error = runner
        .run_post("count", &ToolOutcome::ok("ok", "result"), temp.path())
        .unwrap_err();
    assert!(error.contains("invalid JSON output"), "{error}");
}
