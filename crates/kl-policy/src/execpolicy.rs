//! Codex-compatible prefix execution policies.
//!
//! Rules use the Starlark subset documented by Codex: `prefix_rule(...)` and
//! `host_executable(...)` calls with string, boolean and list arguments.

use crate::{Effect, PolicyError};
use caseless::Caseless;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ExecPolicyDecision {
    #[serde(rename = "allow")]
    Allow,
    #[serde(rename = "prompt")]
    Prompt,
    #[serde(rename = "prompt-user")]
    PromptUser,
    #[serde(rename = "forbidden")]
    Forbidden,
}

impl ExecPolicyDecision {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "allow" => Some(Self::Allow),
            "prompt" => Some(Self::Prompt),
            "prompt-user" | "prompt_user" => Some(Self::PromptUser),
            "forbidden" | "forbid" => Some(Self::Forbidden),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Prompt => "prompt",
            Self::PromptUser => "prompt-user",
            Self::Forbidden => "forbidden",
        }
    }

    pub fn effect(self) -> Effect {
        match self {
            Self::Allow => Effect::Allow,
            Self::Prompt | Self::PromptUser => Effect::Ask,
            Self::Forbidden => Effect::Deny,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecPolicyPrefixMatch {
    pub matched_prefix: Vec<String>,
    pub decision: ExecPolicyDecision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_program: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub justification: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecPolicyRuleMatch {
    #[serde(rename = "prefixRuleMatch")]
    pub prefix_rule_match: ExecPolicyPrefixMatch,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecPolicyCheckResult {
    pub matched_rules: Vec<ExecPolicyRuleMatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<ExecPolicyDecision>,
}

#[derive(Debug, Clone)]
struct PrefixRule {
    pattern: Vec<Vec<String>>,
    decision: ExecPolicyDecision,
    justification: Option<String>,
    canonical_matching: bool,
}

impl PrefixRule {
    fn tokens_equal(&self, left: &str, right: &str) -> bool {
        if self.canonical_matching {
            canonical_key(left) == canonical_key(right)
        } else {
            left == right
        }
    }

    fn matches_exact(&self, command: &[String]) -> Option<Vec<String>> {
        if command.len() < self.pattern.len() {
            return None;
        }
        for (alternatives, token) in self.pattern.iter().zip(command) {
            if !alternatives
                .iter()
                .any(|expected| self.tokens_equal(expected, token))
            {
                return None;
            }
        }
        Some(command[..self.pattern.len()].to_vec())
    }

    fn matches_host(
        &self,
        command: &[String],
        basename: &str,
        resolved_program: &Path,
        host_executables: &BTreeMap<String, Vec<PathBuf>>,
    ) -> Option<ExecPolicyPrefixMatch> {
        if command.is_empty() || command.len() < self.pattern.len() {
            return None;
        }
        let matched_first = self.pattern.first()?.iter().any(|alternative| {
            if !self.tokens_equal(alternative, basename) {
                return false;
            }
            host_executables
                .get(&executable_lookup_key(alternative))
                .is_none_or(|paths| paths.iter().any(|path| path.as_path() == resolved_program))
        });
        if !matched_first {
            return None;
        }
        for (alternatives, token) in self.pattern.iter().skip(1).zip(command.iter().skip(1)) {
            if !alternatives
                .iter()
                .any(|expected| self.tokens_equal(expected, token))
            {
                return None;
            }
        }
        let mut matched_prefix = vec![basename.to_owned()];
        matched_prefix.extend(command.iter().skip(1).take(self.pattern.len() - 1).cloned());
        Some(ExecPolicyPrefixMatch {
            matched_prefix,
            decision: self.decision,
            resolved_program: Some(resolved_program.to_path_buf()),
            justification: self.justification.clone(),
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExecPolicy {
    rules: Vec<PrefixRule>,
    host_executables: BTreeMap<String, Vec<PathBuf>>,
}

impl ExecPolicy {
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn add_allow_prefix(&mut self, prefix: &[String]) -> Result<(), PolicyError> {
        validate_prefix(prefix)?;
        if self.has_allow_prefix(prefix) {
            return Ok(());
        }
        self.rules.push(PrefixRule {
            pattern: prefix.iter().cloned().map(|token| vec![token]).collect(),
            decision: ExecPolicyDecision::Allow,
            justification: None,
            canonical_matching: false,
        });
        Ok(())
    }

    pub fn suggest_allow_prefix(
        &self,
        command: &str,
        resolve_host_executables: bool,
    ) -> Option<Vec<String>> {
        if has_shell_control(command) {
            return None;
        }
        let tokens = split_shell_words(command)?;
        if tokens.is_empty() || banned_prefix(&tokens[0]) {
            return None;
        }
        if !self.matches(&tokens, resolve_host_executables).is_empty() {
            return None;
        }
        Some(tokens)
    }

    pub fn append_allow_prefix(path: &Path, prefix: &[String]) -> Result<(), PolicyError> {
        static UPDATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = UPDATE_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        validate_prefix(prefix)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                PolicyError::ExecPolicy(format!(
                    "failed to create execpolicy directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let existing = if path.exists() {
            std::fs::read_to_string(path).map_err(|error| {
                PolicyError::ExecPolicy(format!(
                    "failed to read policy at {}: {error}",
                    path.display()
                ))
            })?
        } else {
            String::new()
        };
        let rule = format!(
            "prefix_rule(pattern = [{}], decision = \"allow\")",
            prefix
                .iter()
                .map(|token| starlark_string(token))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if existing.lines().any(|line| line.trim() == rule) {
            return Ok(());
        }
        let mut append = String::new();
        if !existing.is_empty() && !existing.ends_with('\n') {
            append.push('\n');
        }
        append.push_str(&rule);
        append.push('\n');
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|error| {
                PolicyError::ExecPolicy(format!(
                    "failed to open policy at {}: {error}",
                    path.display()
                ))
            })?;
        file.write_all(append.as_bytes()).map_err(|error| {
            PolicyError::ExecPolicy(format!(
                "failed to append policy at {}: {error}",
                path.display()
            ))
        })
    }

    fn has_allow_prefix(&self, prefix: &[String]) -> bool {
        self.rules.iter().any(|rule| {
            rule.decision == ExecPolicyDecision::Allow
                && rule.pattern.len() == prefix.len()
                && rule
                    .pattern
                    .iter()
                    .zip(prefix)
                    .all(|(alternatives, token)| {
                        alternatives.len() == 1 && alternatives[0] == *token
                    })
        })
    }

    pub fn load_files(paths: &[PathBuf]) -> Result<Self, PolicyError> {
        let mut sources = Vec::with_capacity(paths.len());
        for path in paths {
            let source = std::fs::read_to_string(path).map_err(|error| {
                PolicyError::ExecPolicy(format!(
                    "failed to read policy at {}: {error}",
                    path.display()
                ))
            })?;
            sources.push((path.display().to_string(), source));
        }
        let borrowed = sources
            .iter()
            .map(|(path, source)| (path.as_str(), source.as_str()))
            .collect::<Vec<_>>();
        Self::parse_sources(&borrowed)
    }

    pub fn parse_sources(sources: &[(&str, &str)]) -> Result<Self, PolicyError> {
        let mut builder = ExecPolicyBuilder::default();
        for (path, source) in sources {
            builder.parse_source(path, source)?;
        }
        builder.build()
    }

    pub fn check(
        &self,
        command: &[String],
        resolve_host_executables: bool,
    ) -> ExecPolicyCheckResult {
        let matched_rules = self
            .matches(command, resolve_host_executables)
            .into_iter()
            .map(|prefix_rule_match| ExecPolicyRuleMatch { prefix_rule_match })
            .collect::<Vec<_>>();
        let decision = matched_rules
            .iter()
            .map(|matched| matched.prefix_rule_match.decision)
            .max();
        ExecPolicyCheckResult {
            matched_rules,
            decision,
        }
    }

    pub(crate) fn evaluate_simple_shell(
        &self,
        command: &str,
        resolve_host_executables: bool,
    ) -> Option<ExecPolicyPrefixMatch> {
        if self.is_empty() || has_shell_control(command) {
            return None;
        }
        let words = split_shell_words(command)?;
        if words.is_empty() {
            return None;
        }
        self.matches(&words, resolve_host_executables)
            .into_iter()
            .max_by_key(|matched| matched.decision)
    }

    fn matches(
        &self,
        command: &[String],
        resolve_host_executables: bool,
    ) -> Vec<ExecPolicyPrefixMatch> {
        let exact = self
            .rules
            .iter()
            .filter_map(|rule| {
                rule.matches_exact(command)
                    .map(|matched_prefix| ExecPolicyPrefixMatch {
                        matched_prefix,
                        decision: rule.decision,
                        resolved_program: None,
                        justification: rule.justification.clone(),
                    })
            })
            .collect::<Vec<_>>();
        if !exact.is_empty() || !resolve_host_executables || command.is_empty() {
            return exact;
        }
        let program = Path::new(&command[0]);
        if !program.is_absolute() {
            return Vec::new();
        }
        let Some(basename) = program.file_name().and_then(|name| name.to_str()) else {
            return Vec::new();
        };
        let basename = executable_lookup_key(basename);
        if self
            .host_executables
            .get(&basename)
            .is_some_and(|paths| !paths.iter().any(|path| path.as_path() == program))
        {
            return Vec::new();
        }
        self.rules
            .iter()
            .filter_map(|rule| {
                rule.matches_host(command, &basename, program, &self.host_executables)
            })
            .collect()
    }
}

#[derive(Debug, Default)]
struct ExecPolicyBuilder {
    policy: ExecPolicy,
    examples: Vec<PendingExamples>,
}

impl ExecPolicyBuilder {
    fn parse_source(&mut self, path: &str, source: &str) -> Result<(), PolicyError> {
        let calls = Parser::new(lex(source).map_err(|error| policy_error(path, error))?)
            .parse_calls()
            .map_err(|error| policy_error(path, error))?;
        for call in calls {
            match call.name.as_str() {
                "prefix_rule" => self.add_prefix_rule(path, call)?,
                "host_executable" => self.add_host_executable(path, call)?,
                other => {
                    return Err(policy_error(
                        path,
                        format!("unsupported execpolicy call `{other}`"),
                    ));
                }
            }
        }
        Ok(())
    }

    fn add_prefix_rule(&mut self, path: &str, call: Call) -> Result<(), PolicyError> {
        let mut pattern = None;
        let mut decision = ExecPolicyDecision::Allow;
        let mut justification = None;
        let mut canonical_matching = false;
        let mut matches = Vec::new();
        let mut not_matches = Vec::new();
        for (key, value) in call.args {
            match key.as_str() {
                "pattern" => pattern = Some(parse_pattern(path, value)?),
                "decision" => {
                    let raw = expect_string(path, "decision", value)?;
                    decision = ExecPolicyDecision::parse(&raw)
                        .ok_or_else(|| policy_error(path, format!("invalid decision `{raw}`")))?;
                }
                "justification" => {
                    justification = Some(expect_string(path, "justification", value)?)
                }
                "canonical_matching" => {
                    canonical_matching = expect_bool(path, "canonical_matching", value)?
                }
                "match" => matches = parse_examples(path, "match", value)?,
                "not_match" => not_matches = parse_examples(path, "not_match", value)?,
                other => {
                    return Err(policy_error(
                        path,
                        format!("unknown prefix_rule argument `{other}`"),
                    ));
                }
            }
        }
        let pattern = pattern.ok_or_else(|| policy_error(path, "prefix_rule requires pattern"))?;
        self.policy.rules.push(PrefixRule {
            pattern,
            decision,
            justification,
            canonical_matching,
        });
        if !matches.is_empty() || !not_matches.is_empty() {
            self.examples.push(PendingExamples {
                path: path.to_owned(),
                matches,
                not_matches,
            });
        }
        Ok(())
    }

    fn add_host_executable(&mut self, path: &str, call: Call) -> Result<(), PolicyError> {
        let mut name = None;
        let mut paths = None;
        for (key, value) in call.args {
            match key.as_str() {
                "name" => name = Some(expect_string(path, "name", value)?),
                "paths" => paths = Some(parse_string_list(path, "paths", value)?),
                other => {
                    return Err(policy_error(
                        path,
                        format!("unknown host_executable argument `{other}`"),
                    ));
                }
            }
        }
        let name = name.ok_or_else(|| policy_error(path, "host_executable requires name"))?;
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
            return Err(policy_error(
                path,
                "host_executable name must be a bare executable name",
            ));
        }
        let key = executable_lookup_key(&name);
        let mut declared = Vec::new();
        for raw in paths.ok_or_else(|| policy_error(path, "host_executable requires paths"))? {
            let executable = PathBuf::from(&raw);
            if !executable.is_absolute() {
                return Err(policy_error(path, "host_executable paths must be absolute"));
            }
            let basename = executable
                .file_name()
                .and_then(|name| name.to_str())
                .map(executable_lookup_key)
                .unwrap_or_default();
            if basename != key {
                return Err(policy_error(
                    path,
                    format!("host_executable path `{raw}` must have basename `{name}`"),
                ));
            }
            if !declared.contains(&executable) {
                declared.push(executable);
            }
        }
        self.policy.host_executables.insert(key, declared);
        Ok(())
    }

    fn build(self) -> Result<ExecPolicy, PolicyError> {
        let policy = self.policy;
        for pending in self.examples {
            for example in pending.matches {
                if policy.matches(&example, true).is_empty() {
                    return Err(policy_error(
                        &pending.path,
                        format!(
                            "match example did not match any rule: {}",
                            example.join(" ")
                        ),
                    ));
                }
            }
            for example in pending.not_matches {
                if !policy.matches(&example, true).is_empty() {
                    return Err(policy_error(
                        &pending.path,
                        format!("not_match example matched a rule: {}", example.join(" ")),
                    ));
                }
            }
        }
        Ok(policy)
    }
}

#[derive(Debug)]
struct PendingExamples {
    path: String,
    matches: Vec<Vec<String>>,
    not_matches: Vec<Vec<String>>,
}

fn policy_error(path: &str, message: impl Into<String>) -> PolicyError {
    PolicyError::ExecPolicy(format!("{path}: {}", message.into()))
}

fn parse_pattern(path: &str, value: Value) -> Result<Vec<Vec<String>>, PolicyError> {
    let Value::List(items) = value else {
        return Err(policy_error(path, "pattern must be a list"));
    };
    if items.is_empty() {
        return Err(policy_error(path, "pattern cannot be empty"));
    }
    items
        .into_iter()
        .map(|item| match item {
            Value::String(token) if !token.is_empty() => Ok(vec![token]),
            Value::List(alternatives) if !alternatives.is_empty() => {
                parse_string_values(path, "pattern", alternatives)
            }
            _ => Err(policy_error(
                path,
                "pattern entries must be non-empty strings or lists of strings",
            )),
        })
        .collect()
}

fn parse_examples(path: &str, field: &str, value: Value) -> Result<Vec<Vec<String>>, PolicyError> {
    let Value::List(items) = value else {
        return Err(policy_error(path, format!("{field} must be a list")));
    };
    items
        .into_iter()
        .map(|item| match item {
            Value::String(example) => {
                let tokens = split_shell_words(&example).ok_or_else(|| {
                    policy_error(path, format!("{field} example has invalid quoting"))
                })?;
                if tokens.is_empty() {
                    return Err(policy_error(
                        path,
                        format!("{field} example cannot be empty"),
                    ));
                }
                Ok(tokens)
            }
            Value::List(items) => {
                let tokens = parse_string_values(path, field, items)?;
                if tokens.is_empty() {
                    return Err(policy_error(
                        path,
                        format!("{field} example cannot be empty"),
                    ));
                }
                Ok(tokens)
            }
            _ => Err(policy_error(
                path,
                format!("{field} entries must be strings or lists of strings"),
            )),
        })
        .collect()
}

fn parse_string_list(path: &str, field: &str, value: Value) -> Result<Vec<String>, PolicyError> {
    let Value::List(items) = value else {
        return Err(policy_error(path, format!("{field} must be a list")));
    };
    parse_string_values(path, field, items)
}

fn parse_string_values(
    path: &str,
    field: &str,
    values: Vec<Value>,
) -> Result<Vec<String>, PolicyError> {
    values
        .into_iter()
        .map(|value| match value {
            Value::String(value) if !value.is_empty() => Ok(value),
            _ => Err(policy_error(
                path,
                format!("{field} entries must be non-empty strings"),
            )),
        })
        .collect()
}

fn expect_string(path: &str, field: &str, value: Value) -> Result<String, PolicyError> {
    match value {
        Value::String(value) => Ok(value),
        _ => Err(policy_error(path, format!("{field} must be a string"))),
    }
}

fn expect_bool(path: &str, field: &str, value: Value) -> Result<bool, PolicyError> {
    match value {
        Value::Bool(value) => Ok(value),
        _ => Err(policy_error(path, format!("{field} must be a boolean"))),
    }
}

fn validate_prefix(prefix: &[String]) -> Result<(), PolicyError> {
    if prefix.is_empty() {
        return Err(PolicyError::ExecPolicy(
            "execpolicy prefix cannot be empty".to_owned(),
        ));
    }
    if prefix
        .iter()
        .any(|token| token.is_empty() || token.chars().any(char::is_control))
    {
        return Err(PolicyError::ExecPolicy(
            "execpolicy prefix tokens must be non-empty single-line strings".to_owned(),
        ));
    }
    Ok(())
}

fn banned_prefix(program: &str) -> bool {
    let basename = Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(program);
    matches!(
        executable_lookup_key(basename)
            .to_ascii_lowercase()
            .as_str(),
        "sh" | "bash"
            | "zsh"
            | "fish"
            | "dash"
            | "ksh"
            | "cmd"
            | "powershell"
            | "pwsh"
            | "python"
            | "python3"
            | "py"
            | "node"
            | "nodejs"
            | "bun"
            | "deno"
            | "perl"
            | "ruby"
            | "php"
            | "julia"
            | "lua"
            | "rscript"
            | "sudo"
            | "env"
            | "rm"
    )
}

fn starlark_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('"');
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }
    escaped.push('"');
    escaped
}

fn canonical_key(token: &str) -> String {
    token.nfd().default_case_fold().nfd().collect()
}

fn executable_lookup_key(raw: &str) -> String {
    #[cfg(windows)]
    {
        let raw = raw.to_ascii_lowercase();
        for suffix in [".exe", ".cmd", ".bat", ".com"] {
            if let Some(stripped) = raw.strip_suffix(suffix) {
                return stripped.to_owned();
            }
        }
        raw
    }
    #[cfg(not(windows))]
    {
        raw.to_owned()
    }
}

fn has_shell_control(command: &str) -> bool {
    let chars = command.chars().collect::<Vec<_>>();
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in chars.iter().copied().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if quote == Some('\'') {
            if character == '\'' {
                quote = None;
            }
            continue;
        }
        if quote == Some('"') {
            if character == '"' {
                quote = None;
            } else if character == '`' || (character == '$' && chars.get(index + 1) == Some(&'(')) {
                return true;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '|' | '&' | ';' | '<' | '>' | '`' | '\n' | '\r' => return true,
            '$' if chars.get(index + 1) == Some(&'(') => return true,
            _ => {}
        }
    }
    quote.is_some() || escaped
}

fn split_shell_words(command: &str) -> Option<Vec<String>> {
    let chars = command.chars().collect::<Vec<_>>();
    let mut words = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote = None;
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        if let Some(active) = quote {
            if character == active {
                quote = None;
            } else if character == '\\' && active == '"' {
                let next = *chars.get(index + 1)?;
                if matches!(next, '"' | '\\') {
                    current.push(next);
                    index += 1;
                } else {
                    current.push(character);
                }
            } else {
                current.push(character);
            }
            index += 1;
            continue;
        }
        match character {
            '\'' | '"' => {
                quote = Some(character);
                started = true;
            }
            character if character.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            '\\' => {
                let next = chars.get(index + 1).copied()?;
                if next.is_whitespace() || matches!(next, '\'' | '"' | '\\') {
                    current.push(next);
                    index += 1;
                } else {
                    current.push('\\');
                    current.push(next);
                    index += 1;
                }
                started = true;
            }
            _ => {
                current.push(character);
                started = true;
            }
        }
        index += 1;
    }
    if quote.is_some() {
        return None;
    }
    if started {
        words.push(current);
    }
    Some(words)
}

#[derive(Debug)]
enum Value {
    String(String),
    Bool(bool),
    List(Vec<Value>),
}

#[derive(Debug)]
struct Call {
    name: String,
    args: Vec<(String, Value)>,
}

#[derive(Debug, Clone, PartialEq)]
enum TokenKind {
    Ident(String),
    String(String),
    Bool(bool),
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    Comma,
    Equals,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    line: usize,
    column: usize,
}

fn lex(source: &str) -> Result<Vec<Token>, String> {
    let chars = source.chars().collect::<Vec<_>>();
    let mut tokens = Vec::new();
    let mut index = 0;
    let mut line = 1;
    let mut column = 1;
    while index < chars.len() {
        let character = chars[index];
        if character == '\n' {
            index += 1;
            line += 1;
            column = 1;
            continue;
        }
        if character.is_whitespace() {
            index += 1;
            column += 1;
            continue;
        }
        if character == '#' {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
                column += 1;
            }
            continue;
        }
        let token_line = line;
        let token_column = column;
        let kind = match character {
            '(' => {
                index += 1;
                column += 1;
                TokenKind::LeftParen
            }
            ')' => {
                index += 1;
                column += 1;
                TokenKind::RightParen
            }
            '[' => {
                index += 1;
                column += 1;
                TokenKind::LeftBracket
            }
            ']' => {
                index += 1;
                column += 1;
                TokenKind::RightBracket
            }
            ',' => {
                index += 1;
                column += 1;
                TokenKind::Comma
            }
            '=' => {
                index += 1;
                column += 1;
                TokenKind::Equals
            }
            '\'' | '"' => {
                let quote = character;
                index += 1;
                column += 1;
                let mut value = String::new();
                let mut closed = false;
                while index < chars.len() {
                    let current = chars[index];
                    if current == quote {
                        index += 1;
                        column += 1;
                        closed = true;
                        break;
                    }
                    if current == '\n' || current == '\r' {
                        return Err(format!(
                            "unterminated string at {token_line}:{token_column}"
                        ));
                    }
                    if current == '\\' {
                        index += 1;
                        column += 1;
                        let escaped = *chars
                            .get(index)
                            .ok_or_else(|| format!("unterminated escape at {line}:{column}"))?;
                        index += 1;
                        column += 1;
                        match escaped {
                            'n' => value.push('\n'),
                            'r' => value.push('\r'),
                            't' => value.push('\t'),
                            '\\' => value.push('\\'),
                            '\'' => value.push('\''),
                            '"' => value.push('"'),
                            'x' => {
                                let hex = chars.get(index..index + 2).ok_or_else(|| {
                                    format!("invalid hex escape at {line}:{column}")
                                })?;
                                let code = u32::from_str_radix(&hex.iter().collect::<String>(), 16)
                                    .map_err(|_| {
                                        format!("invalid hex escape at {line}:{column}")
                                    })?;
                                value.push(char::from_u32(code).ok_or_else(|| {
                                    format!("invalid hex escape at {line}:{column}")
                                })?);
                                index += 2;
                                column += 2;
                            }
                            'u' => {
                                if chars.get(index) == Some(&'{') {
                                    let start = index + 1;
                                    let end = chars[start..]
                                        .iter()
                                        .position(|character| *character == '}')
                                        .map(|offset| start + offset)
                                        .ok_or_else(|| {
                                            format!(
                                                "unterminated unicode escape at {line}:{column}"
                                            )
                                        })?;
                                    let digits = chars[start..end].iter().collect::<String>();
                                    let code = u32::from_str_radix(&digits, 16).map_err(|_| {
                                        format!("invalid unicode escape at {line}:{column}")
                                    })?;
                                    value.push(char::from_u32(code).ok_or_else(|| {
                                        format!("invalid unicode escape at {line}:{column}")
                                    })?);
                                    column += end - index + 1;
                                    index = end + 1;
                                } else {
                                    let hex = chars.get(index..index + 4).ok_or_else(|| {
                                        format!("invalid unicode escape at {line}:{column}")
                                    })?;
                                    let code =
                                        u32::from_str_radix(&hex.iter().collect::<String>(), 16)
                                            .map_err(|_| {
                                                format!("invalid unicode escape at {line}:{column}")
                                            })?;
                                    value.push(char::from_u32(code).ok_or_else(|| {
                                        format!("invalid unicode escape at {line}:{column}")
                                    })?);
                                    index += 4;
                                    column += 4;
                                }
                            }
                            other => value.push(other),
                        }
                        continue;
                    }
                    value.push(current);
                    index += 1;
                    column += 1;
                }
                if !closed {
                    return Err(format!(
                        "unterminated string at {token_line}:{token_column}"
                    ));
                }
                TokenKind::String(value)
            }
            character if character.is_ascii_alphabetic() || character == '_' => {
                let start = index;
                index += 1;
                column += 1;
                while index < chars.len()
                    && (chars[index].is_ascii_alphanumeric() || chars[index] == '_')
                {
                    index += 1;
                    column += 1;
                }
                let ident = chars[start..index].iter().collect::<String>();
                match ident.as_str() {
                    "True" | "true" => TokenKind::Bool(true),
                    "False" | "false" => TokenKind::Bool(false),
                    _ => TokenKind::Ident(ident),
                }
            }
            other => {
                return Err(format!(
                    "unexpected character `{other}` at {token_line}:{token_column}"
                ));
            }
        };
        tokens.push(Token {
            kind,
            line: token_line,
            column: token_column,
        });
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, index: 0 }
    }

    fn parse_calls(&mut self) -> Result<Vec<Call>, String> {
        let mut calls = Vec::new();
        while let Some(token) = self.tokens.get(self.index) {
            let TokenKind::Ident(name) = token.kind.clone() else {
                return Err(format!(
                    "expected call name at {}:{}",
                    token.line, token.column
                ));
            };
            self.index += 1;
            self.expect(TokenKind::LeftParen, "`(`")?;
            let mut args = Vec::new();
            if !self.check(&TokenKind::RightParen) {
                loop {
                    let key_token = self
                        .next()
                        .ok_or_else(|| "unexpected end of file".to_owned())?;
                    let TokenKind::Ident(key) = key_token.kind else {
                        return Err(format!(
                            "expected argument name at {}:{}",
                            key_token.line, key_token.column
                        ));
                    };
                    if args.iter().any(|(existing, _)| existing == &key) {
                        return Err(format!(
                            "duplicate argument `{key}` at {}:{}",
                            key_token.line, key_token.column
                        ));
                    }
                    self.expect(TokenKind::Equals, "`=`")?;
                    args.push((key, self.parse_value()?));
                    if self.consume(&TokenKind::Comma) {
                        if self.check(&TokenKind::RightParen) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            self.expect(TokenKind::RightParen, "`)`")?;
            calls.push(Call { name, args });
        }
        Ok(calls)
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        let token = self
            .next()
            .ok_or_else(|| "unexpected end of file".to_owned())?;
        match token.kind {
            TokenKind::String(value) => Ok(Value::String(value)),
            TokenKind::Bool(value) => Ok(Value::Bool(value)),
            TokenKind::LeftBracket => {
                let mut values = Vec::new();
                while !self.check(&TokenKind::RightBracket) {
                    values.push(self.parse_value()?);
                    if self.consume(&TokenKind::Comma) {
                        continue;
                    }
                    break;
                }
                self.expect(TokenKind::RightBracket, "`]`")?;
                Ok(Value::List(values))
            }
            _ => Err(format!("expected value at {}:{}", token.line, token.column)),
        }
    }

    fn check(&self, expected: &TokenKind) -> bool {
        self.tokens
            .get(self.index)
            .is_some_and(|token| &token.kind == expected)
    }

    fn consume(&mut self, expected: &TokenKind) -> bool {
        if self.check(expected) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: TokenKind, label: &str) -> Result<(), String> {
        let token = self
            .next()
            .ok_or_else(|| "unexpected end of file".to_owned())?;
        if token.kind == expected {
            Ok(())
        } else {
            Err(format!(
                "expected {label} at {}:{}",
                token.line, token.column
            ))
        }
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.index).cloned();
        self.index += usize::from(token.is_some());
        token
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn strictest_decision_wins_and_no_match_has_no_decision() {
        let policy = ExecPolicy::parse_sources(&[(
            "rules",
            r#"
prefix_rule(pattern = ["cargo", "test"], decision = "allow")
prefix_rule(pattern = ["git"], decision = "prompt", justification = "inspect first")
prefix_rule(pattern = ["git", "commit"], decision = "forbidden", justification = "use review")
"#,
        )])
        .unwrap();

        let blocked = policy.check(&words(&["git", "commit", "-m", "x"]), false);
        assert_eq!(blocked.decision, Some(ExecPolicyDecision::Forbidden));
        assert_eq!(blocked.matched_rules.len(), 2);
        assert_eq!(
            blocked.matched_rules[1]
                .prefix_rule_match
                .justification
                .as_deref(),
            Some("use review")
        );
        assert_eq!(
            policy
                .check(&words(&["cargo", "test", "--all"]), false)
                .decision,
            Some(ExecPolicyDecision::Allow)
        );
        assert_eq!(policy.check(&words(&["echo", "ok"]), false).decision, None);
    }

    #[test]
    fn examples_are_validated_after_all_rules_load() {
        let valid = ExecPolicy::parse_sources(&[(
            "rules",
            r#"
prefix_rule(
    pattern = ["git", "status"],
    match = [["git", "status"], "git status --short"],
    not_match = [["git", "--no-pager", "status"], "git log"],
)
"#,
        )])
        .unwrap();
        assert_eq!(
            valid.check(&words(&["git", "status"]), false).decision,
            Some(ExecPolicyDecision::Allow)
        );

        let bad_match = ExecPolicy::parse_sources(&[(
            "rules",
            r#"prefix_rule(pattern = ["git"], match = ["svn status"])"#,
        )])
        .unwrap_err()
        .to_string();
        assert!(bad_match.contains("did not match any rule"), "{bad_match}");

        let bad_not_match = ExecPolicy::parse_sources(&[(
            "rules",
            r#"prefix_rule(pattern = ["git"], not_match = ["git status"])"#,
        )])
        .unwrap_err()
        .to_string();
        assert!(bad_not_match.contains("matched a rule"), "{bad_not_match}");
    }

    #[test]
    fn host_executable_resolution_is_opt_in_and_declaration_checked() {
        #[cfg(windows)]
        let git = "C:/usr/bin/git.exe";
        #[cfg(not(windows))]
        let git = "/usr/bin/git";
        #[cfg(windows)]
        let other_git = "C:/tools/git.exe";
        #[cfg(not(windows))]
        let other_git = "/tools/git";
        let source = format!(
            r#"
prefix_rule(pattern = ["git", "status"], decision = "prompt")
host_executable(name = "git", paths = ["{git}"])
"#
        );
        let policy = ExecPolicy::parse_sources(&[("rules", source.as_str())]).unwrap();

        assert_eq!(
            policy
                .check(&words(&[git, "status"]), false)
                .matched_rules
                .len(),
            0
        );
        let resolved = policy.check(&words(&[git, "status"]), true);
        assert_eq!(resolved.decision, Some(ExecPolicyDecision::Prompt));
        assert_eq!(resolved.matched_rules.len(), 1);
        assert_eq!(
            resolved.matched_rules[0].prefix_rule_match.matched_prefix,
            words(&["git", "status"])
        );
        assert_eq!(
            resolved.matched_rules[0]
                .prefix_rule_match
                .resolved_program
                .as_deref(),
            Some(Path::new(git))
        );
        assert!(
            policy
                .check(&words(&[other_git, "status"]), true)
                .matched_rules
                .is_empty()
        );
    }

    #[test]
    fn canonical_matching_folds_unicode_but_keeps_tokens_separate() {
        let policy = ExecPolicy::parse_sources(&[(
            "rules",
            r#"prefix_rule(pattern = ["Straße"], canonical_matching = True)"#,
        )])
        .unwrap();
        assert_eq!(
            policy.check(&words(&["STRASSE"]), false).decision,
            Some(ExecPolicyDecision::Allow)
        );
        assert_eq!(policy.check(&words(&["STRAS", "SE"]), false).decision, None);
    }

    #[test]
    fn simple_shell_checks_skip_complex_shell_syntax() {
        let policy = ExecPolicy::parse_sources(&[(
            "rules",
            r#"prefix_rule(pattern = ["echo"], decision = "prompt")"#,
        )])
        .unwrap();
        assert_eq!(
            policy
                .evaluate_simple_shell("echo 'git; status'", false)
                .unwrap()
                .decision,
            ExecPolicyDecision::Prompt
        );
        assert!(
            policy
                .evaluate_simple_shell("echo ok; whoami", false)
                .is_none()
        );
        assert!(
            policy
                .evaluate_simple_shell("echo $(whoami)", false)
                .is_none()
        );
    }

    #[test]
    fn malformed_rules_report_source_context() {
        let error = ExecPolicy::parse_sources(&[(
            "broken.rules",
            r#"prefix_rule(pattern = ["git"], decision = "maybe")"#,
        )])
        .unwrap_err()
        .to_string();
        assert!(error.contains("broken.rules"), "{error}");
        assert!(error.contains("invalid decision"), "{error}");
    }

    #[test]
    fn prefix_proposals_are_conservative_and_disappear_once_allowed() {
        let mut policy = ExecPolicy::default();
        assert_eq!(
            policy.suggest_allow_prefix("echo hello", false),
            Some(words(&["echo", "hello"]))
        );
        assert!(
            policy
                .suggest_allow_prefix("echo hello; whoami", false)
                .is_none()
        );
        assert!(
            policy
                .suggest_allow_prefix("bash -c 'echo hi'", false)
                .is_none()
        );
        policy.add_allow_prefix(&words(&["echo", "hello"])).unwrap();
        assert_eq!(
            policy
                .check(&words(&["echo", "hello", "world"]), false)
                .decision,
            Some(ExecPolicyDecision::Allow)
        );
        assert!(policy.suggest_allow_prefix("echo hello", false).is_none());
    }

    #[test]
    fn append_allow_prefix_persists_deduplicates_and_reloads() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("rules").join("default.rules");
        let prefix = words(&["echo", "hello \"world\""]);
        ExecPolicy::append_allow_prefix(&path, &prefix).unwrap();
        ExecPolicy::append_allow_prefix(&path, &prefix).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        let policy = ExecPolicy::load_files(std::slice::from_ref(&path)).unwrap();
        assert_eq!(
            policy.check(&prefix, false).decision,
            Some(ExecPolicyDecision::Allow)
        );
        assert!(ExecPolicy::append_allow_prefix(&path, &[]).is_err());
    }
}
