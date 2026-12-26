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
        turn_id: "turn-1",
        call_id: "call-1",
        session_id: "session-1",
        prompt_cache_key: None,
        input: None,
        permissions: None,
    }
}

fn edit_policy(root: &std::path::Path, auto_approve_edits: bool) -> PolicyEngine {
    PolicyEngine::new(
        root,
        PolicyConfig {
            auto_approve_edits,
            ..PolicyConfig::default()
        },
    )
    .unwrap()
}

fn apply_patch(
    policy: &PolicyEngine,
    cancel: &AtomicBool,
    patch: &str,
) -> Result<ToolOutcome, ToolError> {
    ApplyPatchTool.execute(&context(policy, cancel), &json!({"patch": patch}))
}

#[test]
fn builtin_tool_metadata() {
    let registry = ToolRegistry::builtin();

    for name in ["read_file", "grep", "glob", "view_image"] {
        let tool = registry.get(name).unwrap();
        assert!(tool.read_only(&json!({})), "{name}");
        assert!(tool.concurrency_safe(&json!({})), "{name}");
        assert_eq!(tool.source(), ToolSource::Builtin);
    }
    assert!(registry.get("view_image").unwrap().requires_vision());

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

    for name in [
        "write_file",
        "edit_file",
        "apply_patch",
        "shell",
        "git",
        "worktree",
        "job",
    ] {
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

const TINY_PNG_BYTES: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 0, 2, 0, 0, 5, 0, 1,
    122, 94, 171, 63, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

#[test]
fn view_image_returns_validated_image_bytes() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("screen.png"), TINY_PNG_BYTES).unwrap();
    std::fs::write(temp.path().join("not-image.txt"), b"plain text").unwrap();
    std::fs::create_dir(temp.path().join("images")).unwrap();
    let policy = edit_policy(temp.path(), false);
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);

    let outcome = ViewImageTool
        .execute(
            &context,
            &json!({"path": "screen.png", "detail": "original"}),
        )
        .unwrap();
    assert_eq!(outcome.images.len(), 1);
    assert_eq!(outcome.images[0].name, "screen.png");
    assert_eq!(outcome.images[0].media_type, "image/png");
    assert_eq!(outcome.images[0].bytes, TINY_PNG_BYTES);
    assert!(outcome.output.contains(r#""detail":"original""#));
    assert!(outcome.summary.contains("image/png"));

    let detail = ViewImageTool
        .execute(&context, &json!({"path": "screen.png", "detail": "low"}))
        .unwrap_err();
    assert!(matches!(detail, ToolError::InvalidArgs(_)));

    let invalid = ViewImageTool
        .execute(&context, &json!({"path": "not-image.txt"}))
        .unwrap_err();
    assert!(matches!(invalid, ToolError::Execution(_)));

    let directory = ViewImageTool
        .execute(&context, &json!({"path": "images"}))
        .unwrap_err();
    assert!(matches!(directory, ToolError::NotFound(_)));

    let escaped = ViewImageTool
        .execute(&context, &json!({"path": "../screen.png"}))
        .unwrap_err();
    assert!(matches!(escaped, ToolError::Policy(_)));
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
fn apply_patch_add_update_move_delete_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("old")).unwrap();
    std::fs::write(temp.path().join("modify.txt"), "line1\nline2\n").unwrap();
    std::fs::write(temp.path().join("delete.txt"), "obsolete\n").unwrap();
    std::fs::write(temp.path().join("old/name.txt"), "from\n").unwrap();
    let policy = edit_policy(temp.path(), true);
    let cancel = AtomicBool::new(false);

    let outcome = apply_patch(
        &policy,
        &cancel,
        r#"*** Begin Patch
*** Add File: nested/new.txt
+created
*** Update File: modify.txt
@@
-line2
+changed
*** Update File: old/name.txt
*** Move to: renamed/dir/name.txt
@@
-from
+new
*** Delete File: delete.txt
*** End Patch"#,
    )
    .unwrap();

    assert!(outcome.success);
    assert_eq!(
        outcome.output,
        "Success. Updated the following files:\nA nested/new.txt\nM modify.txt\nM renamed/dir/name.txt\nD delete.txt"
    );
    let diff = outcome.diff.unwrap();
    assert!(diff.contains("a/nested/new.txt"));
    assert!(diff.contains("b/modify.txt"));
    assert_eq!(
        std::fs::read_to_string(temp.path().join("nested/new.txt")).unwrap(),
        "created\n"
    );
    assert_eq!(
        std::fs::read_to_string(temp.path().join("modify.txt")).unwrap(),
        "line1\nchanged\n"
    );
    assert!(!temp.path().join("old/name.txt").exists());
    assert_eq!(
        std::fs::read_to_string(temp.path().join("renamed/dir/name.txt")).unwrap(),
        "new\n"
    );
    assert!(!temp.path().join("delete.txt").exists());
}

#[test]
fn apply_patch_preserves_crlf_and_supports_multiple_chunks_at_eof() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("crlf.txt");
    std::fs::write(&path, b"one\r\ntwo\r\nthree").unwrap();
    let policy = edit_policy(temp.path(), false);
    let cancel = AtomicBool::new(false);

    let outcome = apply_patch(
        &policy,
        &cancel,
        r#"*** Begin Patch
*** Update File: crlf.txt
@@
-one
+uno
@@
 two
+between
 three
*** End of File
*** End Patch"#,
    )
    .unwrap();

    assert_eq!(
        outcome.output,
        "Success. Updated the following files:\nM crlf.txt"
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"uno\r\ntwo\r\nbetween\r\nthree\r\n"
    );
}

#[test]
fn apply_patch_overwrites_non_text_and_move_destinations() {
    let temp = tempfile::tempdir().unwrap();
    let binary = temp.path().join("binary.dat");
    std::fs::write(&binary, [0xff, 0xfe, 0xfd]).unwrap();
    std::fs::write(temp.path().join("source.txt"), "before\n").unwrap();
    std::fs::write(temp.path().join("destination.txt"), "existing\n").unwrap();
    let policy = edit_policy(temp.path(), true);
    let cancel = AtomicBool::new(false);

    let add = apply_patch(
        &policy,
        &cancel,
        "*** Begin Patch\n*** Add File: binary.dat\n+text\n*** End Patch",
    )
    .unwrap();
    assert_eq!(
        add.output,
        "Success. Updated the following files:\nA binary.dat"
    );
    assert_eq!(std::fs::read_to_string(&binary).unwrap(), "text\n");

    let moved = apply_patch(
        &policy,
        &cancel,
        "*** Begin Patch\n*** Update File: source.txt\n*** Move to: destination.txt\n@@\n-before\n+after\n*** End Patch",
    )
    .unwrap();
    assert_eq!(
        moved.output,
        "Success. Updated the following files:\nM destination.txt"
    );
    assert!(!temp.path().join("source.txt").exists());
    assert_eq!(
        std::fs::read_to_string(temp.path().join("destination.txt")).unwrap(),
        "after\n"
    );
}

#[test]
fn apply_patch_rejects_duplicate_targets_before_writing() {
    let temp = tempfile::tempdir().unwrap();
    let policy = edit_policy(temp.path(), true);
    let cancel = AtomicBool::new(false);
    let error = apply_patch(
        &policy,
        &cancel,
        "*** Begin Patch\n*** Add File: same.txt\n+one\n*** Add File: same.txt\n+two\n*** End Patch",
    )
    .unwrap_err();
    assert!(matches!(error, ToolError::InvalidArgs(_)));
    assert!(error.to_string().contains("multiple operations target"));
    assert!(!temp.path().join("same.txt").exists());
}

#[test]
fn apply_patch_validates_every_hunk_before_writing() {
    let temp = tempfile::tempdir().unwrap();
    let policy = edit_policy(temp.path(), true);
    let cancel = AtomicBool::new(false);
    let error = apply_patch(
        &policy,
        &cancel,
        "*** Begin Patch\n*** Add File: created.txt\n+hello\n*** Update File: missing.txt\n@@\n-old\n+new\n*** End Patch",
    )
    .unwrap_err();
    assert!(matches!(error, ToolError::Io(_)));
    assert!(!temp.path().join("created.txt").exists());

    std::fs::create_dir(temp.path().join("directory")).unwrap();
    let error = apply_patch(
        &policy,
        &cancel,
        "*** Begin Patch\n*** Delete File: directory\n*** End Patch",
    )
    .unwrap_err();
    assert!(matches!(error, ToolError::Io(_)));
    assert!(temp.path().join("directory").is_dir());
}

#[test]
fn apply_patch_reports_every_policy_resource() {
    let patch = "*** Begin Patch\n*** Add File: .ssh/id_rsa\n+secret\n*** Add File: .aws/credentials\n+secret\n*** Update File: source.txt\n*** Move to: moved.txt\n@@\n-old\n+new\n*** End Patch";
    let requests = ApplyPatchTool
        .policy_requests_for(std::path::Path::new("."), &json!({"patch": patch}))
        .unwrap();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.resource.as_str())
            .collect::<Vec<_>>(),
        vec![".ssh/id_rsa", ".aws/credentials", "source.txt", "moved.txt"]
    );
    assert!(
        requests
            .iter()
            .all(|request| request.action == Action::Edit)
    );
}

#[test]
fn apply_patch_rejects_escape_before_writing() {
    let temp = tempfile::tempdir().unwrap();
    let policy = edit_policy(temp.path(), true);
    let cancel = AtomicBool::new(false);

    let error = apply_patch(
        &policy,
        &cancel,
        "*** Begin Patch\n*** Add File: allowed.txt\n+ok\n*** Add File: ../outside.txt\n+no\n*** End Patch",
    )
    .unwrap_err();
    assert!(matches!(error, ToolError::Policy(_)));
    assert!(!temp.path().join("allowed.txt").exists());
}

#[test]
fn apply_patch_validates_required_format() {
    for patch in [
        "*** Begin Patch\n*** End Patch",
        "*** Begin Patch\n*** Frobnicate File: foo\n*** End Patch",
        "*** Begin Patch\n*** Update File: foo.txt\n*** End Patch",
        "*** Begin Patch\n*** Add File: \n+x\n*** End Patch",
        "*** Begin Patch\n*** Update File: foo.txt\n@@\n-old\n+new\nnot-prefixed\n*** End Patch",
    ] {
        let error = ApplyPatchTool
            .validate(&json!({"patch": patch}))
            .unwrap_err();
        assert!(
            matches!(error, ToolError::InvalidArgs(_)),
            "{patch}: {error}"
        );
    }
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
        turn_id: "turn-1",
        call_id: "call-1",
        session_id: "session-1",
        prompt_cache_key: None,
        input: None,
        permissions: None,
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

struct DeferredIssueTool;

impl Tool for DeferredIssueTool {
    fn name(&self) -> &str {
        "github_issue_search"
    }

    fn description(&self) -> &str {
        "Search GitHub issues and pull requests."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"query": {"type": "string"}},
            "required": ["query"]
        })
    }

    fn defer_loading(&self) -> bool {
        true
    }

    fn policy_request(&self, _args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Read,
            resource: ".".to_owned(),
        })
    }

    fn execute(&self, _context: &ToolContext<'_>, _args: &Value) -> Result<ToolOutcome, ToolError> {
        Ok(ToolOutcome::ok("issue search ok", "[]"))
    }
}

#[test]
fn deferred_tool_definitions_require_activation_and_search_ranks_matches() {
    let registry = Arc::new(ToolRegistry::empty());
    registry.register(Arc::new(ReadFileTool));
    registry.register(Arc::new(DeferredIssueTool));
    let activated = HashSet::new();

    let eager = registry.definitions_for(&activated);
    assert!(eager.iter().any(|tool| tool.name == "read_file"));
    assert!(!eager.iter().any(|tool| tool.name == "github_issue_search"));
    assert!(registry.has_deferred());
    assert!(registry.is_deferred("github_issue_search"));
    assert!(!registry.is_deferred("read_file"));

    let found = registry.search_deferred("GitHub issue", 8);
    assert_eq!(found.total, 1);
    assert_eq!(found.tools[0].name, "github_issue_search");
    assert!(
        registry
            .search_deferred("unrelated capability", 8)
            .tools
            .is_empty()
    );
}

#[test]
fn tool_search_activates_deferred_tools_and_returns_schemas() {
    let temp = tempfile::tempdir().unwrap();
    let policy = PolicyEngine::new(temp.path(), PolicyConfig::default()).unwrap();
    let cancel = AtomicBool::new(false);
    let context = context(&policy, &cancel);
    let registry = Arc::new(ToolRegistry::empty());
    registry.register(Arc::new(DeferredIssueTool));
    let activated = Arc::new(std::sync::Mutex::new(HashSet::new()));
    let search = ToolSearchTool::new(registry.clone(), activated.clone());

    assert!(search.validate(&json!({"query": ""})).is_err());
    let outcome = search
        .execute(&context, &json!({"query": "github issue"}))
        .unwrap();
    assert!(outcome.success);
    assert!(outcome.summary.contains("1"));
    assert!(outcome.output.contains("github_issue_search"));
    assert!(outcome.output.contains("\"type\": \"object\""));
    let active = activated.lock().unwrap().clone();
    assert!(active.contains("github_issue_search"));
    assert_eq!(registry.definitions_for(&active).len(), 1);
}
