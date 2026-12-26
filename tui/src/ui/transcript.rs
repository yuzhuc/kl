//! Transcript cells and Markdown layout, independent from screen framing.

use crate::app::{AppState, ChatItem, ChatItemKind, ToolCell, ToolStatus};
use crate::attachments::{GraphicsProtocol, ImagePreview};
use crate::protocol::exec::StepStatus;
use crate::protocol::{AttachmentKind, AttachmentRef};
use crate::theme::Theme;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const TRANSCRIPT_IMAGE_MAX_COLUMNS: u16 = 32;
const TRANSCRIPT_IMAGE_MAX_ROWS: u16 = 8;
const TRANSCRIPT_IMAGE_ID_PREFIX: u32 = 0xC100_0000;

pub fn lines(state: &AppState, width: usize) -> Vec<Line<'static>> {
    lines_with_spinner(state, width, "⠋")
}

pub fn lines_with_spinner(state: &AppState, width: usize, spinner: &str) -> Vec<Line<'static>> {
    let start = state.inline_committed_items.get().min(state.items.len());
    lines_for_range(state, width, spinner, start, state.items.len())
}

pub fn lines_for_range(
    state: &AppState,
    width: usize,
    spinner: &str,
    start: usize,
    end: usize,
) -> Vec<Line<'static>> {
    lines_for_range_with_images(state, width, spinner, start, end).lines
}

fn lines_for_range_with_images(
    state: &AppState,
    width: usize,
    spinner: &str,
    start: usize,
    end: usize,
) -> TranscriptRange {
    let start = start.min(state.items.len());
    let end = end.min(state.items.len()).max(start);
    if state.raw_output {
        return TranscriptRange {
            lines: raw_lines(state, width, start, end),
            images: Vec::new(),
        };
    }
    let width = width.max(12);
    let theme = &state.theme;
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut images = Vec::new();
    let max_image_columns = width
        .saturating_sub(2)
        .clamp(1, usize::from(TRANSCRIPT_IMAGE_MAX_COLUMNS)) as u16;
    let mut previews = state.transcript_images.borrow_mut();
    for (offset, item) in state.items[start..end].iter().enumerate() {
        let index = start + offset;
        let focused = state.focused_activity == Some(index);
        let expanded = focused && state.focused_activity_expanded;
        if offset > 0 && !out.is_empty() && !out.last().is_some_and(|line| line.width() == 0) {
            out.push(Line::default());
        }
        match &item.kind {
            ChatItemKind::User {
                text, attachments, ..
            } => {
                push_plain_cell(
                    &mut out,
                    text,
                    width,
                    vec![Span::styled(
                        "› ",
                        Style::default().fg(theme.user).add_modifier(Modifier::BOLD),
                    )],
                    vec![Span::raw("  ")],
                    Style::default().fg(theme.user),
                );
                for attachment in attachments {
                    push_attachment_line(&mut out, attachment, width, theme);
                }
            }
            ChatItemKind::Assistant(text) => {
                push_assistant_markdown(&mut out, text, width, theme);
                push_markdown_images(
                    &mut out,
                    &mut images,
                    &mut previews,
                    state,
                    item,
                    index,
                    text,
                    max_image_columns,
                );
            }
            ChatItemKind::ProposedPlan(text) => {
                push_plain_cell(
                    &mut out,
                    "Proposed Plan",
                    width,
                    vec![Span::styled(
                        "◆ ",
                        Style::default()
                            .fg(theme.accent)
                            .add_modifier(Modifier::BOLD),
                    )],
                    vec![Span::raw("  ")],
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                );
                push_assistant_markdown(&mut out, text, width, theme);
                push_markdown_images(
                    &mut out,
                    &mut images,
                    &mut previews,
                    state,
                    item,
                    index,
                    text,
                    max_image_columns,
                );
            }
            ChatItemKind::Reasoning(text) => {
                let start = out.len();
                let marker = if focused {
                    if expanded { "▾ " } else { "▸ " }
                } else {
                    "• "
                };
                let marker_style = if focused {
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.muted)
                };
                push_plain_cell(
                    &mut out,
                    text,
                    width,
                    vec![Span::styled(marker, marker_style)],
                    vec![Span::raw("  ")],
                    Style::default()
                        .fg(theme.muted)
                        .add_modifier(Modifier::ITALIC),
                );
                if focused && !expanded && !state.verbose {
                    if out.len().saturating_sub(start) > 1 {
                        out.truncate(start + 1);
                    }
                    out.push(Line::from(Span::styled(
                        "  … focused activity (Enter or → to expand)",
                        Style::default().fg(theme.muted),
                    )));
                } else if !state.verbose && out.len().saturating_sub(start) > 4 {
                    out.truncate(start + 4);
                    out.push(Line::from(Span::styled(
                        "  … reasoning hidden in transcript",
                        Style::default().fg(theme.muted),
                    )));
                }
            }
            ChatItemKind::Tool(tool) => {
                push_tool_cell(
                    &mut out,
                    tool,
                    width,
                    theme,
                    state.verbose,
                    spinner,
                    focused,
                    expanded,
                );
                if tool.name == "view_image"
                    && tool.status == ToolStatus::Ok
                    && let Some(destination) = view_image_path(tool)
                    && let Some(path) =
                        resolve_local_image_path(&state.snapshot.workspace, &destination, false)
                {
                    let image_id = transcript_image_id(index, &item_key(item), 0);
                    if let Some(preview) = previews.preview(
                        &path,
                        image_id,
                        state.graphics,
                        state.terminal_cell_px,
                        max_image_columns,
                        TRANSCRIPT_IMAGE_MAX_ROWS,
                    ) {
                        push_transcript_image(&mut out, &mut images, preview);
                    }
                }
            }
            ChatItemKind::Plan(update) => {
                let completed = update
                    .plan
                    .iter()
                    .filter(|item| item.status == StepStatus::Completed)
                    .count();
                let total = update.plan.len();
                push_plain_cell(
                    &mut out,
                    &format!("Updated Plan · {completed}/{total} complete"),
                    width,
                    vec![Span::styled(
                        "• ",
                        Style::default()
                            .fg(theme.accent)
                            .add_modifier(Modifier::BOLD),
                    )],
                    vec![Span::raw("  ")],
                    Style::default()
                        .fg(theme.foreground)
                        .add_modifier(Modifier::BOLD),
                );
                if let Some(explanation) = update
                    .explanation
                    .as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    push_plain_cell(
                        &mut out,
                        explanation,
                        width,
                        vec![Span::raw("  └ ")],
                        vec![Span::raw("    ")],
                        Style::default()
                            .fg(theme.muted)
                            .add_modifier(Modifier::ITALIC),
                    );
                }
                if update.plan.is_empty() {
                    push_plain_cell(
                        &mut out,
                        "(no steps provided)",
                        width,
                        vec![Span::raw("  └ ")],
                        vec![Span::raw("    ")],
                        Style::default().fg(theme.muted),
                    );
                }
                for item in &update.plan {
                    let (marker, style) = match item.status {
                        StepStatus::Completed => (
                            "✔ ",
                            Style::default()
                                .fg(theme.muted)
                                .add_modifier(Modifier::CROSSED_OUT),
                        ),
                        StepStatus::InProgress => (
                            "□ ",
                            Style::default()
                                .fg(theme.accent)
                                .add_modifier(Modifier::BOLD),
                        ),
                        StepStatus::Pending => ("□ ", Style::default().fg(theme.muted)),
                    };
                    push_plain_cell(
                        &mut out,
                        item.step.trim(),
                        width,
                        vec![Span::raw("  "), Span::styled(marker, style)],
                        vec![Span::raw("    ")],
                        style,
                    );
                }
            }
            ChatItemKind::System(text) => push_plain_cell(
                &mut out,
                text,
                width,
                vec![Span::styled("◇ ", Style::default().fg(theme.muted))],
                vec![Span::raw("  ")],
                Style::default().fg(theme.muted),
            ),
            ChatItemKind::Info(text) => push_plain_cell(
                &mut out,
                text,
                width,
                vec![Span::styled("ℹ ", Style::default().fg(theme.accent))],
                vec![Span::raw("  ")],
                Style::default().fg(theme.muted),
            ),
            ChatItemKind::Error(text) => push_plain_cell(
                &mut out,
                text,
                width,
                vec![Span::styled("✗ ", Style::default().fg(theme.error))],
                vec![Span::raw("  ")],
                Style::default().fg(theme.error),
            ),
        }
    }
    TranscriptRange { lines: out, images }
}

const MAX_CACHED_STABLE_LINES: usize = 4096;

#[derive(Clone, Debug)]
struct TranscriptImageAnchor {
    line: usize,
    preview: ImagePreview,
}

#[derive(Clone, Debug)]
pub struct TranscriptImagePlacement {
    pub row: u16,
    pub preview: ImagePreview,
}

#[derive(Clone, Debug, Default)]
pub struct TranscriptWindow {
    pub lines: Vec<Line<'static>>,
    pub images: Vec<TranscriptImagePlacement>,
}

#[derive(Clone, Debug, Default)]
struct TranscriptRange {
    lines: Vec<Line<'static>>,
    images: Vec<TranscriptImageAnchor>,
}

#[derive(Clone, Debug, Default)]
pub struct TranscriptCache {
    session_id: String,
    width: usize,
    raw_output: bool,
    verbose: bool,
    theme: Theme,
    graphics: GraphicsProtocol,
    cell_px: Option<(u16, u16)>,
    workspace: String,
    focused_activity: Option<usize>,
    focused_activity_expanded: bool,
    start: usize,
    stable_end: usize,
    omitted_stable_lines: usize,
    last_key: Option<String>,
    lines: Vec<Line<'static>>,
    images: Vec<TranscriptImageAnchor>,
}

fn trim_stable_cache(cache: &mut TranscriptCache) {
    let excess = cache.lines.len().saturating_sub(MAX_CACHED_STABLE_LINES);
    if excess > 0 {
        cache.lines.drain(..excess);
        cache.omitted_stable_lines = cache.omitted_stable_lines.saturating_add(excess);
        let mut images = Vec::with_capacity(cache.images.len());
        for mut image in cache.images.drain(..) {
            if image.line >= excess {
                image.line -= excess;
                images.push(image);
            }
        }
        cache.images = images;
    }
}

pub fn render_window(
    state: &AppState,
    width: usize,
    spinner: &str,
    viewport: usize,
    scroll: usize,
    follow: bool,
) -> Vec<Line<'static>> {
    render_window_with_images(state, width, spinner, viewport, scroll, follow).lines
}

pub fn render_window_with_images(
    state: &AppState,
    width: usize,
    spinner: &str,
    viewport: usize,
    scroll: usize,
    follow: bool,
) -> TranscriptWindow {
    let width = width.max(12);
    let start = state.inline_committed_items.get().min(state.items.len());
    let stable_end = stable_item_count(state, start);
    let mut cache = state.transcript_cache.borrow_mut();
    let prefix_matches = cache.session_id == state.snapshot.session_id
        && cache.width == width
        && cache.raw_output == state.raw_output
        && cache.verbose == state.verbose
        && cache.theme == state.theme
        && cache.graphics == state.graphics
        && cache.cell_px == state.terminal_cell_px
        && cache.workspace == state.snapshot.workspace
        && cache.focused_activity == state.focused_activity
        && cache.focused_activity_expanded == state.focused_activity_expanded
        && cache.start == start
        && cache.stable_end >= start
        && cache.stable_end <= stable_end
        && (cache.stable_end == start
            || (cache.stable_end > 0
                && cache.last_key.as_deref().is_some_and(|stored| {
                    let current = item_key(&state.items[cache.stable_end - 1]);
                    stored == current
                })));
    if !prefix_matches {
        cache.session_id = state.snapshot.session_id.clone();
        cache.width = width;
        cache.raw_output = state.raw_output;
        cache.verbose = state.verbose;
        cache.theme = state.theme.clone();
        cache.graphics = state.graphics;
        cache.cell_px = state.terminal_cell_px;
        cache.workspace = state.snapshot.workspace.clone();
        cache.focused_activity = state.focused_activity;
        cache.focused_activity_expanded = state.focused_activity_expanded;
        cache.start = start;
        cache.stable_end = start;
        cache.omitted_stable_lines = 0;
        cache.last_key = None;
        cache.lines.clear();
        cache.images.clear();
    }
    if cache.stable_end < stable_end {
        let more = lines_for_range_with_images(state, width, spinner, cache.stable_end, stable_end);
        if !more.lines.is_empty() {
            let mut offset = cache.lines.len();
            if !cache.lines.is_empty() && !cache.lines.last().is_some_and(|line| line.width() == 0)
            {
                cache.lines.push(Line::default());
                offset += 1;
            }
            for mut image in more.images {
                image.line = image.line.saturating_add(offset);
                cache.images.push(image);
            }
            cache.lines.extend(more.lines);
            trim_stable_cache(&mut cache);
        }
        cache.stable_end = stable_end;
        cache.last_key = if stable_end > start {
            Some(item_key(&state.items[stable_end - 1]))
        } else {
            None
        };
    }

    let tail = lines_for_range_with_images(state, width, spinner, stable_end, state.items.len());
    let cached_len = cache.lines.len();
    let stable_total = cache.omitted_stable_lines.saturating_add(cached_len);
    let separator = cached_len > 0
        && !tail.lines.is_empty()
        && !cache.lines.last().is_some_and(|line| line.width() == 0);
    let tail_start = stable_total + usize::from(separator);
    let total = tail_start + tail.lines.len();
    let viewport = viewport.max(1);
    let max_top = total.saturating_sub(viewport);
    let top = if follow {
        max_top
    } else {
        max_top.saturating_sub(scroll)
    };
    let end = top.saturating_add(viewport).min(total);
    let mut visible = Vec::with_capacity(end.saturating_sub(top));
    let mut full_stable: Option<TranscriptRange> = None;
    for index in top..end {
        if index < stable_total {
            if index < cache.omitted_stable_lines {
                let full = full_stable.get_or_insert_with(|| {
                    lines_for_range_with_images(state, width, spinner, start, stable_end)
                });
                if let Some(line) = full.lines.get(index) {
                    visible.push(line.clone());
                }
            } else {
                visible.push(cache.lines[index - cache.omitted_stable_lines].clone());
            }
        } else if separator && index == stable_total {
            visible.push(Line::default());
        } else if let Some(line) = tail.lines.get(index - tail_start) {
            visible.push(line.clone());
        }
    }

    let mut anchors = Vec::new();
    if top < cache.omitted_stable_lines && end > 0 {
        let full = full_stable.get_or_insert_with(|| {
            lines_for_range_with_images(state, width, spinner, start, stable_end)
        });
        for image in &full.images {
            if image.line >= top && image.line < end && image.line < cache.omitted_stable_lines {
                anchors.push((image.line, image.preview.clone()));
            }
        }
    }
    for image in &cache.images {
        let line = cache.omitted_stable_lines.saturating_add(image.line);
        if line >= top && line < end {
            anchors.push((line, image.preview.clone()));
        }
    }
    for image in &tail.images {
        let line = tail_start.saturating_add(image.line);
        if line >= top && line < end {
            anchors.push((line, image.preview.clone()));
        }
    }
    let mut images = Vec::new();
    for (line, preview) in anchors {
        let row = line.saturating_sub(top);
        if row >= viewport || row.saturating_add(preview.rows as usize) > viewport {
            continue;
        }
        let Ok(row) = u16::try_from(row) else {
            continue;
        };
        images.push(TranscriptImagePlacement { row, preview });
    }
    TranscriptWindow {
        lines: visible,
        images,
    }
}

pub fn stable_item_count(state: &AppState, start: usize) -> usize {
    let start = start.min(state.items.len());
    let mut count = start;
    for (index, item) in state.items.iter().enumerate().skip(start) {
        if state.streaming_assistant == Some(index)
            || state.streaming_reasoning == Some(index)
            || state.streaming_plan == Some(index)
        {
            break;
        }
        if matches!(
            &item.kind,
            ChatItemKind::Tool(tool) if tool.status == ToolStatus::Running
        ) {
            break;
        }
        count = index + 1;
    }
    count
}

pub fn item_key(item: &ChatItem) -> String {
    match &item.kind {
        ChatItemKind::User {
            seq,
            text,
            attachments,
        } => format!("user:{seq:?}:{}:{}", text.len(), attachments.len()),
        ChatItemKind::Assistant(text) => format!("assistant:{}", text.len()),
        ChatItemKind::Reasoning(text) => format!("reasoning:{}", text.len()),
        ChatItemKind::Tool(tool) => {
            let status = match tool.status {
                ToolStatus::Running => 0,
                ToolStatus::Ok => 1,
                ToolStatus::Failed => 2,
            };
            format!(
                "tool:{}:{}:{status}:{}:{}:{}:{}",
                tool.call_id,
                tool.name,
                tool.summary.len(),
                tool.args.len(),
                tool.output.len(),
                tool.diff.as_ref().map_or(0, String::len)
            )
        }
        ChatItemKind::Plan(update) => {
            let statuses = update
                .plan
                .iter()
                .map(|item| match item.status {
                    StepStatus::Pending => 'p',
                    StepStatus::InProgress => 'i',
                    StepStatus::Completed => 'c',
                })
                .collect::<String>();
            format!(
                "plan:{}:{}:{statuses}",
                update.explanation.as_ref().map_or(0, String::len),
                update.plan.len()
            )
        }
        ChatItemKind::ProposedPlan(text) => format!("proposed_plan:{}", text.len()),
        ChatItemKind::System(text) => format!("system:{}", text.len()),
        ChatItemKind::Info(text) => format!("info:{}", text.len()),
        ChatItemKind::Error(text) => format!("error:{}", text.len()),
    }
}

fn raw_lines(state: &AppState, width: usize, start: usize, end: usize) -> Vec<Line<'static>> {
    let width = width.max(12);
    let style = Style::default().fg(state.theme.foreground);
    let mut out: Vec<Line<'static>> = Vec::new();
    for (offset, item) in state.items[start..end].iter().enumerate() {
        if offset > 0 && !out.is_empty() && !out.last().is_some_and(|line| line.width() == 0) {
            out.push(Line::default());
        }
        match &item.kind {
            ChatItemKind::User {
                text, attachments, ..
            } => {
                push_plain_cell(&mut out, text, width, Vec::new(), Vec::new(), style);
                for attachment in attachments {
                    let kind = match attachment.kind {
                        AttachmentKind::Image => "image",
                        AttachmentKind::Text => "file",
                    };
                    let line = format!(
                        "[{kind}] {} · {} · {}",
                        attachment.name,
                        attachment.media_type,
                        format_bytes(attachment.byte_len)
                    );
                    push_plain_cell(&mut out, &line, width, Vec::new(), Vec::new(), style);
                }
            }
            ChatItemKind::Assistant(text)
            | ChatItemKind::Reasoning(text)
            | ChatItemKind::System(text)
            | ChatItemKind::Info(text)
            | ChatItemKind::Error(text) => {
                push_plain_cell(&mut out, text, width, Vec::new(), Vec::new(), style);
            }
            ChatItemKind::Plan(update) => {
                push_plain_cell(
                    &mut out,
                    &crate::app::plan_update_text(update),
                    width,
                    Vec::new(),
                    Vec::new(),
                    style,
                );
            }
            ChatItemKind::ProposedPlan(text) => {
                push_plain_cell(&mut out, text, width, Vec::new(), Vec::new(), style);
            }
            ChatItemKind::Tool(tool) => {
                let status = match tool.status {
                    ToolStatus::Running => "running",
                    ToolStatus::Ok => "ok",
                    ToolStatus::Failed => "failed",
                };
                let mut text = format!("tool {} [{}]", tool.name, status);
                if !tool.summary.trim().is_empty() {
                    text.push_str("\n");
                    text.push_str(tool.summary.trim_end());
                }
                if !tool.args.trim().is_empty() {
                    text.push_str("\nargs:\n");
                    text.push_str(tool.args.trim_end());
                }
                if let Some(diff) = tool
                    .diff
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                {
                    text.push_str("\ndiff:\n");
                    text.push_str(diff.trim_end());
                }
                if !tool.output.trim().is_empty() {
                    text.push_str("\noutput:\n");
                    text.push_str(tool.output.trim_end());
                }
                push_plain_cell(&mut out, &text, width, Vec::new(), Vec::new(), style);
            }
        }
    }
    out
}

fn push_attachment_line(
    out: &mut Vec<Line<'static>>,
    attachment: &AttachmentRef,
    width: usize,
    theme: &Theme,
) {
    let kind = match attachment.kind {
        AttachmentKind::Image => "image",
        AttachmentKind::Text => "file",
    };
    let text = format!(
        "[{kind}] {} · {} · {}",
        attachment.name,
        attachment.media_type,
        format_bytes(attachment.byte_len)
    );
    push_plain_cell(
        out,
        &text,
        width,
        vec![Span::raw("  ")],
        vec![Span::raw("  ")],
        Style::default().fg(theme.accent),
    );
}

fn push_transcript_image(
    out: &mut Vec<Line<'static>>,
    images: &mut Vec<TranscriptImageAnchor>,
    preview: ImagePreview,
) {
    let line = out.len();
    out.extend((0..preview.rows).map(|_| Line::default()));
    images.push(TranscriptImageAnchor { line, preview });
    out.push(Line::default());
}

fn markdown_image_destinations(text: &str) -> Vec<String> {
    let lines = text.split('\n').collect::<Vec<_>>();
    let references = collect_markdown_references(&lines);
    let mut destinations = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for raw in lines {
        let (_, quoted) = strip_blockquote_markers(raw);
        if let Some((marker, length)) = fence {
            if fence_closes(quoted, marker, length) {
                fence = None;
            }
            continue;
        }
        if let Some((marker, length, _)) = fence_open(quoted) {
            fence = Some((marker, length));
            continue;
        }
        if parse_reference_definition(quoted.trim_end()).is_some() {
            continue;
        }
        let chars = quoted.chars().collect::<Vec<_>>();
        let mut index = 0usize;
        while index < chars.len() {
            if chars[index] == '\\' && index + 1 < chars.len() {
                index += 2;
                continue;
            }
            if chars[index] == '`' {
                let run = count_run(&chars, index, '`');
                if let Some(close) = find_code_close(&chars, index + run, run) {
                    index = close + run;
                } else {
                    index += run;
                }
                continue;
            }
            if chars[index] == '!' && chars.get(index + 1) == Some(&'[') {
                if let Some((_, destination, end)) = parse_inline_link(&chars, index + 1) {
                    if !destination.is_empty() {
                        destinations.push(destination);
                    }
                    index = end;
                    continue;
                }
                if let Some((_, destination, end)) =
                    parse_reference_link(&chars, index + 1, &references)
                {
                    if !destination.is_empty() {
                        destinations.push(destination);
                    }
                    index = end;
                    continue;
                }
            }
            index += 1;
        }
    }
    destinations
}

fn view_image_path(tool: &ToolCell) -> Option<String> {
    path_from_json_text(&tool.args).or_else(|| path_from_json_text(&tool.output))
}

fn path_from_json_text(raw: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    match value {
        serde_json::Value::String(inner) => {
            if let Ok(nested) = serde_json::from_str::<serde_json::Value>(&inner)
                && let Some(path) = nested.get("path").and_then(serde_json::Value::as_str)
            {
                return Some(path.to_owned());
            }
            (!inner.trim().is_empty()).then_some(inner)
        }
        value => value
            .get("path")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
    }
}

fn resolve_local_image_path(
    workspace: &str,
    destination: &str,
    workspace_only: bool,
) -> Option<PathBuf> {
    let destination = destination.trim();
    let lower = destination.to_ascii_lowercase();
    if destination.is_empty()
        || destination.starts_with('#')
        || lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("data:")
        || lower.starts_with("file:")
        || lower.starts_with("mailto:")
    {
        return None;
    }
    let raw = Path::new(destination);
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        std::fs::canonicalize(workspace).ok()?.join(raw)
    };
    let resolved = std::fs::canonicalize(candidate).ok()?;
    if workspace_only {
        let workspace = std::fs::canonicalize(workspace).ok()?;
        if !resolved.starts_with(workspace) {
            return None;
        }
    }
    resolved.is_file().then_some(resolved)
}

fn transcript_image_id(item_index: usize, key: &str, occurrence: usize) -> u32 {
    let mut hasher = DefaultHasher::new();
    item_index.hash(&mut hasher);
    key.hash(&mut hasher);
    occurrence.hash(&mut hasher);
    TRANSCRIPT_IMAGE_ID_PREFIX | (hasher.finish() as u32 & 0x00ff_ffff)
}

#[allow(clippy::too_many_arguments)]
fn push_markdown_images(
    out: &mut Vec<Line<'static>>,
    images: &mut Vec<TranscriptImageAnchor>,
    previews: &mut crate::attachments::ImagePreviewCache,
    state: &AppState,
    item: &ChatItem,
    index: usize,
    text: &str,
    max_image_columns: u16,
) {
    let key = item_key(item);
    for (occurrence, destination) in markdown_image_destinations(text).into_iter().enumerate() {
        let Some(path) = resolve_local_image_path(&state.snapshot.workspace, &destination, true)
        else {
            continue;
        };
        let image_id = transcript_image_id(index, &key, occurrence);
        if let Some(preview) = previews.preview(
            &path,
            image_id,
            state.graphics,
            state.terminal_cell_px,
            max_image_columns,
            TRANSCRIPT_IMAGE_MAX_ROWS,
        ) {
            push_transcript_image(out, images, preview);
        }
    }
}

fn push_assistant_markdown(out: &mut Vec<Line<'static>>, text: &str, width: usize, theme: &Theme) {
    let cont_prefix = vec![Span::raw("  ")];
    let bullet = Span::styled("• ", Style::default().fg(theme.muted));
    let mut first_output = true;
    let lines = text.split('\n').collect::<Vec<_>>();
    let references = collect_markdown_references(&lines);
    let mut index = 0usize;
    let mut fence: Option<CodeFence> = None;
    while index < lines.len() {
        let raw = lines[index];
        let (quote_depth, quoted) = strip_blockquote_markers(raw);
        let quote_prefix = quote_prefix_spans(quote_depth, theme);
        if let Some(open) = fence.clone() {
            let (prefix, cont) = line_prefixes(
                quote_depth,
                &quote_prefix,
                &cont_prefix,
                &bullet,
                &mut first_output,
                0,
            );
            if quote_depth == open.quote_depth && fence_closes(quoted, open.marker, open.length) {
                push_wrapped_spans(
                    out,
                    vec![Span::styled(
                        "└─",
                        Style::default()
                            .fg(theme.accent)
                            .add_modifier(Modifier::BOLD),
                    )],
                    prefix,
                    cont,
                    width,
                );
                fence = None;
            } else {
                let mut body = vec![Span::styled("│ ", Style::default().fg(theme.muted))];
                if open.language.eq_ignore_ascii_case("mermaid") {
                    body.push(Span::styled(
                        quoted.trim_end().to_owned(),
                        Style::default().fg(theme.code),
                    ));
                } else {
                    body.extend(highlight_code(quoted.trim_end(), &open.language, theme));
                }
                push_wrapped_spans(out, body, prefix, cont, width);
            }
            index += 1;
            continue;
        }
        if let Some((marker, length, language)) = fence_open(quoted) {
            let (prefix, cont) = line_prefixes(
                quote_depth,
                &quote_prefix,
                &cont_prefix,
                &bullet,
                &mut first_output,
                0,
            );
            let marker_text = if language.is_empty() {
                "┌─".to_owned()
            } else if language.eq_ignore_ascii_case("mermaid") {
                format!("┌─ {language} · text fallback")
            } else {
                format!("┌─ {language}")
            };
            push_wrapped_spans(
                out,
                vec![Span::styled(
                    marker_text,
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                )],
                prefix,
                cont,
                width,
            );
            fence = Some(CodeFence {
                marker,
                length,
                language: language.to_owned(),
                quote_depth,
            });
            index += 1;
            continue;
        }
        if quoted.trim().is_empty() {
            if quote_depth > 0 {
                if !first_output {
                    out.push(Line::from(quote_prefix));
                }
            } else if !first_output {
                out.push(Line::default());
            }
            index += 1;
            continue;
        }
        if quote_depth == 0
            && let Some((next, math)) = parse_display_math(&lines, index)
        {
            push_display_math(
                out,
                &math,
                width,
                theme,
                &bullet,
                &cont_prefix,
                &mut first_output,
            );
            index = next;
            continue;
        }
        if quote_depth == 0
            && let Some(table) = parse_markdown_table(&lines, index)
        {
            push_markdown_table(
                out,
                &table,
                width,
                theme,
                &bullet,
                &cont_prefix,
                &mut first_output,
                &references,
            );
            index = table.end;
            continue;
        }
        let content = quoted.trim_start_matches([' ', '\t']);
        let trimmed = content.trim_end();
        if quote_depth == 0
            && let Some(reference) = parse_reference_definition(quoted.trim_end())
        {
            if reference.footnote {
                push_footnote_definition(
                    out,
                    reference.label,
                    reference.rest,
                    width,
                    theme,
                    &bullet,
                    &cont_prefix,
                    &mut first_output,
                    &references,
                );
            }
            index += 1;
            continue;
        }
        let base = Style::default().fg(theme.foreground);
        if is_horizontal_rule(trimmed) {
            let (prefix, cont) = line_prefixes(
                quote_depth,
                &quote_prefix,
                &cont_prefix,
                &bullet,
                &mut first_output,
                0,
            );
            let rule_width = width.saturating_sub(prefix_width(&prefix) + 2).max(1);
            push_wrapped_spans(
                out,
                vec![Span::styled(
                    "─".repeat(rule_width),
                    Style::default().fg(theme.muted),
                )],
                prefix,
                cont,
                width,
            );
            index += 1;
            continue;
        }
        if let Some(list) = parse_list_line(quoted) {
            let indent = " ".repeat(list.depth.saturating_mul(4));
            let mut prefix = quote_prefix.clone();
            if !indent.is_empty() {
                prefix.push(Span::raw(indent.clone()));
            }
            let mut cont = quote_prefix.clone();
            cont.push(Span::raw(
                " ".repeat(
                    list.depth
                        .saturating_mul(4)
                        .saturating_add(list.marker_width()),
                ),
            ));
            let mut body = Vec::new();
            if let Some(ordered) = list.ordered {
                body.push(Span::styled(
                    format!("{ordered} "),
                    Style::default().fg(theme.accent),
                ));
            }
            match list.checked {
                Some(true) => body.push(Span::styled("☑ ", Style::default().fg(theme.success))),
                Some(false) => body.push(Span::styled("☐ ", Style::default().fg(theme.accent))),
                None if list.ordered.is_none() => {
                    body.push(Span::styled("• ", Style::default().fg(theme.accent)))
                }
                None => {}
            }
            body.extend(inline_spans_with_references(
                list.rest,
                base,
                theme,
                Some(&references),
            ));
            first_output = false;
            push_wrapped_spans(out, body, prefix, cont, width);
            index += 1;
            continue;
        }
        let leading = quoted.len() - quoted.trim_start_matches([' ', '\t']).len();
        let (prefix, cont) = line_prefixes(
            quote_depth,
            &quote_prefix,
            &cont_prefix,
            &bullet,
            &mut first_output,
            leading,
        );
        let body = if let Some((level, rest)) = heading(trimmed) {
            let style = if level <= 2 {
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(theme.foreground)
                    .add_modifier(Modifier::BOLD)
            };
            inline_spans_with_references(rest, style, theme, Some(&references))
        } else if quote_depth > 0 {
            inline_spans_with_references(
                trimmed,
                base.fg(theme.muted).add_modifier(Modifier::ITALIC),
                theme,
                Some(&references),
            )
        } else {
            inline_spans_with_references(trimmed, base, theme, Some(&references))
        };
        push_wrapped_spans(out, body, prefix, cont, width);
        index += 1;
    }
}

#[derive(Default)]
struct MarkdownReferences {
    links: HashMap<String, String>,
    footnotes: HashMap<String, String>,
}

struct ReferenceDefinition<'a> {
    label: &'a str,
    rest: &'a str,
    footnote: bool,
}

fn collect_markdown_references(lines: &[&str]) -> MarkdownReferences {
    let mut references = MarkdownReferences::default();
    let mut fence: Option<(char, usize)> = None;
    for raw in lines {
        let (quote_depth, quoted) = strip_blockquote_markers(raw);
        if quote_depth > 0 {
            continue;
        }
        if let Some((marker, length)) = fence {
            if fence_closes(quoted, marker, length) {
                fence = None;
            }
            continue;
        }
        if let Some((marker, length, _)) = fence_open(quoted) {
            fence = Some((marker, length));
            continue;
        }
        let Some(definition) = parse_reference_definition(quoted.trim_end()) else {
            continue;
        };
        let key = normalize_reference_label(definition.label);
        if definition.footnote {
            references
                .footnotes
                .entry(key)
                .or_insert_with(|| definition.rest.to_owned());
        } else {
            let destination = parse_link_destination(definition.rest);
            if !destination.is_empty() {
                references.links.entry(key).or_insert(destination);
            }
        }
    }
    references
}

fn parse_reference_definition(line: &str) -> Option<ReferenceDefinition<'_>> {
    let mut rest = line;
    for _ in 0..3 {
        rest = rest.strip_prefix(' ').unwrap_or(rest);
    }
    if rest.starts_with([' ', '\t']) || !rest.starts_with('[') {
        return None;
    }
    let close = find_unescaped_bracket(rest, 1)?;
    if rest.as_bytes().get(close + 1) != Some(&b':') {
        return None;
    }
    let label = &rest[1..close];
    if label.trim().is_empty() {
        return None;
    }
    let footnote = label.starts_with('^');
    let rest = rest[close + 2..].trim_start();
    if footnote {
        if rest.is_empty() {
            return None;
        }
    } else if parse_link_destination(rest).is_empty() {
        return None;
    }
    Some(ReferenceDefinition {
        label,
        rest,
        footnote,
    })
}

fn find_unescaped_bracket(line: &str, start: usize) -> Option<usize> {
    let mut escaped = false;
    for (offset, ch) in line[start..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == ']' {
            return Some(start + offset);
        }
    }
    None
}

fn normalize_reference_label(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn parse_display_math(lines: &[&str], start: usize) -> Option<(usize, Vec<String>)> {
    let first = lines.get(start)?.trim();
    let opening = first.strip_prefix("$$")?;
    let mut content = Vec::new();
    if let Some(close) = opening.find("$$") {
        let body = opening[..close].trim();
        if body.is_empty() || !opening[close + 2..].trim().is_empty() {
            return None;
        }
        content.push(body.to_owned());
        return Some((start + 1, content));
    }
    if !opening.trim().is_empty() {
        content.push(opening.trim().to_owned());
    }
    let mut index = start + 1;
    while index < lines.len() {
        let line = lines[index].trim();
        if let Some(body) = line.strip_suffix("$$") {
            if !body.trim().is_empty() {
                content.push(body.trim().to_owned());
            }
            if content.is_empty() {
                return None;
            }
            return Some((index + 1, content));
        }
        content.push(lines[index].trim_end().to_owned());
        index += 1;
    }
    None
}

fn push_display_math(
    out: &mut Vec<Line<'static>>,
    math: &[String],
    width: usize,
    theme: &Theme,
    bullet: &Span<'static>,
    cont_prefix: &[Span<'static>],
    first_output: &mut bool,
) {
    let (prefix, cont) = line_prefixes(0, &[], cont_prefix, bullet, first_output, 0);
    push_wrapped_spans(
        out,
        vec![Span::styled(
            "┌─ math",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )],
        prefix,
        cont,
        width,
    );
    for line in math {
        let (prefix, cont) = line_prefixes(0, &[], cont_prefix, bullet, first_output, 0);
        let mut body = vec![Span::styled("│ ", Style::default().fg(theme.muted))];
        body.push(Span::styled(line.clone(), Style::default().fg(theme.code)));
        push_wrapped_spans(out, body, prefix, cont, width);
    }
    let (prefix, cont) = line_prefixes(0, &[], cont_prefix, bullet, first_output, 0);
    push_wrapped_spans(
        out,
        vec![Span::styled(
            "└─",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )],
        prefix,
        cont,
        width,
    );
}

fn push_footnote_definition(
    out: &mut Vec<Line<'static>>,
    label: &str,
    body: &str,
    width: usize,
    theme: &Theme,
    bullet: &Span<'static>,
    cont_prefix: &[Span<'static>],
    first_output: &mut bool,
    references: &MarkdownReferences,
) {
    let (prefix, cont) = line_prefixes(0, &[], cont_prefix, bullet, first_output, 0);
    let mut spans = vec![
        Span::styled(
            format!("↳ {}", label.trim_start_matches('^')),
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(": ", Style::default().fg(theme.muted)),
    ];
    spans.extend(inline_spans_with_references(
        body,
        Style::default().fg(theme.muted),
        theme,
        Some(references),
    ));
    push_wrapped_spans(out, spans, prefix, cont, width);
}

#[derive(Clone)]
struct CodeFence {
    marker: char,
    length: usize,
    language: String,
    quote_depth: usize,
}

struct ListLine<'a> {
    depth: usize,
    ordered: Option<&'a str>,
    checked: Option<bool>,
    rest: &'a str,
}

impl ListLine<'_> {
    fn marker_width(&self) -> usize {
        let ordered = self
            .ordered
            .map_or(0, |marker| display_width(marker).saturating_add(1));
        match (self.ordered.is_some(), self.checked) {
            (_, Some(_)) => ordered.saturating_add(2),
            (true, None) => ordered,
            (false, None) => 2,
        }
    }
}

fn strip_blockquote_markers(mut line: &str) -> (usize, &str) {
    let mut depth = 0usize;
    loop {
        let trimmed = line.trim_start_matches([' ', '\t']);
        let Some(rest) = trimmed.strip_prefix('>') else {
            break;
        };
        depth += 1;
        line = rest.strip_prefix(' ').unwrap_or(rest);
    }
    (depth, line)
}

fn quote_prefix_spans(depth: usize, theme: &Theme) -> Vec<Span<'static>> {
    vec![Span::styled("│ ", Style::default().fg(theme.muted)); depth]
}

fn line_prefixes(
    quote_depth: usize,
    quote_prefix: &[Span<'static>],
    cont_prefix: &[Span<'static>],
    bullet: &Span<'static>,
    first_output: &mut bool,
    leading: usize,
) -> (Vec<Span<'static>>, Vec<Span<'static>>) {
    if quote_depth > 0 {
        *first_output = false;
        return (quote_prefix.to_vec(), quote_prefix.to_vec());
    }
    if leading > 0 {
        *first_output = false;
        let indent = vec![Span::raw(" ".repeat(leading.min(16)))];
        return (indent.clone(), indent);
    }
    (
        first_prefix(*first_output, bullet, cont_prefix, first_output),
        cont_prefix.to_vec(),
    )
}

fn fence_open(line: &str) -> Option<(char, usize, &str)> {
    let trimmed = line.trim_start();
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let length = trimmed.chars().take_while(|ch| *ch == marker).count();
    if length < 3 {
        return None;
    }
    let rest = &trimmed[length..];
    if marker == '`' && rest.contains('`') {
        return None;
    }
    let language = rest.trim().split_whitespace().next().unwrap_or_default();
    Some((marker, length, language))
}

fn fence_closes(line: &str, marker: char, length: usize) -> bool {
    let trimmed = line.trim_start();
    let count = trimmed.chars().take_while(|ch| *ch == marker).count();
    count >= length && trimmed[count..].trim().is_empty()
}

fn parse_list_line(line: &str) -> Option<ListLine<'_>> {
    let leading = line
        .chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .map(|ch| if ch == '\t' { 4 } else { 1 })
        .sum::<usize>();
    let trimmed = line.trim_start_matches([' ', '\t']);
    if is_horizontal_rule(trimmed) {
        return None;
    }
    let (ordered, rest) = if let Some((marker, rest)) = ordered_marker(trimmed) {
        (Some(marker), rest)
    } else if let Some(rest) = unordered_list_rest(trimmed) {
        (None, rest)
    } else {
        return None;
    };
    let (checked, rest) = task_marker(rest);
    Some(ListLine {
        depth: (leading / 2).min(16),
        ordered,
        checked,
        rest,
    })
}

fn unordered_list_rest(line: &str) -> Option<&str> {
    for marker in ['-', '*', '+'] {
        if line == marker.to_string() {
            return Some("");
        }
        if let Some(rest) = line
            .strip_prefix(marker)
            .and_then(|rest| rest.strip_prefix(' '))
        {
            return Some(rest);
        }
    }
    None
}

fn task_marker(rest: &str) -> (Option<bool>, &str) {
    for (token, checked) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
        if rest == token {
            return (Some(checked), "");
        }
        if let Some(after) = rest.strip_prefix(token)
            && let Some(after) = after.strip_prefix(' ')
        {
            return (Some(checked), after);
        }
    }
    (None, rest)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TableCell {
    pub raw: String,
    pub text: String,
    pub range: std::ops::Range<usize>,
    pub content_range: std::ops::Range<usize>,
}

struct MarkdownTable {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
    alignments: Vec<TableAlign>,
    end: usize,
}

fn parse_markdown_table(lines: &[&str], start: usize) -> Option<MarkdownTable> {
    if start + 1 >= lines.len() {
        return None;
    }
    let header = split_table_row(lines[start]);
    if header.len() < 2 {
        return None;
    }
    let alignments = parse_table_separator(lines[start + 1])?;
    if alignments.len() != header.len() {
        return None;
    }
    let columns = header.len();
    let mut rows = Vec::new();
    let mut index = start + 2;
    while index < lines.len() {
        if lines[index].trim().is_empty() || !table_line_has_pipe(lines[index]) {
            break;
        }
        let mut cells = split_table_row(lines[index]);
        cells.resize(columns, String::new());
        cells.truncate(columns);
        rows.push(cells);
        index += 1;
    }
    Some(MarkdownTable {
        header,
        rows,
        alignments,
        end: index,
    })
}

fn split_table_row(line: &str) -> Vec<String> {
    split_table_cells(line)
        .into_iter()
        .map(|cell| cell.text)
        .collect()
}

pub(crate) fn table_line_has_pipe(line: &str) -> bool {
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '|' {
            return true;
        }
    }
    false
}

pub(crate) fn split_table_cells(line: &str) -> Vec<TableCell> {
    let trimmed_start = line.len() - line.trim_start().len();
    let mut start = trimmed_start;
    let mut end = line.trim_end().len();
    let mut content = line.get(start..end).unwrap_or_default();
    if let Some(rest) = content.strip_prefix('|') {
        start += 1;
        content = rest;
    }
    if end > start && content.ends_with('|') {
        end -= 1;
        content = line.get(start..end).unwrap_or_default();
    }

    let mut cells = Vec::new();
    let mut segment_start = 0;
    let mut escaped = false;
    for (index, ch) in content.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '|' {
            push_table_cell(line, start, content, segment_start..index, &mut cells);
            segment_start = index + 1;
        }
    }
    push_table_cell(
        line,
        start,
        content,
        segment_start..content.len(),
        &mut cells,
    );
    cells
}

fn push_table_cell(
    line: &str,
    base: usize,
    content: &str,
    segment: std::ops::Range<usize>,
    cells: &mut Vec<TableCell>,
) {
    let raw = content.get(segment.clone()).unwrap_or_default();
    let leading = raw.len() - raw.trim_start().len();
    let trailing = raw.len() - raw.trim_end().len();
    let start = base + segment.start + leading;
    let end = base + segment.end.saturating_sub(trailing);
    let raw = line.get(start..end).unwrap_or_default();
    cells.push(TableCell {
        raw: raw.to_owned(),
        text: raw.replace("\\|", "|"),
        range: start..end,
        content_range: base + segment.start..base + segment.end,
    });
}

pub(crate) fn parse_table_separator(line: &str) -> Option<Vec<TableAlign>> {
    let cells = split_table_cells(line);
    if cells.len() < 2 {
        return None;
    }
    let mut alignments = Vec::with_capacity(cells.len());
    for cell in cells {
        let trimmed = cell.text.trim();
        if trimmed.is_empty() || !trimmed.contains('-') {
            return None;
        }
        let left = trimmed.starts_with(':');
        let right = trimmed.ends_with(':');
        let body = trimmed.trim_matches(':');
        if body.len() < 3 || !body.chars().all(|ch| ch == '-') {
            return None;
        }
        alignments.push(if left && right {
            TableAlign::Center
        } else if right {
            TableAlign::Right
        } else {
            TableAlign::Left
        });
    }
    Some(alignments)
}

fn push_markdown_table(
    out: &mut Vec<Line<'static>>,
    table: &MarkdownTable,
    width: usize,
    theme: &Theme,
    bullet: &Span<'static>,
    cont_prefix: &[Span<'static>],
    first_output: &mut bool,
    references: &MarkdownReferences,
) {
    let columns = table.header.len();
    let fixed = columns * 3 + 1;
    let available = width
        .saturating_sub(prefix_width(cont_prefix))
        .max(fixed + columns);
    let content_budget = available.saturating_sub(fixed).max(columns);
    let mut desired = vec![1usize; columns];
    for (index, cell) in table.header.iter().enumerate() {
        desired[index] = desired[index].max(display_width(cell).max(1));
    }
    for row in &table.rows {
        for (index, cell) in row.iter().enumerate().take(columns) {
            desired[index] = desired[index].max(display_width(cell).max(1));
        }
    }
    let mut widths = vec![1usize; columns];
    let mut remaining = content_budget.saturating_sub(columns);
    while remaining > 0 {
        let mut changed = false;
        for index in 0..columns {
            if remaining == 0 {
                break;
            }
            if widths[index] < desired[index] {
                widths[index] += 1;
                remaining -= 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let border = Style::default().fg(theme.muted);
    let header_prefix = first_prefix(*first_output, bullet, cont_prefix, first_output);
    out.push(table_line(
        header_prefix,
        &table.header,
        &widths,
        &table.alignments,
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
        border,
        theme,
        references,
    ));
    out.push(Line::from({
        let mut spans = cont_prefix.to_vec();
        spans.push(Span::styled(table_separator(&widths), border));
        spans
    }));
    for row in &table.rows {
        out.push(table_line(
            cont_prefix.to_vec(),
            row,
            &widths,
            &table.alignments,
            Style::default().fg(theme.foreground),
            border,
            theme,
            references,
        ));
    }
}

fn table_separator(widths: &[usize]) -> String {
    let mut line = String::from("├");
    for (index, width) in widths.iter().enumerate() {
        if index > 0 {
            line.push('┼');
        }
        line.push_str(&"─".repeat(width + 2));
    }
    line.push('┤');
    line
}

fn table_line(
    mut prefix: Vec<Span<'static>>,
    cells: &[String],
    widths: &[usize],
    alignments: &[TableAlign],
    style: Style,
    border: Style,
    theme: &Theme,
    references: &MarkdownReferences,
) -> Line<'static> {
    prefix.push(Span::styled("│", border));
    for (index, width) in widths.iter().copied().enumerate() {
        let text = cells.get(index).map_or("", String::as_str);
        let text = truncate_to_width(text, width);
        let padding = width.saturating_sub(display_width(&text));
        let (left, right) = match alignments.get(index).copied().unwrap_or(TableAlign::Left) {
            TableAlign::Left => (0, padding),
            TableAlign::Center => (padding / 2, padding - padding / 2),
            TableAlign::Right => (padding, 0),
        };
        prefix.push(Span::styled(" ", border));
        prefix.push(Span::styled(" ".repeat(left), style));
        prefix.extend(inline_spans_with_references(
            &text,
            style,
            theme,
            Some(references),
        ));
        prefix.push(Span::styled(" ".repeat(right), style));
        prefix.push(Span::styled(" ", border));
        prefix.push(Span::styled("│", border));
    }
    Line::from(prefix)
}

fn highlight_code(line: &str, language: &str, theme: &Theme) -> Vec<Span<'static>> {
    let base = Style::default().fg(theme.code);
    let comment_style = Style::default()
        .fg(theme.muted)
        .add_modifier(Modifier::ITALIC);
    let string_style = Style::default().fg(theme.success);
    let keyword_style = Style::default()
        .fg(theme.accent)
        .add_modifier(Modifier::BOLD);
    let chars = line.chars().collect::<Vec<_>>();
    let mut spans = Vec::new();
    let mut buffer = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        if is_comment_start(&chars, index, language) {
            flush_code_span(&mut spans, &mut buffer, base);
            spans.push(Span::styled(
                chars[index..].iter().collect::<String>(),
                comment_style,
            ));
            return spans;
        }
        if chars[index] == '"' || chars[index] == '\'' || chars[index] == '`' {
            flush_code_span(&mut spans, &mut buffer, base);
            let quote = chars[index];
            let mut string = String::new();
            string.push(quote);
            index += 1;
            while index < chars.len() {
                let ch = chars[index];
                string.push(ch);
                index += 1;
                if ch == '\\' && index < chars.len() {
                    string.push(chars[index]);
                    index += 1;
                } else if ch == quote {
                    break;
                }
            }
            spans.push(Span::styled(string, string_style));
            continue;
        }
        if is_ident_start(chars[index]) {
            flush_code_span(&mut spans, &mut buffer, base);
            let start = index;
            index += 1;
            while index < chars.len() && is_ident_continue(chars[index]) {
                index += 1;
            }
            let token = chars[start..index].iter().collect::<String>();
            let style = if is_code_keyword(&token) {
                keyword_style
            } else {
                base
            };
            spans.push(Span::styled(token, style));
            continue;
        }
        buffer.push(chars[index]);
        index += 1;
    }
    flush_code_span(&mut spans, &mut buffer, base);
    if spans.is_empty() {
        spans.push(Span::raw(""));
    }
    spans
}

fn flush_code_span(spans: &mut Vec<Span<'static>>, buffer: &mut String, style: Style) {
    if !buffer.is_empty() {
        spans.push(Span::styled(std::mem::take(buffer), style));
    }
}

fn is_comment_start(chars: &[char], index: usize, language: &str) -> bool {
    let marker = match language.to_ascii_lowercase().as_str() {
        "py" | "python" | "sh" | "bash" | "zsh" | "powershell" | "pwsh" | "yaml" | "toml" => "#",
        "sql" => "--",
        _ => "//",
    };
    let marker = marker.chars().collect::<Vec<_>>();
    chars
        .get(index..index + marker.len())
        .is_some_and(|slice| slice == marker.as_slice())
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphanumeric()
}

fn is_code_keyword(token: &str) -> bool {
    matches!(
        token,
        "as" | "async"
            | "await"
            | "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "def"
            | "default"
            | "else"
            | "enum"
            | "export"
            | "false"
            | "fn"
            | "for"
            | "from"
            | "func"
            | "function"
            | "if"
            | "impl"
            | "import"
            | "in"
            | "interface"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "new"
            | "None"
            | "null"
            | "or"
            | "package"
            | "pub"
            | "public"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "switch"
            | "this"
            | "trait"
            | "true"
            | "try"
            | "type"
            | "undefined"
            | "use"
            | "var"
            | "void"
            | "while"
            | "where"
            | "yield"
    )
}

fn push_tool_cell(
    out: &mut Vec<Line<'static>>,
    tool: &ToolCell,
    width: usize,
    theme: &Theme,
    verbose: bool,
    spinner: &str,
    focused: bool,
    expanded: bool,
) {
    let (marker, color) = match tool.status {
        ToolStatus::Running => (spinner, theme.accent),
        ToolStatus::Ok => ("✓", theme.success),
        ToolStatus::Failed => ("✗", theme.error),
    };
    let focus_marker = if focused {
        if expanded { "▾ " } else { "▸ " }
    } else {
        "• "
    };
    let mut header = vec![
        Span::styled(
            focus_marker,
            if focused {
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.muted)
            },
        ),
        Span::styled(
            format!("{marker} "),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            tool.name.clone(),
            Style::default()
                .fg(theme.foreground)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if !tool.summary.is_empty() {
        header.push(Span::styled(
            format!("  {}", truncate_to_width(&tool.summary, 72)),
            Style::default().fg(theme.muted),
        ));
    }
    push_wrapped_spans(out, header, Vec::new(), vec![Span::raw("  ")], width);

    if focused && !expanded && !verbose && !tool.expanded {
        return;
    }

    if !tool.args.is_empty() {
        let args = tool.args.replace('\n', " ");
        let text = format!("└ {}", truncate_to_width(&args, width.saturating_sub(4)));
        push_wrapped_spans(
            out,
            vec![Span::styled(text, Style::default().fg(theme.muted))],
            vec![Span::raw("  ")],
            vec![Span::raw("    ")],
            width,
        );
    }
    if let Some(diff) = &tool.diff {
        let limit = if verbose { 24 } else { 8 };
        let lines = diff.lines().collect::<Vec<_>>();
        for line in lines.iter().take(limit) {
            let style = if line.starts_with('+') && !line.starts_with("+++") {
                Style::default().fg(theme.success)
            } else if line.starts_with('-') && !line.starts_with("---") {
                Style::default().fg(theme.error)
            } else if line.starts_with("@@") {
                Style::default().fg(theme.accent)
            } else {
                Style::default().fg(theme.muted)
            };
            out.push(Line::from(vec![
                Span::styled("  │ ", Style::default().fg(theme.muted)),
                Span::styled(truncate_to_width(line, width.saturating_sub(4)), style),
            ]));
        }
        if lines.len() > limit {
            out.push(Line::from(Span::styled(
                format!(
                    "  │ … {} more lines (Ctrl+T to inspect)",
                    lines.len() - limit
                ),
                Style::default().fg(theme.muted),
            )));
        }
    }
    if !tool.output.is_empty() && (verbose || tool.status == ToolStatus::Running) {
        let limit = if verbose { 12 } else { 4 };
        let lines = tool.output.lines().collect::<Vec<_>>();
        for line in lines.iter().take(limit) {
            out.push(Line::from(vec![
                Span::raw("    "),
                Span::styled(
                    truncate_to_width(line, width.saturating_sub(4)),
                    Style::default().fg(theme.muted),
                ),
            ]));
        }
        if lines.len() > limit {
            out.push(Line::from(Span::styled(
                format!("    … {} more lines", lines.len() - limit),
                Style::default().fg(theme.muted),
            )));
        }
    }
}

fn push_plain_cell(
    out: &mut Vec<Line<'static>>,
    text: &str,
    width: usize,
    first_prefix: Vec<Span<'static>>,
    cont_prefix: Vec<Span<'static>>,
    style: Style,
) {
    let mut first = true;
    for line in text.split('\n') {
        let prefix = if first {
            first = false;
            first_prefix.clone()
        } else {
            cont_prefix.clone()
        };
        let spans = if line.is_empty() {
            Vec::new()
        } else {
            vec![Span::styled(line.to_owned(), style)]
        };
        push_wrapped_spans(out, spans, prefix, cont_prefix.clone(), width);
    }
    if text.is_empty() {
        out.push(Line::from(first_prefix));
    }
}

fn push_wrapped_spans(
    out: &mut Vec<Line<'static>>,
    spans: Vec<Span<'static>>,
    first_prefix: Vec<Span<'static>>,
    cont_prefix: Vec<Span<'static>>,
    width: usize,
) {
    let width = width.max(4);
    let first_width = prefix_width(&first_prefix);
    let cont_width = prefix_width(&cont_prefix);
    let first_available = width.saturating_sub(first_width).max(1);
    let cont_available = width.saturating_sub(cont_width).max(1);
    let tokens = tokenize_spans(spans);
    let mut bodies: Vec<Vec<Span<'static>>> = Vec::new();
    let mut current: Vec<Span<'static>> = Vec::new();
    let mut current_width = 0usize;
    let mut line_index = 0usize;
    let mut pending_space: Option<(String, Style)> = None;

    for (text, style) in tokens {
        if text.chars().all(char::is_whitespace) {
            if !current.is_empty() {
                pending_space = Some((text, style));
            }
            continue;
        }
        let space_width = pending_space
            .as_ref()
            .map(|(text, _)| display_width(text))
            .unwrap_or(0);
        let word_width = display_width(&text);
        let mut available = if line_index == 0 {
            first_available
        } else {
            cont_available
        };
        if !current.is_empty() && current_width + space_width + word_width > available {
            bodies.push(std::mem::take(&mut current));
            current_width = 0;
            line_index += 1;
            pending_space = None;
            available = if line_index == 0 {
                first_available
            } else {
                cont_available
            };
        }
        if word_width <= available {
            if let Some((space, space_style)) = pending_space.take() {
                current_width += display_width(&space);
                current.push(Span::styled(space, space_style));
            }
            current_width += word_width;
            current.push(Span::styled(text, style));
            continue;
        }
        let chunks = split_text_width(&text, available);
        let chunk_count = chunks.len();
        for (chunk_index, chunk) in chunks.into_iter().enumerate() {
            let chunk_width = display_width(&chunk);
            let available = if line_index == 0 {
                first_available
            } else {
                cont_available
            };
            if !current.is_empty() && current_width + space_width + chunk_width > available {
                bodies.push(std::mem::take(&mut current));
                current_width = 0;
                line_index += 1;
                pending_space = None;
            }
            if let Some((space, space_style)) = pending_space.take() {
                let available = if line_index == 0 {
                    first_available
                } else {
                    cont_available
                };
                if current_width + display_width(&space) + chunk_width <= available {
                    current_width += display_width(&space);
                    current.push(Span::styled(space, space_style));
                }
            }
            current_width += chunk_width;
            current.push(Span::styled(chunk, style));
            if chunk_index + 1 < chunk_count {
                bodies.push(std::mem::take(&mut current));
                current_width = 0;
                line_index += 1;
            }
        }
    }
    if !current.is_empty() || bodies.is_empty() {
        bodies.push(current);
    }
    for (index, body) in bodies.into_iter().enumerate() {
        let mut spans = if index == 0 {
            first_prefix.clone()
        } else {
            cont_prefix.clone()
        };
        spans.extend(body);
        out.push(Line::from(spans));
    }
}

fn tokenize_spans(spans: Vec<Span<'static>>) -> Vec<(String, Style)> {
    let mut tokens = Vec::new();
    for span in spans {
        let mut current = String::new();
        let mut current_space: Option<bool> = None;
        for ch in span.content.chars() {
            let is_space = ch.is_whitespace();
            match current_space {
                Some(same) if same == is_space => current.push(ch),
                Some(_) => {
                    tokens.push((std::mem::take(&mut current), span.style));
                    current.push(ch);
                    current_space = Some(is_space);
                }
                None => {
                    current.push(ch);
                    current_space = Some(is_space);
                }
            }
        }
        if !current.is_empty() {
            tokens.push((current, span.style));
        }
    }
    tokens
}

fn split_text_width(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut current_width = 0usize;
    for ch in text.chars() {
        let char_width = ch.width().unwrap_or(0);
        if !current.is_empty() && current_width + char_width > width {
            chunks.push(std::mem::take(&mut current));
            current_width = 0;
        }
        current.push(ch);
        current_width += char_width;
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[derive(Clone, Copy, Default)]
struct InlineState {
    code: bool,
    bold: bool,
    italic: bool,
    strike: bool,
}

fn inline_spans(text: &str, base: Style, theme: &Theme) -> Vec<Span<'static>> {
    inline_spans_with_references(text, base, theme, None)
}

fn inline_spans_with_references(
    text: &str,
    base: Style,
    theme: &Theme,
    references: Option<&MarkdownReferences>,
) -> Vec<Span<'static>> {
    let chars = text.chars().collect::<Vec<_>>();
    let mut spans = Vec::new();
    let mut buffer = String::new();
    let mut state = InlineState::default();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '\\'
            && let Some(next) = chars.get(index + 1)
            && is_markdown_escapable(*next)
        {
            buffer.push(*next);
            index += 2;
            continue;
        }
        if ch == '`' {
            let run = count_run(&chars, index, '`');
            if let Some(close) = find_code_close(&chars, index + run, run) {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                let mut content = chars[index + run..close].iter().collect::<String>();
                if content.len() >= 2
                    && content.starts_with(' ')
                    && content.ends_with(' ')
                    && content.chars().any(|ch| ch != ' ')
                {
                    content = content[1..content.len() - 1].to_owned();
                }
                if !content.is_empty() {
                    let code_state = InlineState {
                        code: true,
                        ..state
                    };
                    spans.push(Span::styled(content, inline_style(base, theme, code_state)));
                }
                index = close + run;
                continue;
            }
        }
        if ch == '!' && chars.get(index + 1) == Some(&'[') {
            if let Some((label, destination, end)) = parse_inline_link(&chars, index + 1) {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                push_image_link(&mut spans, &label, &destination, base, theme);
                index = end;
                continue;
            }
            if let Some(references) = references
                && let Some((label, destination, end)) =
                    parse_reference_link(&chars, index + 1, references)
            {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                push_image_link(&mut spans, &label, &destination, base, theme);
                index = end;
                continue;
            }
        }
        if ch == '[' {
            if chars.get(index + 1) == Some(&'^')
                && let Some(references) = references
                && let Some(close) = find_link_label_close(&chars, index + 1)
            {
                let label = chars[index + 1..close].iter().collect::<String>();
                if references
                    .footnotes
                    .contains_key(&normalize_reference_label(&label))
                {
                    flush_inline(&mut spans, &mut buffer, base, theme, state);
                    spans.push(Span::styled(
                        format!("[{label}]"),
                        base.fg(theme.accent).add_modifier(Modifier::UNDERLINED),
                    ));
                    index = close + 1;
                    continue;
                }
            }
            if let Some((label, destination, end)) = parse_inline_link(&chars, index) {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                let link_style = base.fg(theme.accent).add_modifier(Modifier::UNDERLINED);
                if label.trim().is_empty() {
                    if !destination.is_empty() {
                        spans.push(Span::styled(destination.clone(), link_style));
                    }
                } else {
                    spans.extend(inline_spans(&label, link_style, theme));
                    push_link_destination(&mut spans, &destination, label.trim(), theme);
                }
                index = end;
                continue;
            }
            if let Some(references) = references
                && let Some((label, destination, end)) =
                    parse_reference_link(&chars, index, references)
            {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                let link_style = base.fg(theme.accent).add_modifier(Modifier::UNDERLINED);
                if label.trim().is_empty() {
                    spans.push(Span::styled(destination, link_style));
                } else {
                    spans.extend(inline_spans(&label, link_style, theme));
                    push_link_destination(&mut spans, &destination, label.trim(), theme);
                }
                index = end;
                continue;
            }
        }
        if ch == '<' {
            if let Some(relative_end) = chars[index + 1..].iter().position(|ch| *ch == '>') {
                let end = index + 1 + relative_end;
                let inner = chars[index + 1..end].iter().collect::<String>();
                if is_autolink(&inner) {
                    flush_inline(&mut spans, &mut buffer, base, theme, state);
                    spans.push(Span::styled(
                        inner,
                        base.fg(theme.accent).add_modifier(Modifier::UNDERLINED),
                    ));
                    index = end + 1;
                    continue;
                }
            }
        }
        if ch == '$' {
            let double = chars.get(index + 1) == Some(&'$');
            let delimiter = if double { 2 } else { 1 };
            if let Some(close) = find_inline_math_close(&chars, index + delimiter, double) {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                let content = chars[index + delimiter..close].iter().collect::<String>();
                spans.push(Span::styled(
                    format!("∑ {}", content.trim()),
                    base.fg(theme.accent).add_modifier(Modifier::BOLD),
                ));
                index = close + delimiter;
                continue;
            }
        }
        if matches!(ch, '*' | '_') {
            let run = count_run(&chars, index, ch);
            if run >= 3
                && delimiter_can_close(&chars, index, ch, 3)
                && ((state.bold && state.italic)
                    || (delimiter_can_open(&chars, index, ch)
                        && has_closing_run(&chars, index + run, ch, 3)))
            {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                state.bold = !state.bold;
                state.italic = !state.italic;
                index += 3;
                continue;
            }
            if run >= 2
                && delimiter_can_close(&chars, index, ch, 2)
                && (state.bold
                    || (delimiter_can_open(&chars, index, ch)
                        && has_closing_run(&chars, index + run, ch, 2)))
            {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                state.bold = !state.bold;
                index += 2;
                continue;
            }
            if delimiter_can_close(&chars, index, ch, 1)
                && (state.italic
                    || (delimiter_can_open(&chars, index, ch)
                        && has_single_closing(&chars, index + 1, ch)))
            {
                flush_inline(&mut spans, &mut buffer, base, theme, state);
                state.italic = !state.italic;
                index += 1;
                continue;
            }
        }
        if ch == '~'
            && chars.get(index + 1) == Some(&'~')
            && (state.strike || has_closing_run(&chars, index + 2, '~', 2))
        {
            flush_inline(&mut spans, &mut buffer, base, theme, state);
            state.strike = !state.strike;
            index += 2;
            continue;
        }
        buffer.push(ch);
        index += 1;
    }
    flush_inline(&mut spans, &mut buffer, base, theme, state);
    spans
}

fn push_image_link(
    spans: &mut Vec<Span<'static>>,
    label: &str,
    destination: &str,
    base: Style,
    theme: &Theme,
) {
    let alt = label.trim();
    let title = if alt.is_empty() {
        "[image]".to_owned()
    } else {
        format!("[image: {alt}]")
    };
    spans.push(Span::styled(
        title,
        base.fg(theme.accent)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
    ));
    push_link_destination(spans, destination, alt, theme);
}

fn parse_reference_link(
    chars: &[char],
    open: usize,
    references: &MarkdownReferences,
) -> Option<(String, String, usize)> {
    if chars.get(open) != Some(&'[') {
        return None;
    }
    let close = find_link_label_close(chars, open + 1)?;
    let label = chars[open + 1..close].iter().collect::<String>();
    let after = close + 1;
    if chars.get(after) == Some(&'[') {
        let reference_close = find_link_label_close(chars, after + 1)?;
        let reference = if reference_close == after + 1 {
            label.clone()
        } else {
            chars[after + 1..reference_close].iter().collect::<String>()
        };
        let destination = references
            .links
            .get(&normalize_reference_label(&reference))?
            .clone();
        Some((label, destination, reference_close + 1))
    } else {
        let destination = references
            .links
            .get(&normalize_reference_label(&label))?
            .clone();
        Some((label, destination, close + 1))
    }
}

fn find_inline_math_close(chars: &[char], start: usize, double: bool) -> Option<usize> {
    if !double && chars.get(start).is_some_and(|ch| ch.is_whitespace()) {
        return None;
    }
    let mut index = start;
    while index < chars.len() {
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        if double {
            if index + 1 < chars.len() && chars[index] == '$' && chars[index + 1] == '$' {
                return (index > start).then_some(index);
            }
        } else if chars[index] == '$' {
            let adjacent_double =
                chars.get(index + 1) == Some(&'$') || (index > 0 && chars[index - 1] == '$');
            if !adjacent_double && index > start && !chars[index - 1].is_whitespace() {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn flush_inline(
    spans: &mut Vec<Span<'static>>,
    buffer: &mut String,
    base: Style,
    theme: &Theme,
    state: InlineState,
) {
    if buffer.is_empty() {
        return;
    }
    spans.push(Span::styled(
        std::mem::take(buffer),
        inline_style(base, theme, state),
    ));
}

fn inline_style(base: Style, theme: &Theme, state: InlineState) -> Style {
    let mut style = base;
    if state.code {
        style = style.fg(theme.code);
    }
    if state.bold {
        style = style.add_modifier(Modifier::BOLD);
    }
    if state.italic {
        style = style.add_modifier(Modifier::ITALIC);
    }
    if state.strike {
        style = style.add_modifier(Modifier::CROSSED_OUT);
    }
    style
}

fn is_markdown_escapable(ch: char) -> bool {
    ch.is_ascii_punctuation()
}

fn count_run(chars: &[char], start: usize, marker: char) -> usize {
    chars[start..]
        .iter()
        .take_while(|ch| **ch == marker)
        .count()
}

fn find_code_close(chars: &[char], mut index: usize, run: usize) -> Option<usize> {
    while index < chars.len() {
        if chars[index] == '`' {
            let close_run = count_run(chars, index, '`');
            if close_run == run {
                return Some(index);
            }
            index += close_run;
        } else {
            index += 1;
        }
    }
    None
}

fn parse_inline_link(chars: &[char], open: usize) -> Option<(String, String, usize)> {
    if chars.get(open) != Some(&'[') {
        return None;
    }
    let close = find_link_label_close(chars, open + 1)?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = find_link_paren_close(chars, close + 2)?;
    let label = chars[open + 1..close].iter().collect::<String>();
    let raw_destination = chars[close + 2..end].iter().collect::<String>();
    Some((label, parse_link_destination(&raw_destination), end + 1))
}

fn find_link_label_close(chars: &[char], mut index: usize) -> Option<usize> {
    let mut depth = 0usize;
    while index < chars.len() {
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        match chars[index] {
            '[' => depth += 1,
            ']' if depth == 0 => return Some(index),
            ']' => depth -= 1,
            _ => {}
        }
        index += 1;
    }
    None
}

fn find_link_paren_close(chars: &[char], mut index: usize) -> Option<usize> {
    let mut depth = 1usize;
    while index < chars.len() {
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        match chars[index] {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn parse_link_destination(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('<') {
        if let Some(end) = rest.find('>') {
            return rest[..end].to_owned();
        }
    }
    let mut destination = String::new();
    let mut escaped = false;
    for ch in trimmed.chars() {
        if ch.is_whitespace() && !escaped {
            break;
        }
        if ch == '\\' && !escaped {
            escaped = true;
            continue;
        }
        destination.push(ch);
        escaped = false;
    }
    destination
}

fn push_link_destination(
    spans: &mut Vec<Span<'static>>,
    destination: &str,
    label: &str,
    theme: &Theme,
) {
    let destination = destination.trim();
    if destination.is_empty() || destination == label {
        return;
    }
    spans.push(Span::styled(" (", Style::default().fg(theme.muted)));
    spans.push(Span::styled(
        destination.to_owned(),
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::UNDERLINED),
    ));
    spans.push(Span::styled(")", Style::default().fg(theme.muted)));
}

fn is_autolink(value: &str) -> bool {
    !value.chars().any(char::is_whitespace)
        && (value.starts_with("http://")
            || value.starts_with("https://")
            || value.starts_with("mailto:")
            || (value.contains('@') && value.contains('.')))
}

fn delimiter_can_open(chars: &[char], index: usize, marker: char) -> bool {
    if marker != '_' {
        return true;
    }
    !chars
        .get(index.wrapping_sub(1))
        .is_some_and(|ch| ch.is_alphanumeric())
        && chars.get(index + 1).is_some_and(|ch| !ch.is_whitespace())
}

fn delimiter_can_close(chars: &[char], index: usize, marker: char, run: usize) -> bool {
    marker != '_'
        || !chars
            .get(index.wrapping_sub(1))
            .is_some_and(|ch| ch.is_alphanumeric())
        || !chars
            .get(index + run)
            .is_some_and(|ch| ch.is_alphanumeric())
}

fn has_closing_run(chars: &[char], from: usize, marker: char, run: usize) -> bool {
    let mut index = from;
    while index + run <= chars.len() {
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        if chars[index..index + run].iter().all(|ch| *ch == marker)
            && (marker != '_'
                || !chars
                    .get(index.wrapping_sub(1))
                    .is_some_and(|ch| ch.is_alphanumeric())
                || !chars
                    .get(index + run)
                    .is_some_and(|ch| ch.is_alphanumeric()))
        {
            return true;
        }
        index += 1;
    }
    false
}

fn has_single_closing(chars: &[char], from: usize, marker: char) -> bool {
    let mut index = from;
    while index < chars.len() {
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        if chars[index] == marker
            && chars.get(index.wrapping_sub(1)) != Some(&marker)
            && chars.get(index + 1) != Some(&marker)
            && (marker != '_'
                || !chars
                    .get(index.wrapping_sub(1))
                    .is_some_and(|ch| ch.is_alphanumeric())
                || !chars.get(index + 1).is_some_and(|ch| ch.is_alphanumeric()))
        {
            return true;
        }
        index += 1;
    }
    false
}

fn first_prefix(
    first: bool,
    bullet: &Span<'static>,
    cont: &[Span<'static>],
    first_out: &mut bool,
) -> Vec<Span<'static>> {
    if first {
        *first_out = false;
        vec![bullet.clone()]
    } else {
        cont.to_vec()
    }
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = line.get(hashes..)?.strip_prefix(' ')?;
    Some((hashes, rest))
}

fn ordered_marker(line: &str) -> Option<(&str, &str)> {
    let digits = line.chars().take_while(|ch| ch.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let suffix = line.get(digits..)?;
    let delimiter = suffix.chars().next()?;
    if !matches!(delimiter, '.' | ')') {
        return None;
    }
    let rest = suffix[1..].strip_prefix(' ')?;
    Some((&line[..digits + 1], rest))
}

fn is_horizontal_rule(line: &str) -> bool {
    let trimmed = line.trim();
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    trimmed.len() >= 3 && matches!(first, '-' | '*' | '_') && trimmed.chars().all(|ch| ch == first)
}

fn prefix_width(spans: &[Span<'static>]) -> usize {
    spans
        .iter()
        .map(|span| UnicodeWidthStr::width(span.content.as_ref()))
        .sum()
}

fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

fn truncate_to_width(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(text) <= width {
        return text.to_owned();
    }
    if width == 1 {
        return "…".to_owned();
    }
    let mut output = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let char_width = ch.width().unwrap_or(0);
        if used + char_width + 1 > width {
            break;
        }
        output.push(ch);
        used += char_width;
    }
    output.push('…');
    output
}

pub fn compact_path(path: &str, width: usize) -> String {
    if path.is_empty() || width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(path) <= width {
        return path.to_owned();
    }
    if width == 1 {
        return "…".to_owned();
    }
    let budget = width - 1;
    let mut tail = Vec::new();
    let mut used = 0usize;
    for ch in path.chars().rev() {
        let char_width = ch.width().unwrap_or(0);
        if used + char_width > budget {
            break;
        }
        used += char_width;
        tail.push(ch);
    }
    tail.reverse();
    format!("…{}", tail.into_iter().collect::<String>())
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{AppState, ChatItem, ToolCell, ToolStatus};
    use crate::attachments::GraphicsProtocol;
    use crate::session::SessionSnapshot;
    use std::path::Path;
    use std::sync::Arc;

    fn state() -> AppState {
        AppState::new(
            SessionSnapshot {
                session_id: "session-1".to_owned(),
                workspace: ".".to_owned(),
                provider: "scripted".to_owned(),
                model: "scripted".to_owned(),
                message_count: 0,
                turn_state: "idle".to_owned(),
                name: None,
                kind: crate::protocol::SessionKind::Main,
                parent_session_id: None,
            },
            false,
            true,
            Theme::default(),
            Vec::new(),
            Vec::new(),
            false,
            false,
        )
    }

    fn plain(lines: Vec<Line<'static>>) -> String {
        lines
            .into_iter()
            .map(|line| {
                line.spans
                    .into_iter()
                    .map(|span| span.content.into_owned())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn raw_output_uses_plain_copy_friendly_lines() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("```rust\nfn main() {}\n```".to_owned()),
        });
        let rich = plain(lines(&state, 80));
        assert!(rich.contains("┌─"), "{rich}");
        state.raw_output = true;
        let raw = plain(lines(&state, 80));
        assert!(raw.contains("```rust"), "{raw}");
        assert!(!raw.contains("┌─"), "{raw}");
        assert!(!raw.contains("• "), "{raw}");
    }

    #[test]
    fn render_window_caches_stable_prefix_and_rerenders_only_tail() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(1),
                text: "old prompt".to_owned(),
                attachments: Vec::new(),
            },
        });
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("first answer".to_owned()),
        });
        let initial = plain(render_window(&state, 80, "⠋", 20, 0, true));
        assert!(initial.contains("old prompt"), "{initial}");
        assert!(initial.contains("first answer"), "{initial}");
        let stable_lines = state.transcript_cache.borrow().lines.clone();
        assert_eq!(state.transcript_cache.borrow().stable_end, 2);

        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("streaming answer".to_owned()),
        });
        state.streaming_assistant = Some(2);
        let active = plain(render_window(&state, 80, "⠋", 20, 0, true));
        assert!(active.contains("streaming answer"), "{active}");
        assert_eq!(state.transcript_cache.borrow().stable_end, 2);
        assert_eq!(state.transcript_cache.borrow().lines, stable_lines);

        state.streaming_assistant = None;
        let settled = plain(render_window(&state, 80, "✓", 20, 0, true));
        assert!(settled.contains("streaming answer"), "{settled}");
        assert_eq!(state.transcript_cache.borrow().stable_end, 3);
        assert_eq!(
            &state.transcript_cache.borrow().lines[..stable_lines.len()],
            stable_lines.as_slice()
        );
    }

    #[test]
    fn render_window_invalidates_for_raw_width_and_committed_prefix() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(1),
                text: "committed prompt".to_owned(),
                attachments: Vec::new(),
            },
        });
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("visible answer".to_owned()),
        });
        render_window(&state, 80, "⠋", 20, 0, true);
        state.raw_output = true;
        render_window(&state, 60, "⠋", 20, 0, true);
        {
            let cache = state.transcript_cache.borrow();
            assert!(cache.raw_output);
            assert_eq!(cache.width, 60);
        }

        state.inline_committed_items.set(1);
        let viewport = plain(render_window(&state, 60, "⠋", 20, 0, true));
        assert!(!viewport.contains("committed prompt"), "{viewport}");
        assert!(viewport.contains("visible answer"), "{viewport}");
        assert_eq!(state.transcript_cache.borrow().start, 1);
    }

    #[test]
    fn render_window_returns_only_viewport_lines_for_large_history() {
        let mut state = state();
        for index in 0..80 {
            state.items.push(ChatItem {
                kind: ChatItemKind::Assistant(format!("answer {index}\nsecond line\nthird line")),
            });
        }
        let visible = render_window(&state, 80, "⠋", 5, 0, true);
        assert_eq!(visible.len(), 5);
        let text = plain(visible);
        assert!(text.contains("answer 79"), "{text}");

        let scrolled = plain(render_window(&state, 80, "⠋", 5, 12, false));
        assert!(!scrolled.contains("answer 79"), "{scrolled}");
        assert_eq!(state.transcript_cache.borrow().stable_end, 80);
    }

    #[test]
    fn focused_activity_renders_collapsed_and_expanded_tool_details() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Tool(ToolCell {
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                args: "cargo test --workspace".to_owned(),
                summary: "run tests".to_owned(),
                output: "ok".to_owned(),
                diff: Some("+changed".to_owned()),
                status: ToolStatus::Ok,
                expanded: false,
            }),
        });
        state.focused_activity = Some(0);
        state.focused_activity_expanded = false;
        let collapsed = plain(render_window(&state, 80, "⠋", 20, 0, true));
        assert!(collapsed.contains("▸"), "{collapsed}");
        assert!(collapsed.contains("run tests"), "{collapsed}");
        assert!(!collapsed.contains("cargo test --workspace"), "{collapsed}");
        assert!(!collapsed.contains("+changed"), "{collapsed}");

        state.focused_activity_expanded = true;
        let expanded = plain(render_window(&state, 80, "⠋", 20, 0, true));
        assert!(expanded.contains("▾"), "{expanded}");
        assert!(expanded.contains("cargo test --workspace"), "{expanded}");
        assert!(expanded.contains("+changed"), "{expanded}");
    }

    #[test]
    fn render_window_bounds_stable_cache_and_rehydrates_old_viewport() {
        let mut state = state();
        for index in 0..2200 {
            state.items.push(ChatItem {
                kind: ChatItemKind::Assistant(format!("answer {index}")),
            });
        }
        let recent = plain(render_window(&state, 80, "⠋", 5, 0, true));
        assert!(recent.contains("answer 2199"), "{recent}");
        {
            let cache = state.transcript_cache.borrow();
            assert!(cache.lines.len() <= MAX_CACHED_STABLE_LINES);
            assert!(cache.omitted_stable_lines > 0);
        }

        let old = plain(render_window(&state, 80, "⠋", 5, usize::MAX / 4, false));
        assert!(old.contains("answer 0"), "{old}");
    }

    #[test]
    fn render_window_reflows_on_width_theme_and_verbose_changes() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "a long answer that wraps at the viewport boundary".to_owned(),
            ),
        });
        render_window(&state, 80, "⠋", 10, 0, true);
        assert_eq!(state.transcript_cache.borrow().width, 80);

        let narrow = render_window(&state, 24, "⠋", 10, 0, true);
        assert!(narrow.len() <= 10);
        assert_eq!(state.transcript_cache.borrow().width, 24);

        state.theme = crate::theme::builtin("light").unwrap();
        render_window(&state, 24, "⠋", 10, 0, true);
        assert_eq!(state.transcript_cache.borrow().theme, state.theme);

        state.verbose = true;
        render_window(&state, 24, "⠋", 10, 0, true);
        assert!(state.transcript_cache.borrow().verbose);
    }

    #[test]
    fn renders_markdown_tables_and_highlighted_code() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "| Name | Count |\n| :--- | ---: |\n| alpha | 12 |\n| **beta** | `3` |".to_owned(),
            ),
        });
        let rendered = plain(lines(&state, 60));
        assert!(rendered.contains("│ Name"), "{rendered}");
        assert!(rendered.contains("│ alpha"), "{rendered}");
        assert!(rendered.contains("├"), "{rendered}");
        assert!(rendered.contains("beta"), "{rendered}");
        assert!(!rendered.contains("| :--- |"), "{rendered}");

        state.items.clear();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "```rust\nfn main() { let message = \"hi\"; // note\n}\n```".to_owned(),
            ),
        });
        let rendered_lines = lines(&state, 80);
        let rendered = plain(rendered_lines.clone());
        assert!(rendered.contains("fn main"), "{rendered}");
        assert!(rendered.contains("// note"), "{rendered}");
        assert!(
            rendered_lines
                .iter()
                .flat_map(|line| line.spans.iter())
                .any(|span| span.content == "fn" && span.style.fg == Some(state.theme.accent))
        );
    }

    #[test]
    fn renders_nested_lists_tasks_quotes_and_tilde_fences() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "- Parent\n  - Nested\n- [ ] Todo\n  - [x] Done\n1. First\n   1) Nested ordered\n> outer\n>> inner\n> - quoted item\n~~~rust\nfn main() {}\n~~~"
                    .to_owned(),
            ),
        });
        let rendered = plain(lines(&state, 100));
        assert!(rendered.contains("• Parent"), "{rendered}");
        assert!(!rendered.contains("• • Parent"), "{rendered}");
        assert!(rendered.contains("    • Nested"), "{rendered}");
        assert!(rendered.contains("☐ Todo"), "{rendered}");
        assert!(rendered.contains("    ☑ Done"), "{rendered}");
        assert!(rendered.contains("1. First"), "{rendered}");
        assert!(rendered.contains("    1) Nested ordered"), "{rendered}");
        assert!(rendered.contains("│ outer"), "{rendered}");
        assert!(rendered.contains("│ │ inner"), "{rendered}");
        assert!(rendered.contains("│ • quoted item"), "{rendered}");
        assert!(rendered.contains("┌─ rust"), "{rendered}");
        assert!(rendered.contains("│ fn main() {}"), "{rendered}");
        assert!(rendered.contains("└─"), "{rendered}");
        assert!(!rendered.contains("~~~rust"), "{rendered}");
    }

    #[test]
    fn renders_inline_emphasis_links_images_escapes_and_code() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "**Bold** *italic* _inner_ ***both*** ~~gone~~ `code` \\*literal\\* [Link](https://example.com) ![Alt](img.png) <https://rust-lang.org> snake_case_name 2 * 3"
                    .to_owned(),
            ),
        });
        let rendered_lines = lines(&state, 140);
        let rendered = plain(rendered_lines.clone());
        let flat = rendered_lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .collect::<Vec<_>>();
        assert!(rendered.contains("Bold"), "{rendered}");
        assert!(rendered.contains("*literal*"), "{rendered}");
        assert!(
            rendered.contains("Link (https://example.com)"),
            "{rendered}"
        );
        assert!(rendered.contains("[image: Alt] (img.png)"), "{rendered}");
        assert!(rendered.contains("https://rust-lang.org"), "{rendered}");
        assert!(rendered.contains("snake_case_name"), "{rendered}");
        assert!(rendered.contains("2 * 3"), "{rendered}");
        assert!(!rendered.contains("**Bold**"), "{rendered}");
        assert!(!rendered.contains("~~gone~~"), "{rendered}");

        let bold = flat.iter().find(|span| span.content == "Bold").unwrap();
        assert!(bold.style.add_modifier.contains(Modifier::BOLD));
        let italic = flat.iter().find(|span| span.content == "italic").unwrap();
        assert!(italic.style.add_modifier.contains(Modifier::ITALIC));
        let both = flat.iter().find(|span| span.content == "both").unwrap();
        assert!(
            both.style
                .add_modifier
                .contains(Modifier::BOLD | Modifier::ITALIC)
        );
        let gone = flat.iter().find(|span| span.content == "gone").unwrap();
        assert!(gone.style.add_modifier.contains(Modifier::CROSSED_OUT));
        let code = flat.iter().find(|span| span.content == "code").unwrap();
        assert_eq!(code.style.fg, Some(state.theme.code));
        let link = flat.iter().find(|span| span.content == "Link").unwrap();
        assert!(link.style.add_modifier.contains(Modifier::UNDERLINED));
    }

    #[test]
    fn markdown_table_cells_reuse_inline_styles_and_links() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "| Link | State |\n| --- | --- |\n| [Docs](https://example.com) | ~~old~~ |"
                    .to_owned(),
            ),
        });
        let rendered_lines = lines(&state, 100);
        let rendered = plain(rendered_lines.clone());
        let flat = rendered_lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .collect::<Vec<_>>();
        assert!(rendered.contains("Docs"), "{rendered}");
        assert!(rendered.contains("https://example.com"), "{rendered}");
        assert!(rendered.contains("old"), "{rendered}");
        let docs = flat.iter().find(|span| span.content == "Docs").unwrap();
        assert!(docs.style.add_modifier.contains(Modifier::UNDERLINED));
        let old = flat.iter().find(|span| span.content == "old").unwrap();
        assert!(old.style.add_modifier.contains(Modifier::CROSSED_OUT));
    }

    #[test]
    fn renders_reference_links_images_and_footnotes() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "See [Read docs][guide], [guide][], [guide], ![Logo][img], and note[^1].\n\n[guide]: https://example.com/guide \"Title\"\n[img]: assets/logo.png \"Logo\"\n[^1]: Footnote body with [guide].".to_owned(),
            ),
        });
        let rendered_lines = lines(&state, 180);
        let rendered = plain(rendered_lines.clone());
        let flat = rendered_lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .collect::<Vec<_>>();
        assert!(
            rendered.contains("Read docs (https://example.com/guide)"),
            "{rendered}"
        );
        assert!(
            rendered.contains("guide (https://example.com/guide)"),
            "{rendered}"
        );
        assert!(
            rendered.contains("[image: Logo] (assets/logo.png)"),
            "{rendered}"
        );
        assert!(rendered.contains("note[^1]"), "{rendered}");
        assert!(rendered.contains("↳ 1: Footnote body"), "{rendered}");
        assert!(rendered.contains("Footnote body with guide (https://example.com/guide)"));
        assert!(!rendered.contains("[guide]:"), "{rendered}");
        assert!(!rendered.contains("[img]:"), "{rendered}");
        let docs = flat.iter().find(|span| span.content == "Read").unwrap();
        assert!(docs.style.add_modifier.contains(Modifier::UNDERLINED));
        let note = flat.iter().find(|span| span.content == "[^1]").unwrap();
        assert!(note.style.add_modifier.contains(Modifier::UNDERLINED));
    }

    #[test]
    fn reference_definitions_in_fences_and_indented_code_remain_literal() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "```md\n[guide]: https://example.com/hidden\n```\n\n    [guide]: https://example.com/indented\n\n[guide]".to_owned(),
            ),
        });
        let rendered = plain(lines(&state, 120));
        assert!(
            rendered.contains("[guide]: https://example.com/hidden"),
            "{rendered}"
        );
        assert!(
            rendered.contains("[guide]: https://example.com/indented"),
            "{rendered}"
        );
        assert!(!rendered.contains("guide (https://"), "{rendered}");
    }

    #[test]
    fn renders_inline_and_display_math_with_currency_fallback() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(
                "Euler $e^{i\\pi}+1=0$ and $$x+y$$.\n\n$$\na^2 + b^2 = c^2\n$$\n\nPrice: $5 and $10.".to_owned(),
            ),
        });
        let rendered = plain(lines(&state, 120));
        assert!(rendered.contains("∑ e^{i\\pi}+1=0"), "{rendered}");
        assert!(rendered.contains("∑ x+y"), "{rendered}");
        assert!(rendered.contains("┌─ math"), "{rendered}");
        assert!(rendered.contains("a^2 + b^2 = c^2"), "{rendered}");
        assert!(rendered.contains("└─"), "{rendered}");
        assert!(rendered.contains("Price: $5 and $10."), "{rendered}");
        assert!(!rendered.contains("$$"), "{rendered}");
    }

    fn png_fixture(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([36, 90, 180, 255]));
        let mut encoded = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        encoded.into_inner()
    }

    fn image_state(workspace: &Path) -> AppState {
        let mut state = state();
        state.snapshot.workspace = workspace.to_string_lossy().into_owned();
        state.graphics = GraphicsProtocol::Kitty;
        state.terminal_cell_px = Some((8, 16));
        state
    }

    #[test]
    fn renders_local_markdown_image_and_reuses_cached_preview() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("diagram.png"), png_fixture(64, 64)).unwrap();
        let mut state = image_state(dir.path());
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("before\n![Diagram](diagram.png)\nafter".to_owned()),
        });

        let first = render_window_with_images(&state, 80, "-", 24, 0, true);
        assert_eq!(first.images.len(), 1);
        let placement = &first.images[0];
        let image_id = placement.preview.image_id;
        let payload = Arc::clone(&placement.preview.payload);
        let dimensions = (placement.preview.columns, placement.preview.rows);
        assert_eq!(placement.preview.protocol, GraphicsProtocol::Kitty);
        assert!(dimensions.0 > 0 && dimensions.0 <= 32);
        assert!(dimensions.1 > 0 && dimensions.1 <= 8);
        assert!(placement.row as usize + dimensions.1 as usize <= first.lines.len());
        let rendered = plain(first.lines);
        assert!(
            rendered.contains("[image: Diagram] (diagram.png)"),
            "{rendered}"
        );

        let second = render_window_with_images(&state, 80, "-", 24, 0, true);
        assert_eq!(second.images.len(), 1);
        assert_eq!(second.images[0].preview.image_id, image_id);
        assert_eq!(
            (
                second.images[0].preview.columns,
                second.images[0].preview.rows
            ),
            dimensions
        );
        assert!(Arc::ptr_eq(&second.images[0].preview.payload, &payload));
    }

    #[test]
    fn rejects_markdown_images_outside_the_workspace() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let outside = root.path().join("outside.png");
        std::fs::write(&outside, png_fixture(32, 32)).unwrap();
        let destination = outside.to_string_lossy().replace('\\', "/");
        let mut state = image_state(&workspace);
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant(format!("![outside](<{destination}>)")),
        });

        let window = render_window_with_images(&state, 80, "-", 24, 0, true);
        assert!(window.images.is_empty());
        let rendered = plain(window.lines);
        assert!(rendered.contains("[image: outside]"), "{rendered}");
    }

    #[test]
    fn renders_only_successful_view_image_tool_results() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("diagram.png"), png_fixture(48, 48)).unwrap();
        let mut state = image_state(dir.path());
        state.items.push(ChatItem {
            kind: ChatItemKind::Tool(ToolCell {
                call_id: "view-1".to_owned(),
                name: "view_image".to_owned(),
                args: "{}".to_owned(),
                summary: "viewed image diagram.png".to_owned(),
                output: r#"{"path":"diagram.png","media_type":"image/png"}"#.to_owned(),
                diff: None,
                status: ToolStatus::Ok,
                expanded: false,
            }),
        });

        let ok = render_window_with_images(&state, 80, "-", 24, 0, true);
        assert_eq!(ok.images.len(), 1);
        assert_eq!(ok.images[0].preview.protocol, GraphicsProtocol::Kitty);

        if let ChatItemKind::Tool(tool) = &mut state.items[0].kind {
            tool.status = ToolStatus::Failed;
        }
        let failed = render_window_with_images(&state, 80, "-", 24, 0, true);
        assert!(failed.images.is_empty());
    }

    #[test]
    fn raw_output_does_not_emit_markdown_image_placements() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("diagram.png"), png_fixture(32, 32)).unwrap();
        let mut state = image_state(dir.path());
        state.raw_output = true;
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("![Diagram](diagram.png)".to_owned()),
        });

        let window = render_window_with_images(&state, 80, "-", 24, 0, true);
        assert!(window.images.is_empty());
    }

    #[test]
    fn renders_mermaid_as_explicit_text_fallback() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("```mermaid\ngraph TD\nA-->B\n```".to_owned()),
        });
        let rendered = plain(lines(&state, 100));
        assert!(
            rendered.contains("┌─ mermaid · text fallback"),
            "{rendered}"
        );
        assert!(rendered.contains("graph TD"), "{rendered}");
        assert!(rendered.contains("A-->B"), "{rendered}");
        assert!(rendered.contains("└─"), "{rendered}");
    }
}
