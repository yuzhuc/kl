//! Policy engine: workspace containment, sensitive-path handling, dangerous
//! command denial and approval requirements.
//!
//! `allow` is the only effect that executes without asking. `ask` must be
//! resolved by the client; `deny` is never overridable at runtime.

mod execpolicy;

pub use execpolicy::{
    ExecPolicy, ExecPolicyCheckResult, ExecPolicyDecision, ExecPolicyPrefixMatch,
    ExecPolicyRuleMatch,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Read,
    Edit,
    Shell,
    GitRead,
    GitWrite,
    Plugin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolAccess {
    Full,
    ReadOnly,
    VerifyOnly,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Shell => "shell",
            Self::GitRead => "git_read",
            Self::GitWrite => "git_write",
            Self::Plugin => "plugin",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Allow,
    Ask,
    Deny,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    pub effect: Effect,
    pub reason: String,
    pub resolved: Option<PathBuf>,
}

impl Evaluation {
    fn allow(reason: impl Into<String>, resolved: Option<PathBuf>) -> Self {
        Self {
            effect: Effect::Allow,
            reason: reason.into(),
            resolved,
        }
    }

    fn ask(reason: impl Into<String>, resolved: Option<PathBuf>) -> Self {
        Self {
            effect: Effect::Ask,
            reason: reason.into(),
            resolved,
        }
    }

    fn deny(reason: impl Into<String>) -> Self {
        Self {
            effect: Effect::Deny,
            reason: reason.into(),
            resolved: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PolicyConfig {
    pub auto_approve_edits: bool,
    pub auto_approve_shell: bool,
    pub auto_approve_plugins: bool,
    /// Hard-denies commands that reach the network when false.
    pub deny_network: bool,
    pub allow_outside_workspace: bool,
    pub allow_sensitive_reads: bool,
    #[serde(default)]
    pub network_allowlist: Vec<String>,
    #[serde(default)]
    pub env_allowlist: Vec<String>,
    /// Codex-compatible `prefix_rule` / `host_executable` policy files.
    #[serde(default)]
    pub execpolicy_rules: Vec<String>,
    /// Resolve absolute command paths to basename rules, subject to declarations.
    #[serde(default)]
    pub resolve_host_executables: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum PolicyError {
    #[error("workspace does not exist: {0}")]
    MissingWorkspace(PathBuf),
    #[error("path could not be resolved: {0}")]
    Resolve(String),
    #[error("execpolicy error: {0}")]
    ExecPolicy(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct PolicyEngine {
    workspace: PathBuf,
    config: PolicyConfig,
    execpolicy: Arc<RwLock<ExecPolicy>>,
    permissions: Arc<RwLock<PermissionOverlay>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermissionOverlay {
    pub read_roots: Vec<PathBuf>,
    pub write_roots: Vec<PathBuf>,
    pub deny_roots: Vec<PathBuf>,
    pub deny_globs: Vec<PermissionGlob>,
    pub allow_network: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionGlob {
    pub pattern: String,
    pub max_depth: Option<usize>,
}

impl PermissionOverlay {
    fn contains_path(&self, root: &Path, candidate: &Path) -> bool {
        is_inside(root, candidate)
    }

    fn read_access(&self, path: &Path) -> bool {
        self.read_roots
            .iter()
            .chain(&self.write_roots)
            .any(|root| self.contains_path(root, path))
    }

    fn write_access(&self, path: &Path) -> bool {
        self.write_roots
            .iter()
            .any(|root| self.contains_path(root, path))
    }

    fn denied(&self, path: &Path) -> bool {
        if self
            .deny_roots
            .iter()
            .any(|root| self.contains_path(root, path))
        {
            return true;
        }
        let candidate = normalize_match_path(path);
        self.deny_globs.iter().any(|glob| {
            globset::GlobBuilder::new(&glob.pattern)
                .literal_separator(true)
                .case_insensitive(cfg!(windows))
                .build()
                .ok()
                .is_some_and(|glob| glob.compile_matcher().is_match(&candidate))
        })
    }

    fn explicit_sensitive_access(&self, path: &Path, write: bool) -> bool {
        let roots: Box<dyn Iterator<Item = &PathBuf> + '_> = if write {
            Box::new(self.write_roots.iter())
        } else {
            Box::new(self.read_roots.iter().chain(&self.write_roots))
        };
        roots
            .into_iter()
            .any(|root| sensitive_component(root).is_some() && self.contains_path(root, path))
    }
}

impl PolicyEngine {
    pub fn new(workspace: impl AsRef<Path>, config: PolicyConfig) -> Result<Self, PolicyError> {
        let requested = workspace.as_ref();
        if !requested.exists() {
            return Err(PolicyError::MissingWorkspace(requested.to_path_buf()));
        }
        let workspace = dunce::canonicalize(requested)?;
        if !workspace.is_dir() {
            return Err(PolicyError::MissingWorkspace(requested.to_path_buf()));
        }
        let execpolicy_paths = config
            .execpolicy_rules
            .iter()
            .map(|raw| {
                let path = PathBuf::from(raw);
                if path.is_absolute() {
                    path
                } else {
                    workspace.join(path)
                }
            })
            .collect::<Vec<_>>();
        let execpolicy = Arc::new(RwLock::new(ExecPolicy::load_files(&execpolicy_paths)?));
        Ok(Self {
            workspace,
            config,
            execpolicy,
            permissions: Arc::new(RwLock::new(PermissionOverlay::default())),
        })
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn config(&self) -> &PolicyConfig {
        &self.config
    }

    pub fn execpolicy(&self) -> ExecPolicy {
        self.execpolicy
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn permission_overlay(&self) -> PermissionOverlay {
        self.permissions
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn apply_permission_overlay(&self, grant: &PermissionOverlay) {
        let mut current = self
            .permissions
            .write()
            .unwrap_or_else(|error| error.into_inner());
        fn extend_unique(target: &mut Vec<PathBuf>, values: &[PathBuf]) {
            let mut seen: BTreeSet<PathBuf> = target.iter().cloned().collect();
            for value in values {
                if seen.insert(value.clone()) {
                    target.push(value.clone());
                }
            }
        }
        extend_unique(&mut current.read_roots, &grant.read_roots);
        extend_unique(&mut current.write_roots, &grant.write_roots);
        extend_unique(&mut current.deny_roots, &grant.deny_roots);
        for glob in &grant.deny_globs {
            if !current.deny_globs.contains(glob) {
                current.deny_globs.push(glob.clone());
            }
        }
        current.allow_network |= grant.allow_network;
    }

    pub fn proposed_allow_prefix(&self, action: Action, resource: &str) -> Option<Vec<String>> {
        if action != Action::Shell || self.evaluate_shell(resource).effect != Effect::Ask {
            return None;
        }
        self.execpolicy
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .suggest_allow_prefix(resource, self.config.resolve_host_executables)
    }

    pub fn add_allow_prefix(&self, prefix: &[String]) -> Result<(), PolicyError> {
        self.execpolicy
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .add_allow_prefix(prefix)
    }

    pub fn append_allow_prefix(path: &Path, prefix: &[String]) -> Result<(), PolicyError> {
        ExecPolicy::append_allow_prefix(path, prefix)
    }

    /// Evaluate an action. Path actions resolve the resource to an absolute,
    /// symlink-aware path before checking containment.
    pub fn evaluate(&self, action: Action, resource: &str) -> Evaluation {
        match action {
            Action::Read | Action::Edit => self.evaluate_path(action, resource),
            Action::Shell => self.evaluate_shell(resource),
            Action::GitRead | Action::GitWrite => self.evaluate_git(resource),
            Action::Plugin => self.evaluate_plugin(resource),
        }
    }

    pub fn evaluate_with_access(
        &self,
        access: ToolAccess,
        action: Action,
        resource: &str,
    ) -> Evaluation {
        match access {
            ToolAccess::Full => self.evaluate(action, resource),
            ToolAccess::ReadOnly => self.evaluate_read_only(action, resource),
            ToolAccess::VerifyOnly => self.evaluate_verification(action, resource),
        }
    }

    pub fn evaluate_read_only(&self, action: Action, resource: &str) -> Evaluation {
        match action {
            Action::Read => self.evaluate(action, resource),
            Action::GitRead => self.limited_git_read(resource, "review-only stage"),
            Action::Edit => Evaluation::deny("review-only stage: edits are not allowed"),
            Action::Shell => Evaluation::deny("review-only stage: shell is not allowed"),
            Action::GitWrite => Evaluation::deny("review-only stage: git writes are not allowed"),
            Action::Plugin => Evaluation::deny("review-only stage: plugins are not allowed"),
        }
    }

    pub fn evaluate_verification(&self, action: Action, resource: &str) -> Evaluation {
        match action {
            Action::Read => self.evaluate(action, resource),
            Action::GitRead => self.limited_git_read(resource, "verification stage"),
            Action::Shell => self.evaluate_verification_shell(resource),
            Action::Edit => Evaluation::deny("verification stage: edits are not allowed"),
            Action::GitWrite => Evaluation::deny("verification stage: git writes are not allowed"),
            Action::Plugin => Evaluation::deny("verification stage: plugins are not allowed"),
        }
    }

    fn limited_git_read(&self, resource: &str, label: &str) -> Evaluation {
        let evaluation = self.evaluate(Action::GitRead, resource);
        if evaluation.effect == Effect::Allow {
            evaluation
        } else {
            Evaluation::deny(format!(
                "{label}: only read-only git commands are allowed ({})",
                evaluation.reason
            ))
        }
    }

    fn evaluate_verification_shell(&self, command: &str) -> Evaluation {
        let command = command.trim();
        if command.is_empty() {
            return Evaluation::deny("empty command");
        }
        if let Some((needle, reason)) = dangerous_command(command) {
            return Evaluation::deny(format!("dangerous command denied ({reason}): {needle}"));
        }
        if let Some(denial) = self.network_denial(command) {
            return denial;
        }
        if !self.config.network_allowlist.is_empty() {
            for host in extract_hosts(command) {
                if !host_allowed(&self.config.network_allowlist, &host) {
                    return Evaluation::deny(format!("network host is not allowlisted: {host}"));
                }
            }
        }
        let execpolicy = self
            .execpolicy
            .read()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(matched) =
            execpolicy.evaluate_simple_shell(command, self.config.resolve_host_executables)
        {
            let prefix = matched.matched_prefix.join(" ");
            let reason = matched.justification.map_or_else(
                || format!("execpolicy {}: {prefix}", matched.decision.as_str()),
                |justification| {
                    format!(
                        "execpolicy {} ({prefix}): {justification}",
                        matched.decision.as_str()
                    )
                },
            );
            match matched.decision.effect() {
                Effect::Allow => {}
                Effect::Ask => {
                    return Evaluation::deny(format!(
                        "verification stage requires approval to run this command ({reason})"
                    ));
                }
                Effect::Deny => return Evaluation::deny(reason),
            }
        }
        if is_verification_command(command) {
            Evaluation::allow("verification command allowed", None)
        } else {
            Evaluation::deny(
                "verification stage allows only test/build/lint and read-only git commands",
            )
        }
    }

    pub fn evaluate_path(&self, action: Action, raw: &str) -> Evaluation {
        let resolved = match self.resolve(raw) {
            Ok(path) => path,
            Err(error) => return Evaluation::deny(error.to_string()),
        };
        let permissions = self.permission_overlay();
        if permissions.denied(&resolved) {
            return Evaluation::deny(format!(
                "path denied by user permission rule: {}",
                resolved.display()
            ));
        }

        let inside = is_inside(&self.workspace, &resolved);
        if let Some(sensitive) = sensitive_component(&resolved) {
            if action == Action::Read && self.config.allow_sensitive_reads {
                return Evaluation::allow(
                    format!("sensitive path allowed by config ({sensitive})"),
                    Some(resolved),
                );
            }
            if !permissions.explicit_sensitive_access(&resolved, action == Action::Edit) {
                return Evaluation::ask(
                    format!("sensitive path requires approval ({sensitive})"),
                    Some(resolved),
                );
            }
        }

        if action == Action::Read && permissions.read_access(&resolved) {
            return Evaluation::allow("read granted by user permission", Some(resolved));
        }
        if action == Action::Edit && permissions.write_access(&resolved) {
            return Evaluation::allow("write granted by user permission", Some(resolved));
        }
        if !inside && !self.config.allow_outside_workspace {
            return Evaluation::deny(format!(
                "path is outside the workspace: {}",
                resolved.display()
            ));
        }

        match action {
            Action::Read => Evaluation::allow("read inside workspace", Some(resolved)),
            Action::Edit if self.config.auto_approve_edits => {
                Evaluation::allow("edit auto-approved by config", Some(resolved))
            }
            Action::Edit => Evaluation::ask("edits require approval", Some(resolved)),
            _ => Evaluation::deny("not a path action"),
        }
    }

    pub fn evaluate_shell(&self, command: &str) -> Evaluation {
        let command = command.trim();
        if command.is_empty() {
            return Evaluation::deny("empty command");
        }
        if let Some((needle, reason)) = dangerous_command(command) {
            return Evaluation::deny(format!("dangerous command denied ({reason}): {needle}"));
        }
        if let Some(denial) = self.network_denial(command) {
            return denial;
        }
        if !self.config.network_allowlist.is_empty() {
            for host in extract_hosts(command) {
                if !host_allowed(&self.config.network_allowlist, &host) {
                    return Evaluation::deny(format!("network host is not allowlisted: {host}"));
                }
            }
        }
        let execpolicy = self
            .execpolicy
            .read()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(matched) =
            execpolicy.evaluate_simple_shell(command, self.config.resolve_host_executables)
        {
            let prefix = matched.matched_prefix.join(" ");
            let reason = matched.justification.map_or_else(
                || format!("execpolicy {}: {prefix}", matched.decision.as_str()),
                |justification| {
                    format!(
                        "execpolicy {} ({prefix}): {justification}",
                        matched.decision.as_str()
                    )
                },
            );
            return match matched.decision.effect() {
                Effect::Allow => Evaluation::allow(reason, None),
                Effect::Ask => Evaluation::ask(reason, None),
                Effect::Deny => Evaluation::deny(reason),
            };
        }
        if self.config.auto_approve_shell {
            Evaluation::allow("shell auto-approved by config", None)
        } else {
            Evaluation::ask("shell commands require approval", None)
        }
    }

    /// Best-effort network enforcement for shell commands: URLs, git remotes
    /// and common transfer tools. Commands that tunnel traffic through another
    /// program cannot be detected here; the sandbox remains the backstop.
    fn network_denial(&self, command: &str) -> Option<Evaluation> {
        if !self.config.deny_network || self.permission_overlay().allow_network {
            return None;
        }
        let lowered = command.to_lowercase();
        let transfer = lowered.split_whitespace().any(|token| {
            matches!(
                token.trim_matches(|c: char| !c.is_ascii_alphanumeric()),
                "curl" | "wget" | "ssh" | "scp" | "sftp" | "nc" | "ncat" | "telnet" | "ping"
            )
        });
        if transfer
            || lowered.contains("://")
            || lowered.contains("git@")
            || !extract_hosts(command).is_empty()
            || lowered.strip_prefix("git ").is_some_and(|rest| {
                matches!(
                    rest.split_whitespace().next(),
                    Some("clone" | "fetch" | "pull" | "push" | "ls-remote")
                )
            })
        {
            return Some(Evaluation::deny("network access is disabled"));
        }
        None
    }

    pub fn evaluate_plugin(&self, resource: &str) -> Evaluation {
        if self.config.auto_approve_plugins {
            Evaluation::allow("plugin call auto-approved by config", None)
        } else {
            Evaluation::ask(format!("plugin tool requires approval: {resource}"), None)
        }
    }

    pub fn evaluate_git(&self, args: &str) -> Evaluation {
        let tokens: Vec<&str> = args.split_whitespace().collect();
        let Some(subcommand) = tokens.first().copied() else {
            return Evaluation::deny("empty git command");
        };

        if let Some((needle, reason)) = dangerous_command(args) {
            return Evaluation::deny(format!("dangerous git command denied ({reason}): {needle}"));
        }

        if subcommand == "push"
            && tokens.iter().any(|token| {
                *token == "--force" || *token == "-f" || token.starts_with("--force-with-lease")
            })
        {
            return Evaluation::deny("force push denied");
        }

        if subcommand == "reset" && tokens.contains(&"--hard") {
            return Evaluation::deny("hard reset denied");
        }

        if is_git_read_only(subcommand, &tokens[1..]) {
            Evaluation::allow("read-only git command", None)
        } else {
            Evaluation::ask("mutating git command requires approval", None)
        }
    }

    /// Resolve a path relative to the workspace. Nonexistent files are
    /// supported by canonicalizing the nearest existing ancestor, then
    /// re-appending the remaining components.
    pub fn resolve(&self, raw: &str) -> Result<PathBuf, PolicyError> {
        resolve_workspace_path(&self.workspace, raw)
    }
}

pub fn resolve_workspace_path(workspace: &Path, raw: &str) -> Result<PathBuf, PolicyError> {
    if raw.trim().is_empty() {
        return Err(PolicyError::Resolve("empty path".to_owned()));
    }
    let requested = Path::new(raw);
    let candidate = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        workspace.join(requested)
    };
    let normalized = normalize_components(&candidate);

    let mut existing = normalized.clone();
    let mut tail = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            return Err(PolicyError::Resolve(format!(
                "cannot resolve path: {}",
                normalized.display()
            )));
        };
        tail.push(name.to_os_string());
        if !existing.pop() {
            return Err(PolicyError::Resolve(format!(
                "cannot resolve path: {}",
                normalized.display()
            )));
        }
    }

    let mut resolved = dunce::canonicalize(&existing)?;
    for component in tail.iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

fn is_inside(root: &Path, candidate: &Path) -> bool {
    #[cfg(windows)]
    {
        let root = normalize_for_compare(root);
        let candidate = normalize_for_compare(candidate);
        candidate == root || candidate.starts_with(&(root + "/"))
    }
    #[cfg(not(windows))]
    {
        candidate.starts_with(root)
    }
}

#[cfg(windows)]
fn normalize_for_compare(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn normalize_components(path: &Path) -> PathBuf {
    let mut output = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                output.pop();
            }
            other => output.push(other.as_os_str()),
        }
    }
    output
}

fn normalize_match_path(path: &Path) -> String {
    let value = path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned();
    if cfg!(windows) {
        value.to_lowercase()
    } else {
        value
    }
}

fn sensitive_component(path: &Path) -> Option<String> {
    for component in path.components() {
        let name = component.as_os_str().to_string_lossy().to_lowercase();
        let sensitive = name == ".ssh"
            || name == ".aws"
            || name == ".gnupg"
            || name == ".git"
            || name.starts_with(".env")
            || name == "id_rsa"
            || name == "id_ed25519"
            || name == "credentials"
            || name == "credentials.json"
            || name == ".npmrc"
            || name == ".pypirc";
        if sensitive {
            return Some(name);
        }
    }
    None
}

fn dangerous_command(command: &str) -> Option<(&'static str, &'static str)> {
    let lowered = command.to_lowercase();
    let compact = lowered.split_whitespace().collect::<Vec<_>>().join(" ");
    let rules: &[(&str, &str)] = &[
        ("rm -rf /", "recursive delete of filesystem root"),
        ("rm -fr /", "recursive delete of filesystem root"),
        ("rm -rf ~", "recursive delete of home"),
        ("rm -fr ~", "recursive delete of home"),
        ("rm -rf $home", "recursive delete of home"),
        ("mkfs", "filesystem formatting"),
        ("shutdown", "system shutdown"),
        ("reboot", "system reboot"),
        ("diskpart", "disk partitioning"),
        ("bcdedit", "boot configuration edit"),
        ("format c:", "drive formatting"),
        ("del /f /s /q c:\\", "recursive delete of drive root"),
        ("rd /s /q c:\\", "recursive delete of drive root"),
        (
            "remove-item -recurse -force c:\\",
            "recursive delete of drive root",
        ),
        ("git push --force", "force push"),
        ("git push -f", "force push"),
        ("invoke-expression", "dynamic code execution"),
        ("-encodedcommand", "encoded PowerShell execution"),
        ("powershell -enc", "encoded PowerShell execution"),
        (":(){ :|:& };:", "fork bomb"),
        ("dd if=", "raw disk write"),
    ];
    for (needle, reason) in rules {
        if compact.contains(needle) {
            return Some((needle, reason));
        }
    }

    if let Ok(regex) = Regex::new(r"\|\s*(sudo\s+)?(sh|bash|zsh)\b") {
        if regex.is_match(&compact) {
            return Some(("pipe to shell", "download-and-execute pattern"));
        }
    }
    None
}

fn is_verification_command(command: &str) -> bool {
    let command = command.trim().to_ascii_lowercase();
    if command.is_empty()
        || command.contains(['>', '<', '|', ';', '&', '`'])
        || command.contains("$(")
        || command.contains('\n')
        || command.contains('\r')
    {
        return false;
    }
    if command.starts_with("git ")
        && (command.contains("--output")
            || command
                .split_whitespace()
                .any(|arg| arg == "-o" || arg.starts_with("-o"))
            || command.contains("--ext-diff")
            || command.contains("--textconv"))
    {
        return false;
    }
    let allowed = [
        "cargo test",
        "cargo check",
        "cargo clippy",
        "cargo build",
        "cargo fmt --all -- --check",
        "dotnet test",
        "dotnet build",
        "git diff",
        "git status",
        "git log",
        "git show",
        "git grep",
        "git rev-parse",
        "git ls-files",
    ];
    allowed
        .iter()
        .any(|prefix| command == *prefix || command.starts_with(&format!("{prefix} ")))
}

pub fn is_read_only_git(args: &str) -> bool {
    let tokens: Vec<&str> = args.split_whitespace().collect();
    tokens
        .first()
        .is_some_and(|subcommand| is_git_read_only(subcommand, &tokens[1..]))
}

fn extract_hosts(command: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    for token in command.split_whitespace() {
        let token = token.trim_matches(|character: char| {
            matches!(character, '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';')
        });
        let host = if let Some(rest) = token
            .strip_prefix("https://")
            .or_else(|| token.strip_prefix("http://"))
            .or_else(|| token.strip_prefix("ssh://"))
        {
            let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
            let authority = authority.rsplit('@').next().unwrap_or(authority);
            authority.split(':').next().unwrap_or_default()
        } else if let Some(rest) = token.strip_prefix("git@") {
            rest.split(':').next().unwrap_or_default()
        } else {
            ""
        };
        if !host.is_empty() {
            hosts.push(host.to_lowercase());
        }
    }
    hosts.sort();
    hosts.dedup();
    hosts
}

/// Matches a lowercased host against exact, `*.suffix` or `.suffix` entries.
pub fn host_allowed(allowed: &[String], host: &str) -> bool {
    allowed.iter().any(|entry| {
        let entry = entry.trim().to_lowercase();
        if let Some(suffix) = entry.strip_prefix("*.") {
            host == suffix || host.ends_with(&format!(".{suffix}"))
        } else if let Some(suffix) = entry.strip_prefix('.') {
            host == suffix || host.ends_with(&format!(".{suffix}"))
        } else {
            host == entry
        }
    })
}

fn is_git_read_only(subcommand: &str, args: &[&str]) -> bool {
    if args.iter().any(|arg| !is_safe_git_read_arg(arg)) {
        return false;
    }
    if args.iter().any(|arg| {
        *arg == "--output"
            || arg.starts_with("--output=")
            || *arg == "-o"
            || arg.starts_with("-o")
            || *arg == "--ext-diff"
            || *arg == "--textconv"
    }) {
        return false;
    }
    match subcommand {
        "status" | "diff" | "log" | "show" | "rev-parse" | "ls-files" | "blame" | "describe"
        | "shortlog" | "grep" | "help" | "version" => true,
        "branch" => args.iter().all(|arg| {
            matches!(
                *arg,
                "-a" | "-r"
                    | "-v"
                    | "--all"
                    | "--remotes"
                    | "--verbose"
                    | "--list"
                    | "--show-current"
            )
        }),
        "remote" => args.is_empty() || args.iter().all(|arg| *arg == "-v" || *arg == "--verbose"),
        "tag" => args.is_empty() || args.iter().all(|arg| *arg == "-l" || *arg == "--list"),
        "stash" => args.first().is_some_and(|arg| *arg == "list"),
        _ => false,
    }
}

fn is_safe_git_read_arg(arg: &str) -> bool {
    let option = arg.split('=').next().unwrap_or(arg);
    if option == "-C"
        || option.starts_with("--git-dir")
        || option.starts_with("--work-tree")
        || option.starts_with("--namespace")
        || option.starts_with("--super-prefix")
        || option.starts_with("--no-index")
    {
        return false;
    }
    let bytes = arg.as_bytes();
    let drive_absolute = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    !drive_absolute
        && !Path::new(arg).is_absolute()
        && !arg.starts_with('/')
        && !arg.starts_with('\\')
        && !arg.split(['/', '\\']).any(|part| part == "..")
}

#[cfg(test)]
mod tests;
