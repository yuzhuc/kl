use super::*;
use kl_policy::{Action, PolicyConfig};
use serde_json::json;
use std::sync::atomic::AtomicBool;

fn context<'a>(policy: &'a PolicyEngine, cancel: &'a AtomicBool) -> ToolContext<'a> {
    ToolContext {
        policy,
        cancel,
        sandbox: Arc::new(SandboxManager::policy_only()),
        timeout: Duration::from_secs(20),
        max_output_bytes: 64 * 1024,
    }
}

#[test]
fn builtin_tool_metadata() {
    let registry = ToolRegistry::builtin();

    for name in ["read_file", "grep", "glob"] {
        let tool = registry.get(name).unwrap();
        assert!(tool.read_only(&json!({})), "{name}");
        assert!(tool.concurrency_safe(&json!({})), "{name}");
        assert_eq!(tool.source(), ToolSource::Builtin);
    }

    let job = registry.get("job").unwrap();
    assert!(job.read_only(&json!({"action": "status", "job_id": "job-1"})));
    assert!(job.read_only(&json!({"action": "list"})));

    let memory = registry.get("memory").unwrap();
    for args in [
        json!({"action": "list"}),
        json!({"action": "read", "name": "notes.md"}),
    ] {
        assert!(memory.read_only(&args), "{args}");
        assert!(memory.concurrency_safe(&args), "{args}");
        assert!(!memory.destructive(&args), "{args}");
    }
    for args in [
        json!({"action": "write", "name": "notes.md", "content": "x"}),
        json!({"action": "delete", "name": "notes.md"}),
    ] {
        assert!(!memory.read_only(&args), "{args}");
        assert!(!memory.concurrency_safe(&args), "{args}");
        assert!(memory.destructive(&args), "{args}");
    }

    let todo = registry.get("todo").unwrap();
    for args in [
        json!({"action": "add", "title": "write tests"}),
        json!({"action": "update", "id": "t1", "title": "write tests"}),
        json!({"action": "complete", "id": "t1"}),
    ] {
        assert!(!todo.read_only(&args), "{args}");
        assert!(!todo.concurrency_safe(&args), "{args}");
        assert!(todo.destructive(&args), "{args}");
    }
    let listed = json!({"action": "list"});
    assert!(todo.read_only(&listed));
    assert!(todo.concurrency_safe(&listed));
    assert!(!todo.destructive(&listed));

    for name in ["write_file", "edit_file", "shell", "git", "worktree", "job"] {
        let tool = registry.get(name).unwrap();
        assert!(tool.destructive(&json!({})), "{name}");
        assert!(!tool.read_only(&json!({})), "{name}");
        assert!(!tool.concurrency_safe(&json!({})), "{name}");
        assert_eq!(tool.source(), ToolSource::Builtin);
    }

    for name in registry.names() {
        let tool = registry.get(&name).unwrap();
        assert!(!tool.should_defer(&json!({})), "{name}");
    }
}

#[test]
fn read_write_edit_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(
        temp.path(),
        PolicyConfig {
            auto_approve_edits: true,
            auto_approve_shell: true,
            ..PolicyConfig::default()
        },
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);

    let write = WriteFileTool
        .execute(
            &context,
            &json!({"path": "src/main.rs", "content": "fn main() {}\n"}),
        )
        .unwrap();
    assert!(write.success);
    assert!(write.diff.unwrap().contains("fn main"));

    let read = ReadFileTool
        .execute(&context, &json!({"path": "src/main.rs"}))
        .unwrap();
    assert!(read.output.contains("fn main"));

    let edit = EditFileTool
        .execute(
            &context,
            &json!({
                "path": "src/main.rs",
                "old_string": "fn main()",
                "new_string": "fn kl_main()"
            }),
        )
        .unwrap();
    assert!(edit.success);
    assert!(edit.diff.unwrap().contains("kl_main"));
}

#[test]
fn path_escape_is_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(
        temp.path(),
        PolicyConfig {
            auto_approve_edits: true,
            ..PolicyConfig::default()
        },
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);
    let error = ReadFileTool
        .execute(&context, &json!({"path": "../../secret.txt"}))
        .unwrap_err();
    assert!(matches!(error, ToolError::Policy(_)));
}

#[test]
fn grep_and_glob_find_files() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("src")).unwrap();
    std::fs::write(temp.path().join("src/a.rs"), "fn alpha() {}\n").unwrap();
    std::fs::write(temp.path().join("src/b.txt"), "alpha\n").unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);

    let grep = GrepTool
        .execute(
            &context,
            &json!({"pattern": "alpha", "path": ".", "glob": "*.rs"}),
        )
        .unwrap();
    assert!(grep.output.contains("src/a.rs"));
    assert!(!grep.output.contains("b.txt"));

    let glob = GlobTool
        .execute(&context, &json!({"pattern": "*.rs"}))
        .unwrap();
    assert!(glob.output.contains("src/a.rs"));
}

#[test]
fn shell_env_allowlist_hides_unlisted_variables() {
    unsafe {
        std::env::set_var("KL_TOOL_TEST_ALLOWED", "visible-value");
        std::env::set_var("KL_TOOL_TEST_DENIED", "hidden-value");
    }
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(
        temp.path(),
        PolicyConfig {
            auto_approve_shell: true,
            env_allowlist: vec!["KL_TOOL_TEST_ALLOWED".to_owned()],
            ..PolicyConfig::default()
        },
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);
    let command = if cfg!(windows) {
        "echo [%KL_TOOL_TEST_ALLOWED%] [%KL_TOOL_TEST_DENIED%]"
    } else {
        "printf '[%s] [%s]' \"$KL_TOOL_TEST_ALLOWED\" \"$KL_TOOL_TEST_DENIED\""
    };
    let outcome = ShellTool
        .execute(&context, &json!({"command": command}))
        .unwrap();
    assert!(outcome.output.contains("visible-value"));
    assert!(!outcome.output.contains("hidden-value"));
}

#[test]
fn shell_runs_and_reports_output() {
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(
        temp.path(),
        PolicyConfig {
            auto_approve_shell: true,
            ..PolicyConfig::default()
        },
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);
    let command = if cfg!(windows) {
        "echo hello"
    } else {
        "printf hello"
    };
    let outcome = ShellTool
        .execute(&context, &json!({"command": command}))
        .unwrap();
    assert!(outcome.success);
    assert!(outcome.output.contains("hello"));
}

#[test]
fn git_status_runs() {
    if std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(temp.path())
        .status()
        .unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);
    let outcome = GitTool
        .execute(&context, &json!({"args": ["status", "--short"]}))
        .unwrap();
    assert!(outcome.success);
}

#[test]
fn shell_git_disables_repository_configured_programs() {
    if std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(temp.path())
            .status()
            .unwrap()
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "test"]);
    std::fs::write(temp.path().join("a.txt"), "before").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-qm", "init"]);

    let marker = temp.path().join("external-diff-ran.txt");
    #[cfg(windows)]
    let script = {
        let path = temp.path().join("external-diff.cmd");
        std::fs::write(
            &path,
            format!("@echo ran>\"{}\"\r\n@exit /b 0\r\n", marker.display()),
        )
        .unwrap();
        path
    };
    #[cfg(unix)]
    let script = {
        use std::os::unix::fs::PermissionsExt;
        let path = temp.path().join("external-diff.sh");
        std::fs::write(
            &path,
            format!("#!/bin/sh\nprintf ran > '{}'\nexit 0\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    let script = script.to_string_lossy().replace('\\', "/");
    git(&["config", "diff.external", &script]);
    std::fs::write(temp.path().join("a.txt"), "after").unwrap();
    let _ = std::process::Command::new("git")
        .args(["diff", "--ext-diff", "--", "a.txt"])
        .current_dir(temp.path())
        .output()
        .unwrap();
    assert!(marker.exists(), "test setup did not trigger external diff");
    std::fs::remove_file(&marker).unwrap();

    let policy = PolicyEngine::new(
        temp.path(),
        PolicyConfig {
            auto_approve_shell: true,
            ..PolicyConfig::default()
        },
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);
    let outcome = ShellTool
        .execute(
            &context,
            &json!({"command": "git diff --ext-diff -- a.txt"}),
        )
        .unwrap();
    assert!(!marker.exists(), "repository external diff was executed");
    assert!(
        !outcome.success,
        "expected --ext-diff to fail closed: {}",
        outcome.output
    );
}

#[test]
fn grep_and_glob_skip_sensitive_files() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join(".env"), "KL_SENSITIVE_VALUE=secret\n").unwrap();
    std::fs::create_dir(temp.path().join(".ssh")).unwrap();
    std::fs::write(temp.path().join(".ssh").join("key"), "KL_SENSITIVE_VALUE\n").unwrap();
    std::fs::write(temp.path().join("visible.txt"), "visible\n").unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);

    let grep = GrepTool
        .execute(
            &context,
            &json!({"pattern": "KL_SENSITIVE_VALUE", "path": ".", "glob": ".env"}),
        )
        .unwrap();
    assert!(grep.output.is_empty(), "{}", grep.output);

    let glob = GlobTool
        .execute(&context, &json!({"pattern": ".env"}))
        .unwrap();
    assert!(glob.output.is_empty(), "{}", glob.output);

    let explicit = GrepTool
        .execute(
            &context,
            &json!({"pattern": "KL_SENSITIVE_VALUE", "path": ".ssh"}),
        )
        .unwrap();
    assert!(explicit.output.contains("key:1:"), "{}", explicit.output);
}

#[test]
fn read_file_honors_offset_and_limit_without_reading_whole_file() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("lines.txt"), "one\ntwo\nthree\n").unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);

    let read = ReadFileTool
        .execute(
            &context,
            &json!({"path": "lines.txt", "offset": 2, "limit": 1}),
        )
        .unwrap();
    assert_eq!(read.output, "     2: two");
    assert!(!read.output.contains("one"));
    assert!(!read.output.contains("three"));
}

#[test]
fn read_file_bounds_a_single_long_line() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("long.txt"), "x".repeat(128 * 1024)).unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = ToolContext {
        policy: &policy,
        cancel: &cancel,
        sandbox: Arc::new(SandboxManager::policy_only()),
        timeout: Duration::from_secs(20),
        max_output_bytes: 1024,
    };

    let read = ReadFileTool
        .execute(&context, &json!({"path": "long.txt"}))
        .unwrap();
    assert!(read.output.contains("line truncated"));
    assert!(read.output.len() < 1200, "{}", read.output.len());
}

#[test]
fn edit_file_rejects_invalid_utf8_without_touching_the_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("binary.txt");
    let original = [b'x', 0xff, b'y'];
    std::fs::write(&path, original).unwrap();
    let policy = PolicyEngine::new(
        temp.path(),
        PolicyConfig {
            auto_approve_edits: true,
            ..PolicyConfig::default()
        },
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);

    let error = EditFileTool
        .execute(
            &context,
            &json!({"path": "binary.txt", "old_string": "x", "new_string": "z"}),
        )
        .unwrap_err();
    assert!(matches!(error, ToolError::Io(message) if message.contains("UTF-8")));
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn all_git_commands_require_git_write_approval() {
    for args in [
        json!(["status", "--short"]),
        json!(["diff", "a.txt"]),
        json!(["diff", "--no-index", "a.txt", "C:\\outside.txt"]),
        json!(["commit", "-m", "x"]),
    ] {
        let request = GitTool.policy_request(&json!({ "args": args })).unwrap();
        assert_eq!(request.action, Action::GitWrite, "{args}");
    }
}
