use crate::{
    PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome, diff, optional_bool, optional_usize,
    string_arg, truncate_text,
};
use kl_policy::{Action, Effect};
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct ReadFileTool;

impl Tool for ReadFileTool {
    fn name(&self) -> &'static str {
        "read_file"
    }

    fn read_only(&self, _args: &Value) -> bool {
        true
    }

    fn description(&self) -> &'static str {
        "Read a text file inside the workspace. Returns numbered lines."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Path relative to the workspace"},
                "offset": {"type": "integer", "minimum": 1, "description": "First line (1-based)"},
                "limit": {"type": "integer", "minimum": 1, "description": "Maximum lines (default 2000)"}
            },
            "required": ["path"],
            "additionalProperties": false
        })
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Read,
            resource: string_arg(args, "path")?.to_owned(),
        })
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let path = string_arg(args, "path")?;
        let evaluation = context.policy.evaluate(Action::Read, path);
        if evaluation.effect == Effect::Deny {
            return Err(ToolError::Policy(evaluation.reason));
        }
        let resolved = evaluation
            .resolved
            .ok_or_else(|| ToolError::Io("path was not resolved".to_owned()))?;
        let file = fs::File::open(&resolved).map_err(|error| {
            ToolError::Io(format!("cannot read {}: {error}", resolved.display()))
        })?;
        let mut reader = BufReader::new(file);
        let offset = optional_usize(args, "offset").unwrap_or(1).max(1);
        let limit = optional_usize(args, "limit").unwrap_or(2000).min(5000);
        if limit == 0 {
            return Ok(ToolOutcome::ok(format!("read 0 lines from {path}"), ""));
        }
        let mut lines = Vec::new();
        let mut line_number = 0;
        while let Some((line_bytes, truncated_line)) =
            read_limited_line(&mut reader, context.max_output_bytes.saturating_sub(64)).map_err(
                |error| ToolError::Io(format!("cannot read {}: {error}", resolved.display())),
            )?
        {
            if line_bytes.contains(&0) {
                return Err(ToolError::Io(format!("{path} appears to be binary")));
            }
            line_number += 1;
            if line_number < offset {
                continue;
            }
            let line = String::from_utf8_lossy(&line_bytes);
            let suffix = if truncated_line {
                " [line truncated]"
            } else {
                ""
            };
            lines.push(format!(
                "{line_number:>6}: {}{suffix}",
                line.trim_end_matches(['\r', '\n'])
            ));
            if lines.len() >= limit || truncated_line {
                break;
            }
        }
        if lines.is_empty() {
            return Ok(ToolOutcome::ok(
                format!("0 lines from {path} (offset {offset} past end)"),
                "",
            ));
        }
        let line_count = lines.len();
        let body = lines.join("\n");
        let output = truncate_text(&body, context.max_output_bytes);
        Ok(ToolOutcome::ok(
            format!("read {line_count} lines from {path}"),
            output,
        ))
    }
}

fn read_limited_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> io::Result<Option<(Vec<u8>, bool)>> {
    let mut line = Vec::new();
    let mut saw_input = false;
    let mut truncated = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(saw_input.then_some((line, truncated)));
        }
        let newline = available.iter().position(|byte| *byte == b'\n');
        let take = newline.unwrap_or(available.len());
        saw_input |= take > 0;
        let remaining = max_bytes.saturating_sub(line.len());
        let stored = take.min(remaining);
        line.extend_from_slice(&available[..stored]);
        truncated |= stored < take;
        let consumed = newline.map_or(available.len(), |index| index + 1);
        reader.consume(consumed);
        if newline.is_some() {
            return Ok(Some((line, truncated)));
        }
    }
}

pub struct WriteFileTool;

impl Tool for WriteFileTool {
    fn name(&self) -> &'static str {
        "write_file"
    }

    fn destructive(&self, _args: &Value) -> bool {
        true
    }

    fn description(&self) -> &'static str {
        "Create or replace a text file inside the workspace."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"}
            },
            "required": ["path", "content"],
            "additionalProperties": false
        })
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Edit,
            resource: string_arg(args, "path")?.to_owned(),
        })
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let path = string_arg(args, "path")?;
        let content = string_arg(args, "content")?;
        let evaluation = context.policy.evaluate(Action::Edit, path);
        if evaluation.effect == Effect::Deny {
            return Err(ToolError::Policy(evaluation.reason));
        }
        let resolved = evaluation
            .resolved
            .ok_or_else(|| ToolError::Io("path was not resolved".to_owned()))?;

        let old = fs::read(&resolved)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        if old == content {
            return Ok(ToolOutcome::ok(format!("{path} unchanged"), ""));
        }

        if let Some(parent) = resolved.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                ToolError::Io(format!("cannot create {}: {error}", parent.display()))
            })?;
        }
        write_atomic(&resolved, content.as_bytes()).map_err(|error| {
            ToolError::Io(format!("cannot write {}: {error}", resolved.display()))
        })?;
        let summary = format!("wrote {} bytes to {path}", content.len());
        Ok(ToolOutcome::ok(summary.clone(), summary)
            .with_diff(Some(diff::unified_diff(path, &old, content))))
    }
}

pub struct EditFileTool;

impl Tool for EditFileTool {
    fn name(&self) -> &'static str {
        "edit_file"
    }

    fn destructive(&self, _args: &Value) -> bool {
        true
    }

    fn description(&self) -> &'static str {
        "Replace an exact string in a workspace file. Fails if the match is ambiguous."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "old_string": {"type": "string"},
                "new_string": {"type": "string"},
                "replace_all": {"type": "boolean", "default": false}
            },
            "required": ["path", "old_string", "new_string"],
            "additionalProperties": false
        })
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Edit,
            resource: string_arg(args, "path")?.to_owned(),
        })
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let path = string_arg(args, "path")?;
        let old_string = string_arg(args, "old_string")?;
        let new_string = string_arg(args, "new_string")?;
        if old_string.is_empty() {
            return Err(ToolError::InvalidArgs(
                "`old_string` must not be empty".to_owned(),
            ));
        }
        let replace_all = optional_bool(args, "replace_all");
        let evaluation = context.policy.evaluate(Action::Edit, path);
        if evaluation.effect == Effect::Deny {
            return Err(ToolError::Policy(evaluation.reason));
        }
        let resolved = evaluation
            .resolved
            .ok_or_else(|| ToolError::Io("path was not resolved".to_owned()))?;
        let bytes = fs::read(&resolved).map_err(|error| {
            ToolError::Io(format!("cannot read {}: {error}", resolved.display()))
        })?;
        if bytes.contains(&0) {
            return Err(ToolError::Io(format!("{path} appears to be binary")));
        }
        let old_text = String::from_utf8(bytes)
            .map_err(|_| ToolError::Io(format!("{path} is not valid UTF-8")))?;
        let matches = old_text.matches(old_string).count();
        if matches == 0 {
            return Err(ToolError::NotFound(format!(
                "`old_string` not found in {path}"
            )));
        }
        if matches > 1 && !replace_all {
            return Err(ToolError::InvalidArgs(format!(
                "`old_string` matches {matches} times in {path}; pass replace_all or a longer anchor"
            )));
        }
        let new_text = if replace_all {
            old_text.replace(old_string, new_string)
        } else {
            old_text.replacen(old_string, new_string, 1)
        };
        write_atomic(&resolved, new_text.as_bytes()).map_err(|error| {
            ToolError::Io(format!("cannot write {}: {error}", resolved.display()))
        })?;
        let summary = format!(
            "edited {path} ({} replacement{})",
            matches,
            if matches == 1 { "" } else { "s" }
        );
        Ok(ToolOutcome::ok(summary.clone(), summary)
            .with_diff(Some(diff::unified_diff(path, &old_text, &new_text))))
    }
}

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let temporary = parent.join(format!(
        ".{name}.kl-tmp-{}-{}",
        std::process::id(),
        TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    drop(file);
    if let Ok(metadata) = fs::metadata(path) {
        if let Err(error) = fs::set_permissions(&temporary, metadata.permissions()) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}
