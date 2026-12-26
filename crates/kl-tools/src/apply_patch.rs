use crate::diff;
use crate::files::write_atomic;
use crate::{PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome, string_arg};
use kl_policy::{Action, Effect};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const BEGIN_PATCH_MARKER: &str = "*** Begin Patch";
const END_PATCH_MARKER: &str = "*** End Patch";
const ADD_FILE_MARKER: &str = "*** Add File: ";
const DELETE_FILE_MARKER: &str = "*** Delete File: ";
const UPDATE_FILE_MARKER: &str = "*** Update File: ";
const MOVE_TO_MARKER: &str = "*** Move to: ";
const EOF_MARKER: &str = "*** End of File";
const EMPTY_CONTEXT_MARKER: &str = "@@";
const CONTEXT_MARKER: &str = "@@ ";
const ENVIRONMENT_ID_MARKER: &str = "*** Environment ID:";

pub struct ApplyPatchTool;

impl Tool for ApplyPatchTool {
    fn name(&self) -> &'static str {
        "apply_patch"
    }

    fn destructive(&self, _args: &Value) -> bool {
        true
    }

    fn description(&self) -> &'static str {
        "Apply a Codex-style multi-file patch. Supports Add File, Delete File, Update File, Move to and @@ hunks inside the workspace."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "patch": {
                    "type": "string",
                    "description": "Patch text wrapped in '*** Begin Patch' and '*** End Patch'"
                }
            },
            "required": ["patch"],
            "additionalProperties": false
        })
    }

    fn policy_request(&self, args: &Value) -> Result<PolicyRequest, ToolError> {
        self.policy_requests_for(Path::new(""), args)?
            .into_iter()
            .next()
            .ok_or_else(|| {
                ToolError::InvalidArgs("patch does not contain any file changes".to_owned())
            })
    }

    fn policy_requests_for(
        &self,
        _workspace: &Path,
        args: &Value,
    ) -> Result<Vec<PolicyRequest>, ToolError> {
        let patch = string_arg(args, "patch")?;
        let hunks = parse_patch(patch).map_err(ToolError::InvalidArgs)?;
        let mut seen = HashSet::new();
        let mut requests = Vec::new();
        for hunk in &hunks {
            let move_to = match hunk {
                Hunk::UpdateFile { move_to, .. } => move_to.as_deref(),
                _ => None,
            };
            for path in std::iter::once(hunk.source_path()).chain(move_to) {
                if seen.insert(path.to_owned()) {
                    requests.push(PolicyRequest {
                        action: Action::Edit,
                        resource: path.to_owned(),
                    });
                }
            }
        }
        if requests.is_empty() {
            return Err(ToolError::InvalidArgs(
                "patch does not contain any file changes".to_owned(),
            ));
        }
        Ok(requests)
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        let patch = string_arg(args, "patch")?;
        let hunks = parse_patch(patch).map_err(ToolError::InvalidArgs)?;
        if hunks.is_empty() {
            return Err(ToolError::InvalidArgs(
                "patch does not contain any file changes".to_owned(),
            ));
        }
        Ok(())
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let patch = string_arg(args, "patch")?;
        let hunks = parse_patch(patch).map_err(ToolError::InvalidArgs)?;
        if hunks.is_empty() {
            return Err(ToolError::InvalidArgs(
                "patch does not contain any file changes".to_owned(),
            ));
        }

        let (planned, unified) = plan_changes(context, hunks)?;
        let mut added = Vec::new();
        let mut modified = Vec::new();
        let mut deleted = Vec::new();
        for change in planned {
            match change {
                PlannedChange::Add {
                    path,
                    resolved,
                    contents,
                } => {
                    ensure_parent(&resolved)?;
                    write_atomic(&resolved, contents.as_bytes())
                        .map_err(|error| ToolError::Io(format!("cannot write {path}: {error}")))?;
                    added.push(path);
                }
                PlannedChange::Delete { path, resolved } => {
                    fs::remove_file(&resolved)
                        .map_err(|error| ToolError::Io(format!("cannot delete {path}: {error}")))?;
                    deleted.push(path);
                }
                PlannedChange::Update {
                    path,
                    resolved,
                    new,
                    move_to,
                    changed,
                } => {
                    if let Some((move_to, target)) = move_to {
                        if target == resolved {
                            if changed {
                                write_atomic(&resolved, new.as_bytes()).map_err(|error| {
                                    ToolError::Io(format!("cannot write {path}: {error}"))
                                })?;
                            }
                        } else {
                            ensure_parent(&target)?;
                            write_atomic(&target, new.as_bytes()).map_err(|error| {
                                ToolError::Io(format!("cannot write {move_to}: {error}"))
                            })?;
                            fs::remove_file(&resolved).map_err(|error| {
                                ToolError::Io(format!("cannot remove {path}: {error}"))
                            })?;
                        }
                        modified.push(move_to);
                    } else {
                        if changed {
                            write_atomic(&resolved, new.as_bytes()).map_err(|error| {
                                ToolError::Io(format!("cannot write {path}: {error}"))
                            })?;
                        }
                        modified.push(path);
                    }
                }
            }
        }

        let mut affected = Vec::with_capacity(added.len() + modified.len() + deleted.len());
        affected.extend(added.into_iter().map(|path| format!("A {path}")));
        affected.extend(modified.into_iter().map(|path| format!("M {path}")));
        affected.extend(deleted.into_iter().map(|path| format!("D {path}")));
        let count = affected.len();
        let summary = format!(
            "applied patch to {count} file{}",
            if count == 1 { "" } else { "s" }
        );
        let output = format!(
            "Success. Updated the following files:\n{}",
            affected.join("\n")
        );
        Ok(ToolOutcome::ok(summary, output).with_diff((!unified.is_empty()).then_some(unified)))
    }
}

fn push_diff(output: &mut String, path: &str, old: &str, new: &str) {
    let diff = diff::unified_diff(path, old, new);
    if diff.is_empty() {
        return;
    }
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    output.push_str(&diff);
}

struct ResolvedPaths {
    source: PathBuf,
    move_to: Option<PathBuf>,
}

enum PlannedChange {
    Add {
        path: String,
        resolved: PathBuf,
        contents: String,
    },
    Delete {
        path: String,
        resolved: PathBuf,
    },
    Update {
        path: String,
        resolved: PathBuf,
        new: String,
        move_to: Option<(String, PathBuf)>,
        changed: bool,
    },
}

fn plan_changes(
    context: &ToolContext<'_>,
    hunks: Vec<Hunk>,
) -> Result<(Vec<PlannedChange>, String), ToolError> {
    let resolved = resolve_patch_paths(context, &hunks)?;
    let mut seen_sources = HashSet::new();
    let mut planned = Vec::with_capacity(hunks.len());
    let mut unified = String::new();

    for (hunk, paths) in hunks.into_iter().zip(resolved) {
        let source_path = hunk.source_path().to_owned();
        if !seen_sources.insert(normalized_path_key(&paths.source)) {
            return Err(ToolError::InvalidArgs(format!(
                "multiple operations target {source_path}"
            )));
        }
        match hunk {
            Hunk::AddFile { path, contents } => {
                let old = read_optional_text(&paths.source, &path)?;
                push_diff(
                    &mut unified,
                    &path,
                    old.as_deref().unwrap_or_default(),
                    &contents,
                );
                planned.push(PlannedChange::Add {
                    path,
                    resolved: paths.source,
                    contents,
                });
            }
            Hunk::DeleteFile { path } => {
                let old = read_required_text(&paths.source, &path)?;
                push_diff(&mut unified, &path, &old, "");
                planned.push(PlannedChange::Delete {
                    path,
                    resolved: paths.source,
                });
            }
            Hunk::UpdateFile {
                path,
                move_to,
                chunks,
            } => {
                let old = read_required_text(&paths.source, &path)?;
                let new = apply_update(&old, &path, &chunks).map_err(ToolError::NotFound)?;
                let changed = new != old;
                if changed {
                    push_diff(&mut unified, &path, &old, &new);
                }
                planned.push(PlannedChange::Update {
                    path,
                    resolved: paths.source,
                    new,
                    move_to: move_to.zip(paths.move_to),
                    changed,
                });
            }
        }
    }

    Ok((planned, unified))
}

fn resolve_patch_paths(
    context: &ToolContext<'_>,
    hunks: &[Hunk],
) -> Result<Vec<ResolvedPaths>, ToolError> {
    hunks
        .iter()
        .map(|hunk| {
            let source = resolve_editable_path(context, hunk.source_path())?;
            let move_to = match hunk {
                Hunk::UpdateFile {
                    move_to: Some(raw), ..
                } => Some(resolve_editable_path(context, raw)?),
                _ => None,
            };
            Ok(ResolvedPaths { source, move_to })
        })
        .collect()
}

fn resolve_editable_path(context: &ToolContext<'_>, raw: &str) -> Result<PathBuf, ToolError> {
    let evaluation = context.policy.evaluate(Action::Edit, raw);
    if evaluation.effect == Effect::Deny {
        return Err(ToolError::Policy(evaluation.reason));
    }
    evaluation
        .resolved
        .ok_or_else(|| ToolError::Io("path was not resolved".to_owned()))
}

fn normalized_path_key(path: &Path) -> String {
    #[cfg(windows)]
    {
        path.to_string_lossy().replace('\\', "/").to_lowercase()
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().into_owned()
    }
}

fn ensure_parent(path: &Path) -> Result<(), ToolError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            ToolError::Io(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    Ok(())
}

fn read_optional_text(path: &Path, display: &str) -> Result<Option<String>, ToolError> {
    match fs::read(path) {
        // Overwrites may replace non-text files; only use the old bytes for a diff.
        Ok(bytes) => Ok(decode_text(bytes, display).ok()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ToolError::Io(format!(
            "cannot read {}: {error}",
            path.display()
        ))),
    }
}

fn read_required_text(path: &Path, display: &str) -> Result<String, ToolError> {
    let bytes = fs::read(path)
        .map_err(|error| ToolError::Io(format!("cannot read {}: {error}", path.display())))?;
    decode_text(bytes, display)
}

fn decode_text(bytes: Vec<u8>, display: &str) -> Result<String, ToolError> {
    if bytes.contains(&0) {
        return Err(ToolError::Io(format!("{display} appears to be binary")));
    }
    String::from_utf8(bytes).map_err(|_| ToolError::Io(format!("{display} is not valid UTF-8")))
}

#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone)]
enum Hunk {
    AddFile {
        path: String,
        contents: String,
    },
    DeleteFile {
        path: String,
    },
    UpdateFile {
        path: String,
        move_to: Option<String>,
        chunks: Vec<UpdateChunk>,
    },
}

impl Hunk {
    fn source_path(&self) -> &str {
        match self {
            Self::AddFile { path, .. }
            | Self::DeleteFile { path }
            | Self::UpdateFile { path, .. } => path,
        }
    }
}

#[derive(Debug, Default, Clone)]
struct UpdateChunk {
    context: Option<String>,
    old_lines: Vec<String>,
    new_lines: Vec<String>,
    context_line_indices: Vec<(usize, usize)>,
    eof: bool,
}

impl UpdateChunk {
    fn push_context(&mut self, line: String) {
        self.context_line_indices
            .push((self.old_lines.len(), self.new_lines.len()));
        self.old_lines.push(line.clone());
        self.new_lines.push(line);
    }

    fn is_empty(&self) -> bool {
        self.old_lines.is_empty() && self.new_lines.is_empty()
    }
}

fn parse_patch(patch: &str) -> Result<Vec<Hunk>, String> {
    let lines: Vec<&str> = patch
        .trim()
        .lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let Some(first) = lines.first() else {
        return Err("patch is empty".to_owned());
    };
    if first.trim() != BEGIN_PATCH_MARKER {
        return Err("the first line of the patch must be '*** Begin Patch'".to_owned());
    }
    let Some(last) = lines.last() else {
        return Err("patch is empty".to_owned());
    };
    if last.trim() != END_PATCH_MARKER {
        return Err("the last line of the patch must be '*** End Patch'".to_owned());
    }

    let mut hunks = Vec::new();
    let mut environment_id = None::<String>;
    let mut index = 1;
    let end = lines.len() - 1;
    while index < end {
        let header = lines[index].trim();
        if header.starts_with(ENVIRONMENT_ID_MARKER) {
            if !hunks.is_empty() {
                return Err(format!(
                    "line {}: environment id must appear before the first hunk",
                    index + 1
                ));
            }
            if environment_id.is_some() {
                return Err(format!(
                    "line {}: environment id cannot be specified more than once",
                    index + 1
                ));
            }
            let id = header
                .strip_prefix(ENVIRONMENT_ID_MARKER)
                .unwrap_or_default()
                .trim();
            if id.is_empty() {
                return Err(format!(
                    "line {}: environment id cannot be empty",
                    index + 1
                ));
            }
            environment_id = Some(id.to_owned());
            index += 1;
            continue;
        }

        if let Some(path) = marker_path(header, ADD_FILE_MARKER, index + 1)? {
            index += 1;
            let mut contents = String::new();
            while index < end {
                let raw = lines[index];
                if is_hunk_or_end(raw.trim_end()) {
                    break;
                }
                let Some(added) = raw.strip_prefix('+') else {
                    return Err(format!(
                        "line {}: add-file lines must start with '+'",
                        index + 1
                    ));
                };
                contents.push_str(added);
                contents.push('\n');
                index += 1;
            }
            hunks.push(Hunk::AddFile { path, contents });
            continue;
        }

        if let Some(path) = marker_path(header, DELETE_FILE_MARKER, index + 1)? {
            hunks.push(Hunk::DeleteFile { path });
            index += 1;
            continue;
        }

        if let Some(path) = marker_path(header, UPDATE_FILE_MARKER, index + 1)? {
            index += 1;
            let (move_to, chunks, next) = parse_update_hunk(&lines, index, end, &path)?;
            hunks.push(Hunk::UpdateFile {
                path,
                move_to,
                chunks,
            });
            index = next;
            continue;
        }

        return Err(format!(
            "line {}: '{header}' is not a valid hunk header",
            index + 1
        ));
    }

    Ok(hunks)
}

fn marker_path(header: &str, marker: &str, line: usize) -> Result<Option<String>, String> {
    let Some(raw) = header.strip_prefix(marker) else {
        return Ok(None);
    };
    let path = raw.trim();
    if path.is_empty() || path.contains('\0') {
        return Err(format!("line {line}: patch path must not be empty"));
    }
    Ok(Some(path.to_owned()))
}

fn parse_update_hunk(
    lines: &[&str],
    mut index: usize,
    end: usize,
    path: &str,
) -> Result<(Option<String>, Vec<UpdateChunk>, usize), String> {
    let mut move_to = None;
    let mut chunks: Vec<UpdateChunk> = Vec::new();

    while index < end {
        let raw = lines[index];
        let update_line = raw.trim_end();
        if is_hunk_or_end(update_line) {
            break;
        }
        if chunks.last().is_some_and(|chunk| chunk.eof)
            && !raw.is_empty()
            && update_line != EMPTY_CONTEXT_MARKER
            && !update_line.starts_with(CONTEXT_MARKER)
        {
            return Err(format!(
                "line {}: expected a @@ context marker after *** End of File",
                index + 1
            ));
        }
        if chunks.is_empty()
            && move_to.is_none()
            && let Some(target) = update_line.strip_prefix(MOVE_TO_MARKER)
        {
            let target = target.trim();
            if target.is_empty() || target.contains('\0') {
                return Err(format!("line {}: move target must not be empty", index + 1));
            }
            move_to = Some(target.to_owned());
            index += 1;
            continue;
        }
        if update_line == EMPTY_CONTEXT_MARKER {
            if chunks.last().is_some_and(UpdateChunk::is_empty) {
                return Err(format!(
                    "line {}: update hunk does not contain any lines",
                    index + 1
                ));
            }
            chunks.push(UpdateChunk::default());
            index += 1;
            continue;
        }
        if let Some(context) = update_line.strip_prefix(CONTEXT_MARKER) {
            if chunks.last().is_some_and(UpdateChunk::is_empty) {
                return Err(format!(
                    "line {}: update hunk does not contain any lines",
                    index + 1
                ));
            }
            chunks.push(UpdateChunk {
                context: Some(context.to_owned()),
                ..UpdateChunk::default()
            });
            index += 1;
            continue;
        }
        if update_line == EOF_MARKER {
            let Some(chunk) = chunks.last_mut() else {
                return Err(format!(
                    "line {}: *** End of File needs an update chunk",
                    index + 1
                ));
            };
            if chunk.is_empty() {
                return Err(format!(
                    "line {}: update hunk does not contain any lines",
                    index + 1
                ));
            }
            chunk.eof = true;
            index += 1;
            continue;
        }

        if raw.is_empty() {
            if chunks.is_empty() {
                chunks.push(UpdateChunk::default());
            }
            chunks.last_mut().unwrap().push_context(String::new());
            index += 1;
            continue;
        }
        if let Some(line) = raw.strip_prefix(' ') {
            if chunks.is_empty() {
                chunks.push(UpdateChunk::default());
            }
            chunks.last_mut().unwrap().push_context(line.to_owned());
            index += 1;
            continue;
        }
        if let Some(line) = raw.strip_prefix('+') {
            if chunks.is_empty() {
                chunks.push(UpdateChunk::default());
            }
            chunks.last_mut().unwrap().new_lines.push(line.to_owned());
            index += 1;
            continue;
        }
        if let Some(line) = raw.strip_prefix('-') {
            if chunks.is_empty() {
                chunks.push(UpdateChunk::default());
            }
            chunks.last_mut().unwrap().old_lines.push(line.to_owned());
            index += 1;
            continue;
        }
        return Err(format!(
            "line {}: unexpected update line; every line must start with ' ', '+' or '-'",
            index + 1
        ));
    }

    if chunks.is_empty() {
        return Err(format!("update file hunk for '{path}' is empty"));
    }
    if chunks.iter().any(UpdateChunk::is_empty) {
        return Err(format!(
            "update file hunk for '{path}' contains an empty chunk"
        ));
    }
    Ok((move_to, chunks, index))
}

fn is_hunk_or_end(line: &str) -> bool {
    line == END_PATCH_MARKER
        || line.starts_with(ADD_FILE_MARKER)
        || line.starts_with(DELETE_FILE_MARKER)
        || line.starts_with(UPDATE_FILE_MARKER)
}

fn apply_update(original: &str, path: &str, chunks: &[UpdateChunk]) -> Result<String, String> {
    let mut source = SourceFile::parse(original);
    let original_lines = source.line_texts();
    let replacements = compute_replacements(&original_lines, path, chunks)?;
    source.apply_replacements(&replacements);
    Ok(source.into_contents())
}

fn compute_replacements(
    original_lines: &[String],
    path: &str,
    chunks: &[UpdateChunk],
) -> Result<Vec<Replacement>, String> {
    let mut replacements = Vec::new();
    let mut line_index = 0;

    for chunk in chunks {
        if let Some(context) = &chunk.context {
            let Some(found) = seek_sequence(
                original_lines,
                std::slice::from_ref(context),
                line_index,
                false,
            ) else {
                return Err(format!("failed to find context '{context}' in {path}"));
            };
            line_index = found + 1;
        }

        if chunk.old_lines.is_empty() {
            replacements.push((original_lines.len(), 0, chunk.new_lines.clone()));
            continue;
        }

        let mut pattern = chunk.old_lines.as_slice();
        let mut new_slice = chunk.new_lines.as_slice();
        let mut found = seek_sequence(original_lines, pattern, line_index, chunk.eof);
        if found.is_none() && pattern.last().is_some_and(String::is_empty) {
            pattern = &pattern[..pattern.len() - 1];
            if new_slice.last().is_some_and(String::is_empty) {
                new_slice = &new_slice[..new_slice.len() - 1];
            }
            found = seek_sequence(original_lines, pattern, line_index, chunk.eof);
        }
        let Some(start) = found else {
            return Err(format!(
                "failed to find expected lines in {path}:\n{}",
                chunk.old_lines.join("\n")
            ));
        };

        let mut old_start = 0;
        let mut new_start = 0;
        for &(old_context, new_context) in &chunk.context_line_indices {
            if old_context >= pattern.len() || new_context >= new_slice.len() {
                break;
            }
            if old_start != old_context || new_start != new_context {
                replacements.push((
                    start + old_start,
                    old_context - old_start,
                    new_slice[new_start..new_context].to_vec(),
                ));
            }
            old_start = old_context + 1;
            new_start = new_context + 1;
        }
        if old_start != pattern.len() || new_start != new_slice.len() {
            replacements.push((
                start + old_start,
                pattern.len() - old_start,
                new_slice[new_start..].to_vec(),
            ));
        }
        line_index = start + pattern.len();
    }

    replacements.sort_by_key(|(index, _, _)| *index);
    Ok(replacements)
}

type Replacement = (usize, usize, Vec<String>);

fn seek_sequence(lines: &[String], pattern: &[String], start: usize, eof: bool) -> Option<usize> {
    if pattern.is_empty() {
        return Some(start);
    }
    if pattern.len() > lines.len() {
        return None;
    }
    let search_start = if eof && lines.len() >= pattern.len() {
        (lines.len() - pattern.len()).max(start)
    } else {
        start
    };
    let last = lines.len().saturating_sub(pattern.len());
    if search_start > last {
        return None;
    }
    for index in search_start..=last {
        if lines[index..index + pattern.len()] == *pattern {
            return Some(index);
        }
    }
    for index in search_start..=last {
        if pattern
            .iter()
            .enumerate()
            .all(|(offset, expected)| lines[index + offset].trim_end() == expected.trim_end())
        {
            return Some(index);
        }
    }
    for index in search_start..=last {
        if pattern
            .iter()
            .enumerate()
            .all(|(offset, expected)| lines[index + offset].trim() == expected.trim())
        {
            return Some(index);
        }
    }
    (search_start..=last).find(|&index| {
        pattern.iter().enumerate().all(|(offset, expected)| {
            normalize_punctuation(&lines[index + offset]) == normalize_punctuation(expected)
        })
    })
}

fn normalize_punctuation(value: &str) -> String {
    value
        .trim()
        .chars()
        .map(|character| match character {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{2018}'..='\u{201B}' => '\'',
            '\u{201C}'..='\u{201F}' => '"',
            '\u{00A0}' | '\u{2002}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => ' ',
            other => other,
        })
        .collect()
}

#[derive(Clone, Copy)]
enum LineEnding {
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }
}

struct SourceLine {
    text: String,
    ending: Option<LineEnding>,
}

struct SourceFile {
    lines: Vec<SourceLine>,
    preferred_ending: LineEnding,
}

impl SourceFile {
    fn parse(contents: &str) -> Self {
        let mut lines = Vec::new();
        let mut preferred_ending = None;
        let mut line_start = 0;
        let mut cursor = 0;
        while cursor < contents.len() {
            let (ending, ending_len) = match contents.as_bytes()[cursor] {
                b'\r' if contents.as_bytes().get(cursor + 1) == Some(&b'\n') => {
                    (LineEnding::CrLf, 2)
                }
                b'\r' => (LineEnding::Cr, 1),
                b'\n' => (LineEnding::Lf, 1),
                _ => {
                    cursor += 1;
                    continue;
                }
            };
            preferred_ending.get_or_insert(ending);
            lines.push(SourceLine {
                text: contents[line_start..cursor].to_owned(),
                ending: Some(ending),
            });
            cursor += ending_len;
            line_start = cursor;
        }
        if line_start < contents.len() {
            lines.push(SourceLine {
                text: contents[line_start..].to_owned(),
                ending: None,
            });
        }
        Self {
            lines,
            preferred_ending: preferred_ending.unwrap_or(LineEnding::Lf),
        }
    }

    fn line_texts(&self) -> Vec<String> {
        self.lines.iter().map(|line| line.text.clone()).collect()
    }

    fn apply_replacements(&mut self, replacements: &[Replacement]) {
        let mut source_lines = std::mem::take(&mut self.lines).into_iter();
        let mut new_lines = Vec::new();
        let mut source_index = 0;
        for (start_index, old_len, segment) in replacements {
            debug_assert!(*start_index >= source_index);
            for line in source_lines.by_ref().take(*start_index - source_index) {
                new_lines.push(line);
            }
            for _ in source_lines.by_ref().take(*old_len) {}
            new_lines.extend(segment.iter().map(|text| SourceLine {
                text: text.clone(),
                ending: Some(self.preferred_ending),
            }));
            source_index = start_index + old_len;
        }
        new_lines.extend(source_lines);
        self.lines = new_lines;
        for line in &mut self.lines {
            line.ending.get_or_insert(self.preferred_ending);
        }
    }

    fn into_contents(self) -> String {
        let mut contents = String::new();
        for line in self.lines {
            contents.push_str(&line.text);
            if let Some(ending) = line.ending {
                contents.push_str(ending.as_str());
            }
        }
        contents
    }
}
