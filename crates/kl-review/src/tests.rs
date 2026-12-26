use super::*;

fn prompt_context() -> ReviewContext {
    ReviewContext {
        workspace: PathBuf::from("/tmp/workspace"),
        base: None,
        diff: "- old\n+new".to_owned(),
        changed_files: vec![ChangedFile {
            path: "src/lib.rs".to_owned(),
            added: Vec::new(),
            full_text: "fn full_file() {}".to_owned(),
        }],
    }
}

#[test]
fn prompt_appends_instructions_and_can_use_full_files() {
    let context = prompt_context();
    let diff_prompt = model_prompt(&context, ReviewMode::Standard, Some("check unsafe"), false);
    assert!(diff_prompt.contains("+new"));
    assert!(diff_prompt.contains("Additional review instructions:\ncheck unsafe"));
    assert!(!diff_prompt.contains("fn full_file()"));

    let full_prompt = model_prompt(&context, ReviewMode::Strict, None, true);
    assert!(full_prompt.contains("--- src/lib.rs ---"));
    assert!(full_prompt.contains("fn full_file() {}"));
    assert!(!full_prompt.contains("+new"));
}

#[test]
fn parses_structured_model_findings() {
    let findings = parse_model_findings(
            r#"[{"rule":"auth-bypass","file":"src/auth.rs","line":12,"severity":"high","confidence":0.9,"evidence":"admin check","recommendation":"fix"}]"#,
        )
        .unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].severity, Severity::High);
    assert_eq!(findings[0].source, "llm");
}

#[test]
fn strict_keeps_low_confidence_and_quick_filters_it() {
    let item = finding(
        "low",
        "rules",
        "src/a.rs",
        1,
        Severity::Low,
        0.2,
        "evidence",
        "fix",
    );
    assert!(
        finalize(ReviewMode::Quick, 1, vec![item.clone()])
            .findings
            .is_empty()
    );
    let strict = finalize(ReviewMode::Strict, 1, vec![item]);
    assert_eq!(strict.findings.len(), 1);
    assert!(strict.findings[0].low_confidence);
}

#[test]
fn unified_diff_includes_context_and_untracked_files() {
    let temp = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(temp.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "test"]);
    std::fs::write(
        temp.path().join("tracked.txt"),
        "line1\nline2\nline3\nline4\nline5\n",
    )
    .unwrap();
    git(&["add", "tracked.txt"]);
    git(&["commit", "-qm", "initial"]);
    std::fs::write(
        temp.path().join("tracked.txt"),
        "line1\nline2\nline3\nchanged\nline5\n",
    )
    .unwrap();
    std::fs::write(temp.path().join("new.txt"), "untracked\n").unwrap();

    let diff = collect_unified_diff(temp.path(), None).unwrap();
    assert!(diff.contains("-line4"), "{diff}");
    assert!(diff.contains("+changed"), "{diff}");
    assert!(diff.contains(" line3"), "{diff}");
    assert!(
        diff.contains("--- /dev/null\n+++ b/new.txt\n+untracked"),
        "{diff}"
    );
}
