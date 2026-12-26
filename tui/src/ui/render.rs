use super::components::{
    ListRow, SelectionView, centered_rect, clear_and_block, render_centered_message, render_footer,
    render_selection, truncate_to_width,
};
use super::empty_state::{MAX_STAGE_COLUMNS, MIN_STAGE_COLUMNS, MIN_STAGE_ROWS, STAGE_ROWS};
use super::transcript;
use super::{FrameContext, HitMap, HitTarget, ImagePlacement, Presentation};
use crate::app::{
    AppState, ApprovalModal, ConfirmModal, ConnectionState, HistorySearchStatus, Modal, Overlay,
    OverlayKind, PermissionModal, Popup, PromptModal, SessionPickerFocus, TerminalPane,
    UserInputModal,
};
use crate::motion::{loading_glyph, shimmer_spans};
use crate::protocol::SessionSort;
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Clear, Paragraph};
use std::ops::Range;
use std::sync::Arc;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const MIN_WIDTH: u16 = 24;
const MIN_HEIGHT: u16 = 7;
const MAX_COMPOSER_ROWS: usize = 6;
const MAX_POPUP_ROWS: usize = 8;

pub fn render(frame: &mut Frame, state: &AppState, ctx: &FrameContext<'_>) -> Presentation {
    ctx.requester.begin_frame(ctx.elapsed);
    let area = frame.area();
    let theme = ctx.profile.adapt_theme(&state.theme);
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    frame.render_widget(Block::default().style(background), area);
    if !ctx.focused {
        ctx.requester.clear_pending();
    }
    let effective = FrameContext {
        elapsed: ctx.elapsed,
        mode: if ctx.focused {
            ctx.mode
        } else {
            crate::motion::MotionMode::Reduced
        },
        requester: ctx.requester,
        profile: ctx.profile,
        focused: ctx.focused,
    };
    let mut hit = HitMap::default();
    let mut image_placements = Vec::new();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        state.empty_state_animation.borrow_mut().pause();
        render_too_small(frame, area, &theme, background);
    } else {
        if let Some(overlay) = &state.overlay {
            state.empty_state_animation.borrow_mut().pause();
            render_overlay(frame, area, &theme, overlay, state, &effective, &mut hit);
        } else {
            render_main(
                frame,
                area,
                &theme,
                state,
                &effective,
                &mut hit,
                &mut image_placements,
            );
        }
        if let Some(modal) = state.modals.front() {
            hit.add(area, HitTarget::ModalBackdrop);
            render_modal(
                frame,
                area,
                &theme,
                modal,
                state.modals.len().saturating_sub(1),
                &effective,
                &mut hit,
            );
        }
    }
    Presentation {
        hit_map: hit,
        next_frame: ctx.requester.next_deadline(),
        image_placements,
    }
}

fn render_too_small(frame: &mut Frame, area: Rect, theme: &Theme, background: Style) {
    if area.height == 0 {
        return;
    }
    let first_y = area.y + area.height.saturating_sub(2) / 2;
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "Terminal too small",
            Style::default()
                .fg(theme.warning)
                .add_modifier(Modifier::BOLD),
        )))
        .alignment(Alignment::Center)
        .style(background),
        Rect::new(area.x, first_y, area.width, 1),
    );
    if area.height > 2 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("need {MIN_WIDTH} x {MIN_HEIGHT}"),
                Style::default().fg(theme.muted),
            )))
            .alignment(Alignment::Center)
            .style(background),
            Rect::new(area.x, first_y + 1, area.width, 1),
        );
    }
}

fn render_main(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &AppState,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
    images: &mut Vec<ImagePlacement>,
) {
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    let body = render_session_header(frame, area, theme, state);
    if body.height == 0 {
        return;
    }

    let pending_startup = state.startup.is_loading(ctx.elapsed);
    let startup_loading = pending_startup
        && state.items.is_empty()
        && !state.turn_starting
        && state.active_turn.is_none();
    if pending_startup && !startup_loading {
        state.finish_startup();
    } else if !pending_startup {
        state.empty_state_animation.borrow_mut().dismiss();
    }

    let editor = layout_editor(
        &state.composer.text,
        state.composer.cursor,
        body.width.saturating_sub(4).max(4) as usize,
        MAX_COMPOSER_ROWS,
    );
    let attachments = state.pending_attachments.len().min(4);
    let preview_rows = preview_strip_height(state, body.width);
    let queue_rows = usize::from(!state.queue.is_empty());
    let desired_composer = editor.visible_rows + attachments + preview_rows + queue_rows;
    let footer_height = 1u16;
    let available_above_footer = body.height.saturating_sub(footer_height);
    let composer_height = (desired_composer as u16).clamp(1, available_above_footer.max(1));
    let composer_y = body.y + available_above_footer.saturating_sub(composer_height);
    let composer_area = Rect::new(body.x, composer_y, body.width, composer_height);

    let working = state.active_turn.is_some() || state.turn_starting;
    let working_height = u16::from(working && composer_y > body.y);
    let working_y = composer_y.saturating_sub(working_height);
    let working_area = Rect::new(body.x, working_y, body.width, working_height);

    let popup_height = state.popup.as_ref().map_or(0, |popup| {
        ((popup.items.len().min(MAX_POPUP_ROWS) + 2) as u16).min(working_y.saturating_sub(body.y))
    });
    let popup_y = working_y.saturating_sub(popup_height);
    let popup_area = Rect::new(body.x, popup_y, body.width, popup_height);

    let transcript_bottom = popup_y;
    let transcript_area = Rect::new(
        body.x,
        body.y,
        body.width,
        transcript_bottom.saturating_sub(body.y),
    );
    hit.add(transcript_area, HitTarget::Transcript);
    frame.render_widget(Clear, transcript_area);
    frame.render_widget(Block::default().style(background), transcript_area);
    if startup_loading {
        render_startup_logo(frame, transcript_area, state, ctx, hit);
    } else if !state.items.is_empty() {
        state.empty_state_animation.borrow_mut().dismiss();
        render_transcript(frame, transcript_area, theme, state, ctx, images);
    }

    if let Some(popup) = &state.popup {
        if popup_area.height >= 3 {
            render_popup(frame, popup_area, theme, popup, ctx, hit);
        }
    }
    if working && working_area.height > 0 {
        render_working(frame, working_area, theme, state, ctx);
    }
    render_composer(
        frame,
        composer_area,
        theme,
        state,
        &editor,
        attachments,
        preview_rows,
        queue_rows,
        ctx,
        hit,
        images,
    );
    render_main_footer(
        frame,
        Rect::new(body.x, body.y + body.height - 1, body.width, 1),
        theme,
        state,
        ctx,
        background,
        startup_loading,
    );
}

fn render_session_header(frame: &mut Frame, area: Rect, theme: &Theme, state: &AppState) -> Rect {
    const HEADER_ROWS: u16 = 3;
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    if area.height > 1 {
        let title = Line::from(vec![
            Span::styled("  >_ ", Style::default().fg(theme.accent)),
            Span::styled(
                "KL",
                Style::default()
                    .fg(theme.foreground)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" (v{})", env!("CARGO_PKG_VERSION")),
                Style::default().fg(theme.muted),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(title).style(background),
            Rect::new(area.x, area.y + 1, area.width, 1),
        );
    }
    if area.height > 2 {
        let directory = transcript::compact_path(
            &state.snapshot.workspace,
            area.width.saturating_sub(5) as usize,
        );
        let line = if directory.is_empty() {
            Line::default()
        } else {
            Line::from(Span::styled(
                format!("     {directory}"),
                Style::default().fg(theme.muted),
            ))
        };
        frame.render_widget(
            Paragraph::new(line).style(background),
            Rect::new(area.x, area.y + 2, area.width, 1),
        );
    }
    let height = HEADER_ROWS.min(area.height);
    Rect::new(
        area.x,
        area.y + height,
        area.width,
        area.height.saturating_sub(height),
    )
}

fn render_startup_logo(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    if let Some(deadline) = state.startup.wake_deadline(ctx.elapsed) {
        let remaining = deadline.saturating_sub(ctx.elapsed);
        if !remaining.is_zero() {
            ctx.requester.schedule_in(remaining);
        }
    }
    if area.width < MIN_STAGE_COLUMNS || area.height < MIN_STAGE_ROWS {
        return;
    }
    let preferred_width = if area.height >= 30 {
        MAX_STAGE_COLUMNS
    } else {
        44
    };
    let max_width_for_height = area.height.saturating_mul(MAX_STAGE_COLUMNS) / STAGE_ROWS;
    let width = area
        .width
        .saturating_sub(4)
        .min(preferred_width)
        .min(max_width_for_height);
    let height = width.saturating_mul(STAGE_ROWS) / MAX_STAGE_COLUMNS;
    if width < MIN_STAGE_COLUMNS || height < MIN_STAGE_ROWS {
        return;
    }
    let stage = Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    );
    state
        .empty_state_animation
        .borrow_mut()
        .render_in(frame, stage, &state.theme, ctx);
    hit.add(stage, HitTarget::EmptyLogo);
}
fn render_transcript(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &AppState,
    ctx: &FrameContext<'_>,
    images: &mut Vec<ImagePlacement>,
) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let spinner = loading_glyph(ctx.elapsed, ctx.mode, ctx.requester);
    let window = transcript::render_window_with_images(
        state,
        area.width as usize,
        spinner,
        area.height as usize,
        state.scroll,
        state.follow,
    );
    let background = Style::default().bg(theme.background);
    frame.render_widget(
        Paragraph::new(Text::from(window.lines)).style(background),
        area,
    );
    let x = area.x.saturating_add(2);
    let max_width = area.width.saturating_sub(2);
    for image in window.images {
        if image.preview.columns == 0
            || image.preview.rows == 0
            || image.preview.columns > max_width
            || image.row.saturating_add(image.preview.rows) > area.height
        {
            continue;
        }
        images.push(ImagePlacement {
            image_id: image.preview.image_id,
            area: Rect::new(
                x,
                area.y.saturating_add(image.row),
                image.preview.columns,
                image.preview.rows,
            ),
            protocol: image.preview.protocol,
            payload: Arc::clone(&image.preview.payload),
        });
    }
}

fn render_working(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &AppState,
    ctx: &FrameContext<'_>,
) {
    let spinner = loading_glyph(ctx.elapsed, ctx.mode, ctx.requester);
    let label = if state.active_turn.is_some() {
        "Working"
    } else {
        "Starting turn"
    };
    let label_spans = shimmer_spans(
        label,
        ctx.elapsed,
        ctx.mode,
        Style::default().fg(theme.accent),
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD),
        ctx.requester,
    );
    let mut spans = vec![Span::styled(
        format!(" {spinner} "),
        Style::default().fg(theme.accent),
    )];
    spans.extend(label_spans);
    if !state.queue.is_empty() {
        spans.push(Span::styled(
            format!("  · {} queued", state.queue.len()),
            Style::default().fg(theme.muted),
        ));
    }
    let suffix = if state.active_turn.is_some() {
        "Enter steer · Tab queue · Esc interrupt"
    } else {
        ""
    };
    if !suffix.is_empty() && area.width as usize > spans_width(&spans) + suffix.width() + 2 {
        spans.push(Span::styled(
            format!(
                "{}{}",
                " ".repeat(area.width as usize - spans_width(&spans) - suffix.width()),
                suffix
            ),
            Style::default().fg(theme.muted),
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(theme.background)),
        area,
    );
}
#[derive(Default)]
struct EditorRow {
    glyphs: Vec<(char, usize)>,
    end_byte: usize,
}

struct EditorLayout {
    rows: Vec<EditorRow>,
    cursor_row: usize,
    cursor_col: usize,
    start_row: usize,
    visible_rows: usize,
    text_width: usize,
}

fn layout_editor(text: &str, cursor: usize, width: usize, max_rows: usize) -> EditorLayout {
    let text_width = width.max(1);
    let mut rows = vec![EditorRow::default()];
    let mut row_width = 0usize;
    let mut cursor_position = None;
    for (byte_index, ch) in text.char_indices() {
        if ch == '\n' {
            if byte_index == cursor {
                cursor_position = Some((rows.len() - 1, row_width));
            }
            if let Some(row) = rows.last_mut() {
                row.end_byte = byte_index;
            }
            rows.push(EditorRow::default());
            row_width = 0;
            continue;
        }
        let display = if ch == '\t' { "    " } else { "" };
        let glyph_width = if ch == '\t' {
            4
        } else {
            UnicodeWidthChar::width(ch).unwrap_or(1)
        };
        if row_width > 0 && row_width + glyph_width > text_width {
            if let Some(row) = rows.last_mut() {
                row.end_byte = byte_index;
            }
            rows.push(EditorRow::default());
            row_width = 0;
        }
        if byte_index == cursor {
            cursor_position = Some((rows.len() - 1, row_width));
        }
        if let Some(row) = rows.last_mut() {
            if ch == '\t' {
                row.glyphs
                    .extend(display.chars().map(|space| (space, byte_index)));
            } else {
                row.glyphs.push((ch, byte_index));
            }
        }
        row_width += glyph_width;
    }
    if let Some(row) = rows.last_mut() {
        row.end_byte = text.len();
    }
    if cursor == text.len() {
        cursor_position = Some((rows.len() - 1, row_width));
    }
    let (cursor_row, cursor_col) = cursor_position.unwrap_or((rows.len() - 1, row_width));
    let max_rows = max_rows.max(1);
    let visible_rows = rows.len().min(max_rows);
    let start_row = if cursor_row >= visible_rows {
        cursor_row + 1 - visible_rows
    } else {
        0
    };
    EditorLayout {
        rows,
        cursor_row,
        cursor_col,
        start_row,
        visible_rows,
        text_width,
    }
}

fn preview_strip_height(state: &AppState, width: u16) -> usize {
    let max_rows = state
        .pending_attachments
        .iter()
        .take(4)
        .filter_map(|attachment| attachment.preview.as_ref())
        .filter(|preview| {
            preview.columns > 0 && preview.rows > 0 && preview.columns.saturating_add(4) <= width
        })
        .map(|preview| usize::from(preview.rows))
        .max()
        .unwrap_or(0);
    if max_rows > 0 { max_rows + 1 } else { 0 }
}

#[allow(clippy::too_many_arguments)]
fn render_composer(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &AppState,
    editor: &EditorLayout,
    attachments: usize,
    preview_rows: usize,
    queue_rows: usize,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
    images: &mut Vec<ImagePlacement>,
) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    let editor_rows = editor.visible_rows.min(area.height as usize);
    let mut spare = area.height as usize - editor_rows;
    let full_previews = attachments + preview_rows + queue_rows <= spare;
    let shown_attachments = attachments.min(spare);
    let mut y = area.y;
    if shown_attachments > 0 {
        let spinner = loading_glyph(ctx.elapsed, ctx.mode, ctx.requester);
        for attachment in state.pending_attachments.iter().take(shown_attachments) {
            let mark = if attachment.uploading { spinner } else { "•" };
            let label = format!(
                " {mark} {}  {}  {}",
                attachment.name,
                attachment.media_type,
                format_bytes(attachment.byte_len)
            );
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate_to_width(&label, area.width as usize),
                    Style::default().fg(if attachment.uploading {
                        theme.warning
                    } else {
                        theme.muted
                    }),
                )))
                .style(background),
                Rect::new(area.x, y, area.width, 1),
            );
            y = y.saturating_add(1);
            spare -= 1;
        }
    }
    if full_previews && preview_rows > 0 && spare >= preview_rows {
        let strip_height = preview_rows.saturating_sub(1);
        frame.render_widget(
            Block::default().style(background),
            Rect::new(area.x, y, area.width, strip_height as u16),
        );
        let mut x = area.x.saturating_add(2);
        let right = area.x.saturating_add(area.width);
        for attachment in state.pending_attachments.iter().take(4) {
            let Some(preview) = attachment.preview.as_ref() else {
                continue;
            };
            if preview.columns == 0
                || preview.rows == 0
                || x.saturating_add(preview.columns) > right
            {
                continue;
            }
            let image_area = Rect::new(x, y, preview.columns, preview.rows);
            frame.render_widget(Block::default().style(background), image_area);
            images.push(ImagePlacement {
                image_id: preview.image_id,
                area: image_area,
                protocol: preview.protocol,
                payload: Arc::clone(&preview.payload),
            });
            x = x.saturating_add(preview.columns).saturating_add(1);
        }
        y = y.saturating_add(preview_rows as u16);
        spare -= preview_rows;
    }
    let shown_queue = queue_rows.min(spare);
    if shown_queue > 0 {
        let queued = format!("  {} queued", state.queue.len());
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate_to_width(&queued, area.width as usize),
                Style::default().fg(theme.warning),
            )))
            .style(background),
            Rect::new(area.x, y, area.width, 1),
        );
        y = y.saturating_add(1);
    }
    let editor_y = y;
    let prompt_x = area.x.saturating_add(1);
    let content_x = prompt_x.saturating_add(2);
    let content_width = area.width.saturating_sub(4).max(1);
    let prompt = if ctx.profile.unicode { "›" } else { ">" };
    let highlight_ranges = if state.history_search.is_some() {
        state.history_search_highlight_ranges()
    } else {
        state.vim_search_highlight_ranges()
    };
    let normal_style = Style::default().fg(theme.foreground);
    let highlight_style = Style::default()
        .fg(theme.accent)
        .bg(theme.selection)
        .add_modifier(Modifier::BOLD);
    let last_row = (editor.start_row + editor_rows).min(editor.rows.len());
    for (visible_index, row_index) in (editor.start_row..last_row).enumerate() {
        let row = &editor.rows[row_index];
        let row_y = editor_y.saturating_add(visible_index as u16);
        let prefix = if row_index == 0 { prompt } else { " " };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!(" {prefix} "),
                Style::default()
                    .fg(if row_index == 0 {
                        theme.accent
                    } else {
                        theme.background
                    })
                    .add_modifier(Modifier::BOLD),
            )))
            .style(background),
            Rect::new(area.x, row_y, 3.min(area.width), 1),
        );
        if state.composer.text.is_empty() && row_index == 0 {
            let placeholder = truncate_to_width(
                "Ask KL to inspect, edit, or test your code.",
                content_width as usize,
            );
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    placeholder,
                    Style::default().fg(theme.muted).add_modifier(Modifier::DIM),
                )))
                .style(background),
                Rect::new(content_x, row_y, content_width, 1),
            );
            hit.add(
                Rect::new(content_x, row_y, 1, 1),
                HitTarget::ComposerCell(0),
            );
            continue;
        }
        if highlight_ranges.is_empty() {
            let rendered = row.glyphs.iter().map(|(ch, _)| *ch).collect::<String>();
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(rendered, normal_style))).style(background),
                Rect::new(content_x, row_y, content_width, 1),
            );
        } else {
            let mut spans = Vec::new();
            let mut run = String::new();
            let mut run_highlighted = false;
            for (ch, byte_index) in &row.glyphs {
                let end = byte_index.saturating_add(ch.len_utf8());
                let highlighted = highlight_ranges
                    .iter()
                    .any(|(start, range_end)| *byte_index >= *start && end <= *range_end);
                if !run.is_empty() && highlighted != run_highlighted {
                    spans.push(Span::styled(
                        std::mem::take(&mut run),
                        if run_highlighted {
                            highlight_style
                        } else {
                            normal_style
                        },
                    ));
                }
                run_highlighted = highlighted;
                run.push(*ch);
            }
            if !run.is_empty() {
                spans.push(Span::styled(
                    run,
                    if run_highlighted {
                        highlight_style
                    } else {
                        normal_style
                    },
                ));
            }
            frame.render_widget(
                Paragraph::new(Line::from(spans)).style(background),
                Rect::new(content_x, row_y, content_width, 1),
            );
        }
        let mut column = 0usize;
        for (ch, byte_index) in &row.glyphs {
            let cell_width = UnicodeWidthChar::width(*ch).unwrap_or(0);
            if cell_width == 0 {
                continue;
            }
            if column.saturating_add(cell_width) > content_width as usize {
                break;
            }
            hit.add(
                Rect::new(
                    content_x.saturating_add(column as u16),
                    row_y,
                    cell_width as u16,
                    1,
                ),
                HitTarget::ComposerCell(*byte_index),
            );
            column += cell_width;
        }
        if column <= content_width as usize {
            hit.add(
                Rect::new(content_x.saturating_add(column as u16), row_y, 1, 1),
                HitTarget::ComposerCell(row.end_byte),
            );
        }
    }
    hit.add(area, HitTarget::Composer);
    if ctx.focused
        && state.history_search.is_none()
        && state.vim_search.is_none()
        && editor.cursor_row >= editor.start_row
    {
        let cursor_y = editor_y.saturating_add((editor.cursor_row - editor.start_row) as u16);
        let max_x = area.x + area.width.saturating_sub(1);
        let cursor_x = content_x
            .saturating_add(editor.cursor_col.min(editor.text_width) as u16)
            .min(max_x);
        frame.set_cursor_position((cursor_x, cursor_y.min(area.y + area.height - 1)));
    }
}

fn render_popup(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    popup: &Popup,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    frame.render_widget(Clear, area);
    let title = match popup.kind {
        crate::app::PopupKind::Command => " Commands ",
        crate::app::PopupKind::File => " Files ",
    };
    let block = super::components::modal_block(title, theme, theme.accent);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || popup.items.is_empty() {
        return;
    }
    let selected = popup.selected.min(popup.items.len() - 1);
    let viewport = inner.height as usize;
    let start = selected
        .saturating_sub(viewport.saturating_sub(1) / 2)
        .min(popup.items.len().saturating_sub(viewport));
    let background = Style::default().bg(theme.background);
    for (offset, index) in (start..popup.items.len()).take(viewport).enumerate() {
        let item = &popup.items[index];
        let is_selected = index == selected;
        let row_y = inner.y + offset as u16;
        let prefix = if is_selected { "› " } else { "  " };
        let style = if is_selected {
            Style::default()
                .fg(theme.accent)
                .bg(theme.selection)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.foreground)
        };
        let budget = inner.width as usize;
        let mut label = truncate_to_width(&item.label, budget.saturating_sub(2));
        let desc_room = budget.saturating_sub(prefix.width() + label.width() + 2);
        if desc_room >= 8 && !item.description.is_empty() {
            let short = truncate_to_width(item.description.trim(), desc_room);
            label = format!("{label}  {short}");
        }
        let mut spans = vec![
            Span::styled(prefix, style),
            Span::styled(label.clone(), style),
        ];
        let used = prefix.width() + label.width();
        if is_selected && used < budget {
            spans.push(Span::styled(
                " ".repeat(budget - used),
                Style::default().bg(theme.selection),
            ));
        }
        frame.render_widget(
            Paragraph::new(Line::from(spans)).style(if is_selected {
                background.bg(theme.selection)
            } else {
                background
            }),
            Rect::new(inner.x, row_y, inner.width, 1),
        );
        hit.add(
            Rect::new(inner.x, row_y, inner.width, 1),
            HitTarget::PopupRow(index),
        );
    }
    let _ = ctx;
}

fn render_main_footer(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &AppState,
    ctx: &FrameContext<'_>,
    background: Style,
    startup_loading: bool,
) {
    let separator = if ctx.profile.unicode { " · " } else { " | " };
    let compact = area.width < 110;
    let search = state.history_search.as_ref();
    let vim_search = state.vim_search.as_ref();
    let left = if let Some(vim) = vim_search {
        format!("{}{}", if vim.forward { "/" } else { "?" }, vim.query)
    } else if let Some(search) = search {
        let query = search.display_query();
        match search.status {
            HistorySearchStatus::Idle => format!("reverse-i-search: {query}"),
            HistorySearchStatus::Match => {
                format!("reverse-i-search: {query}  enter accept{separator}esc cancel")
            }
            HistorySearchStatus::NoMatch => {
                format!("reverse-i-search: {query}  no match{separator}esc cancel")
            }
        }
    } else if !state.follow && state.scroll > 0 {
        let arrow = if ctx.profile.unicode { "↑" } else { "^" };
        format!("{arrow} {} lines  {separator}esc resume", state.scroll)
    } else if state.backtrack.primed {
        if compact {
            "esc again: history".to_owned()
        } else {
            format!("esc again: history{separator}← agents{separator}? shortcuts")
        }
    } else if state.composer.text.is_empty() {
        if compact {
            format!("? shortcuts{separator}/ commands")
        } else {
            format!("← agents{separator}? shortcuts{separator}/ commands{separator}@ files")
        }
    } else if compact {
        format!("enter send{separator}shift+enter newline")
    } else {
        format!("enter send/steer{separator}tab queue/complete{separator}shift+enter newline")
    };
    let right = if startup_loading || search.is_some() || vim_search.is_some() {
        String::new()
    } else {
        let connection = match state.connection {
            ConnectionState::Connected => String::new(),
            ConnectionState::Reconnecting => {
                if ctx.profile.unicode {
                    "● reconnecting  ".to_owned()
                } else {
                    "~ reconnecting  ".to_owned()
                }
            }
            ConnectionState::Disconnected => {
                if ctx.profile.unicode {
                    "● disconnected  ".to_owned()
                } else {
                    "x disconnected  ".to_owned()
                }
            }
        };
        format!("{connection}{}", state.status_summary())
    };
    render_footer(frame, area, theme, &left, &right, background);
    if let (Some(vim), true) = (vim_search, ctx.focused) {
        let prefix = if vim.forward { "/" } else { "?" };
        let before_cursor = vim.query.get(..vim.cursor).unwrap_or(&vim.query);
        let offset =
            UnicodeWidthStr::width(prefix).saturating_add(UnicodeWidthStr::width(before_cursor));
        let x = area
            .x
            .saturating_add(offset.min(area.width.saturating_sub(1) as usize) as u16);
        frame.set_cursor_position((x, area.y));
    } else if let (Some(search), true) = (search, ctx.focused) {
        let query = search.display_query();
        let offset = UnicodeWidthStr::width("reverse-i-search: ")
            .saturating_add(UnicodeWidthStr::width(query.as_str()));
        let x = area
            .x
            .saturating_add(offset.min(area.width.saturating_sub(1) as usize) as u16);
        frame.set_cursor_position((x, area.y));
    }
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

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|span| span.content.width()).sum()
}
fn render_overlay(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    overlay: &Overlay,
    state: &AppState,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    frame.render_widget(Block::default().style(background), area);
    hit.add(area, HitTarget::Overlay);
    if overlay.kind == OverlayKind::Terminal {
        if let Some(pane) = &overlay.terminal {
            render_terminal_pane(frame, area, theme, overlay, pane, ctx, hit);
            return;
        }
    }
    if matches!(
        overlay.kind,
        OverlayKind::Transcript | OverlayKind::Diff | OverlayKind::Recap
    ) {
        if let Some(transcript) = &overlay.transcript {
            render_pager(frame, area, theme, overlay, transcript, state, ctx, hit);
            return;
        }
    }
    let rows = overlay
        .items
        .iter()
        .map(|item| {
            let checked = match overlay.kind {
                OverlayKind::Plugins => item
                    .data
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool),
                OverlayKind::Permissions => item
                    .data
                    .get("mode")
                    .and_then(serde_json::Value::as_str)
                    .map(|mode| mode == state.permission.as_str()),
                OverlayKind::Skills => item
                    .data
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool),
                OverlayKind::StatusLine | OverlayKind::TerminalTitle => item
                    .data
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool),
                OverlayKind::TuiMode => item
                    .data
                    .get("current")
                    .and_then(serde_json::Value::as_bool),
                _ => None,
            };
            ListRow {
                label: &item.label,
                description: &item.detail,
                checked,
            }
        })
        .collect::<Vec<_>>();
    let picker = overlay.picker.as_ref();
    let picker_subtitle = picker.map(|picker| {
        let sort = match picker.sort {
            SessionSort::Updated => "updated",
            SessionSort::Created => "created",
            SessionSort::Title => "title",
            SessionSort::Messages => "messages",
        };
        if picker.mode == crate::app::SessionPickerMode::AgentCenter {
            let loaded = overlay
                .items
                .iter()
                .filter(|item| item.data.get("session_id").is_some())
                .count();
            return format!(
                "group: {}  ·  status: {}  ·  sort: {sort}  ·  hidden: {}  ·  {loaded} shown",
                picker.grouping.label(),
                picker.status_filter.label(),
                if picker.include_hidden { "on" } else { "off" }
            );
        }
        format!(
            "focus: {}  ·  sort: {sort}  ·  scope: {}  ·  workspace: {}  ·  {} loaded",
            picker.focus.label(),
            picker.archive.label(),
            if picker.workspace_only {
                "current"
            } else {
                "all"
            },
            overlay.items.len()
        )
    });
    let search_subtitle = overlay.search.as_ref().map(|search| {
        if search.editing {
            return "Type a query and press Enter to search conversation text.".to_owned();
        }
        let scope = format!(
            "{} · {} · {} match(es)",
            if search.workspace_only {
                "current workspace"
            } else {
                "all workspaces"
            },
            if search.archived_only {
                "archived"
            } else {
                "active"
            },
            overlay.items.len()
        );
        match search.status.as_deref() {
            Some(status) => format!("{status} · {scope}"),
            None => format!("Search conversation text · {scope}"),
        }
    });
    let is_history = overlay.kind == OverlayKind::History;
    let is_search = overlay.kind == OverlayKind::SessionSearch;
    let filter = if is_history || is_search {
        Some(overlay.filter.as_str())
    } else if let Some(picker) = picker {
        if picker.mode == crate::app::SessionPickerMode::AgentCenter {
            (picker.focus == SessionPickerFocus::Search || !overlay.filter.is_empty())
                .then_some(overlay.filter.as_str())
        } else {
            Some(overlay.filter.as_str())
        }
    } else {
        None
    };
    let filter_cursor = if is_history
        || is_search
        || picker.is_some_and(|picker| picker.focus == SessionPickerFocus::Search)
    {
        Some(overlay.filter_cursor)
    } else {
        None
    };
    let title = if picker.is_some() {
        format!("KL  /  {}", overlay.title)
    } else {
        format!("KL  /  {}", overlay.kind.title())
    };
    let subtitle = if let Some(subtitle) = picker_subtitle.as_deref() {
        Some(subtitle)
    } else if let Some(subtitle) = search_subtitle.as_deref() {
        Some(subtitle)
    } else {
        match overlay.kind {
            OverlayKind::History => {
                Some("Type to search prompts across sessions; Enter inserts the selected prompt.")
            }
            OverlayKind::Permissions => Some("Choose the approval mode used for subsequent turns."),
            OverlayKind::StatusLine => Some("Choose which items appear in the bottom status line."),
            OverlayKind::TerminalTitle => {
                Some("Choose which items appear in the terminal window title.")
            }
            _ if overlay.loading => Some("Loading from KL Core…"),
            _ => None,
        }
    };
    let footer = if overlay.footer.trim().is_empty() {
        default_overlay_footer(overlay.kind)
    } else {
        overlay.footer.as_str()
    };
    let empty = if is_search {
        if overlay.search.as_ref().is_some_and(|search| search.editing) {
            "Type a query and press Enter".to_owned()
        } else {
            "No matching messages".to_owned()
        }
    } else if overlay.kind == OverlayKind::AgentCenter {
        "No sessions match the current filter".to_owned()
    } else {
        format!("No {} available", overlay.kind.title().to_ascii_lowercase())
    };
    let view = SelectionView {
        title: &title,
        subtitle,
        filter,
        filter_cursor,
        rows: &rows,
        selected: overlay.selected,
        loading: overlay.loading,
        detail: overlay.detail.as_deref(),
        footer,
        empty: &empty,
    };
    render_selection(frame, area, theme, &view, ctx, hit, HitTarget::OverlayItem);
}

#[allow(clippy::too_many_arguments)]
fn render_terminal_pane(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    overlay: &Overlay,
    pane: &TerminalPane,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    if area.height < 4 || area.width < 4 {
        return;
    }
    let pad = if area.width >= 40 { 2 } else { 1 };
    let x = area.x.saturating_add(pad);
    let width = area.width.saturating_sub(pad.saturating_mul(2)).max(1);
    let heading = "KL  /  Terminal";
    let status = match pane.info.exit_code {
        Some(code) => format!("{} ({code})", pane.info.status.as_str()),
        None => pane.info.status.as_str().to_owned(),
    };
    let meta = format!(
        "{} · {} · {}{}{}",
        pane.info.id,
        status,
        pane.info.command,
        if pane.truncated { " · truncated" } else { "" },
        if overlay.loading { " · syncing" } else { "" }
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                heading,
                Style::default()
                    .fg(theme.foreground)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "   {}",
                    truncate_to_width(&meta, width.saturating_sub(18) as usize)
                ),
                Style::default().fg(theme.muted),
            ),
        ]))
        .style(background),
        Rect::new(x, area.y, width, 1),
    );

    let footer_y = area.y + area.height - 1;
    let body_y = area.y.saturating_add(1);
    let body_height = footer_y.saturating_sub(body_y).max(1);
    let body = Rect::new(x, body_y, width, body_height);
    hit.add(body, HitTarget::Pager);
    frame.render_widget(Block::default().style(background), body);

    let screen = pane.screen();
    let (screen_rows, screen_cols) = screen.size();
    let visible_rows = body.height.min(screen_rows);
    let visible_cols = body.width.min(screen_cols);
    for row in 0..visible_rows {
        let spans = terminal_row_spans(screen, row, visible_cols, theme, ctx.profile);
        frame.render_widget(
            Paragraph::new(Line::from(spans)).style(background),
            Rect::new(body.x, body.y + row, body.width, 1),
        );
    }

    if pane.output.is_empty() {
        let empty = if overlay.loading {
            "Loading process output…"
        } else {
            "(no output yet)"
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                empty,
                Style::default().fg(theme.muted),
            )))
            .style(background),
            Rect::new(body.x, body.y, body.width, 1),
        );
    }
    if let Some(error) = pane.error.as_deref() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate_to_width(&format!("error: {error}"), body.width as usize),
                Style::default().fg(theme.error).bg(theme.background),
            )))
            .style(background),
            Rect::new(
                body.x,
                body.y + body.height.saturating_sub(1),
                body.width,
                1,
            ),
        );
    }

    let total = pane.max_scroll().saturating_add(usize::from(body.height));
    let top = pane.max_scroll().saturating_sub(pane.scroll);
    if total > usize::from(body.height) {
        let track = Rect::new(body.x, body.y, body.width.saturating_add(1), body.height);
        render_scrollbar(frame, track, total, top, theme);
    }
    if ctx.focused && !screen.hide_cursor() && screen.scrollback() == 0 {
        let (cursor_row, cursor_col) = screen.cursor_position();
        if cursor_row < visible_rows && cursor_col < visible_cols {
            frame.set_cursor_position((body.x + cursor_col, body.y + cursor_row));
        }
    }

    let footer = if overlay.footer.trim().is_empty() {
        pane.footer()
    } else {
        overlay.footer.as_str()
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width(footer, width as usize),
            Style::default().fg(theme.muted),
        )))
        .style(background),
        Rect::new(x, footer_y, width, 1),
    );
}

fn terminal_row_spans(
    screen: &vt100::Screen,
    row: u16,
    cols: u16,
    theme: &Theme,
    profile: &crate::terminal::TerminalProfile,
) -> Vec<Span<'static>> {
    let mut spans = Vec::with_capacity(usize::from(cols));
    for col in 0..cols {
        let Some(cell) = screen.cell(row, col) else {
            break;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let text = cell.contents();
        let text = if text.is_empty() {
            " ".to_owned()
        } else {
            text
        };
        spans.push(Span::styled(
            text,
            terminal_cell_style(cell, theme, profile),
        ));
    }
    spans
}

fn terminal_cell_style(
    cell: &vt100::Cell,
    theme: &Theme,
    profile: &crate::terminal::TerminalProfile,
) -> Style {
    let mut foreground = vt100_color(cell.fgcolor(), theme.foreground, profile);
    let mut background = vt100_color(cell.bgcolor(), theme.background, profile);
    if cell.inverse() {
        std::mem::swap(&mut foreground, &mut background);
    }
    let mut modifier = Modifier::empty();
    if cell.bold() {
        modifier |= Modifier::BOLD;
    }
    if cell.italic() {
        modifier |= Modifier::ITALIC;
    }
    if cell.underline() {
        modifier |= Modifier::UNDERLINED;
    }
    Style::default()
        .fg(foreground)
        .bg(background)
        .add_modifier(modifier)
}

fn vt100_color(
    color: vt100::Color,
    default: Color,
    profile: &crate::terminal::TerminalProfile,
) -> Color {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Idx(index) => profile.color(Color::Indexed(index)),
        vt100::Color::Rgb(red, green, blue) => profile.color(Color::Rgb(red, green, blue)),
    }
}

fn default_overlay_footer(kind: OverlayKind) -> &'static str {
    match kind {
        OverlayKind::Sessions => "↑↓ choose · enter switch · esc close",
        OverlayKind::AgentCenter => {
            "↑↓ move · enter resume · n new · / search · tab status · ctrl+g group · esc close"
        }
        OverlayKind::Models => "↑↓ choose · enter set default · esc close",
        OverlayKind::Providers => "↑↓ choose · enter edit key · a add · t toggle · esc close",
        OverlayKind::Permissions => "↑↓ choose · enter apply · esc close",
        OverlayKind::Memory => "↑↓ choose · enter inspect · w write · d delete · esc close",
        OverlayKind::Skills => "↑↓ choose · enter inspect · t enable/disable · esc close",
        OverlayKind::Plugins => "↑↓ choose · enter toggle · i install · r reload · esc close",
        OverlayKind::Mcp => {
            "↑↓ browse · enter details · s subscribe/unsubscribe · r reload · esc close"
        }
        OverlayKind::Agents => "↑↓ choose · enter select · esc close",
        OverlayKind::Subagents => {
            "↑↓ choose · enter switch · m message · x interrupt · c close · r refresh · esc close"
        }
        OverlayKind::Review => "↑↓ choose · enter inspect · r review · esc close",
        OverlayKind::Audit => "↑↓ choose · enter inspect · esc close",
        OverlayKind::Config => "↑↓ choose · enter inspect · esc close",
        OverlayKind::Status => "↑↓ choose · enter inspect · esc close",
        OverlayKind::Context => "↑↓ sources · enter inspect · r refresh · esc close",
        OverlayKind::Hooks => "↑↓ browse · enter inspect · r refresh · esc close",
        OverlayKind::Features => "↑↓ browse · r refresh · esc close",
        OverlayKind::Daemon => "↑↓ browse · r refresh · esc close",
        OverlayKind::Warnings => "↑↓ browse · r refresh · d dismiss retained · esc close",
        OverlayKind::Goal => "↑↓ choose · enter run · r refresh · esc close",
        OverlayKind::Ps => "↑↓ choose · enter terminal · r refresh · /stop stop all · esc close",
        OverlayKind::Terminal => {
            "Esc send · Ctrl+] back · Shift+↑↓ scroll · Ctrl+R resize · Ctrl+T stop"
        }
        OverlayKind::SessionSearch => {
            "↑↓ choose · enter switch · / edit · r rerun · w workspace · a archived · esc close"
        }
        OverlayKind::Worktree => {
            "↑↓ browse · enter inspect · n new · d remove · r refresh · esc close"
        }
        OverlayKind::Diff | OverlayKind::Recap => {
            "↑↓ scroll · / find · v select · y copy · esc close"
        }
        OverlayKind::Help => "↑↓ scroll · esc close",
        OverlayKind::Keymap => "↑↓ choose · esc close",
        OverlayKind::History => "↑↓ choose · type filter · enter use · esc close",
        OverlayKind::Copy => "↑↓ choose · enter copy · esc close",
        OverlayKind::Transcript => {
            "↑↓ move · m table/markdown · v select · y copy · / find · esc close"
        }
        OverlayKind::StatusLine | OverlayKind::TerminalTitle => {
            "↑↓ choose · space toggle · enter save · esc close"
        }
        OverlayKind::TuiMode => "↑↓ choose · enter save · esc close",
    }
}

#[allow(clippy::too_many_arguments)]
fn render_pager(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    overlay: &Overlay,
    transcript: &crate::app::TranscriptSelection,
    state: &AppState,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    if area.height < 3 || area.width < 4 {
        return;
    }
    let pad = if area.width >= 40 { 2 } else { 1 };
    let x = area.x.saturating_add(pad);
    let width = area.width.saturating_sub(pad.saturating_mul(2)).max(1);
    let heading = if overlay.title.is_empty() {
        "KL  /  Transcript".to_owned()
    } else if overlay.title.starts_with("KL  /") {
        overlay.title.clone()
    } else {
        format!("KL  /  {}", overlay.title)
    };
    let details = if transcript.detailed {
        " · details"
    } else {
        ""
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                heading,
                Style::default()
                    .fg(theme.foreground)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("   {} lines{details}", transcript.lines.len()),
                Style::default().fg(theme.muted),
            ),
        ]))
        .style(background),
        Rect::new(x, area.y, width, 1),
    );
    let footer_y = area.y + area.height - 1;
    let find_height = u16::from(transcript.find_input || !transcript.find_query.is_empty());
    let find_y = footer_y.saturating_sub(find_height);
    let body_y = area.y.saturating_add(1);
    let body_height = find_y.saturating_sub(body_y).max(1);
    state.transcript_page_height.set(body_height as usize);
    let body = Rect::new(x, body_y, width, body_height);
    state.transcript_text_x.set(body.x);
    hit.add(body, HitTarget::Pager);

    let max_top = transcript.lines.len().saturating_sub(body_height as usize);
    let mut scroll = transcript.scroll.min(max_top);
    if transcript.cursor < scroll {
        scroll = transcript.cursor;
    } else if transcript.cursor >= scroll + body_height as usize {
        scroll = transcript.cursor + 1 - body_height as usize;
    }
    scroll = scroll.min(max_top);
    let marked = transcript
        .marked_block
        .and_then(|index| transcript.blocks.get(index));
    let selection_style = Style::default().fg(theme.foreground).bg(theme.selection);
    let text_width = body.width.saturating_sub(1) as usize;
    for (offset, text) in transcript
        .lines
        .iter()
        .enumerate()
        .skip(scroll)
        .take(body_height as usize)
    {
        let is_cursor = offset == transcript.cursor
            && transcript.anchor.is_none()
            && transcript.marked_block.is_none();
        let is_prompt = transcript
            .prompt_lines
            .iter()
            .any(|(line, _)| *line == offset);
        let row_style = if is_cursor {
            Style::default()
                .fg(theme.accent)
                .bg(theme.selection)
                .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else if is_prompt {
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.foreground)
        };
        let selected = marked
            .filter(|block| offset >= block.start_line && offset <= block.end_line)
            .map(|_| std::iter::once(0..text.len()).collect::<Vec<_>>())
            .or_else(|| {
                transcript
                    .marked_block
                    .is_none()
                    .then(|| crate::app::transcript_selection_line_ranges(transcript, offset))
                    .flatten()
            })
            .unwrap_or_default();
        let row_y = body.y + (offset - scroll) as u16;
        frame.render_widget(
            Paragraph::new(render_pager_line_ranges(
                text,
                text_width,
                row_style,
                &selected,
                selection_style,
            ))
            .style(background),
            Rect::new(body.x, row_y, body.width, 1),
        );
        hit.add(
            Rect::new(body.x, row_y, body.width, 1),
            HitTarget::PagerLine(offset),
        );
    }
    render_scrollbar(frame, body, transcript.lines.len(), scroll, theme);
    if find_height > 0 {
        let (line, cursor_x) = if transcript.find_input {
            let prefix = "/ ";
            let shown = truncate_to_width(&transcript.find_query, width.saturating_sub(2) as usize);
            let cursor_x = x
                .saturating_add(prefix.width() as u16)
                .saturating_add(shown.width() as u16)
                .min(x + width.saturating_sub(1));
            (
                Line::from(vec![
                    Span::styled(prefix, Style::default().fg(theme.accent)),
                    Span::styled(shown, Style::default().fg(theme.foreground)),
                ]),
                Some(cursor_x),
            )
        } else {
            let count = if transcript.matches.is_empty() {
                "0/0".to_owned()
            } else {
                format!(
                    "{}/{}",
                    transcript.match_index + 1,
                    transcript.matches.len()
                )
            };
            (
                Line::from(Span::styled(
                    truncate_to_width(
                        &format!("/ {}  {count}", transcript.find_query),
                        width as usize,
                    ),
                    Style::default().fg(theme.accent),
                )),
                None,
            )
        };
        frame.render_widget(
            Paragraph::new(line).style(background),
            Rect::new(x, find_y, width, 1),
        );
        if ctx.focused {
            if let Some(cursor_x) = cursor_x {
                frame.set_cursor_position((cursor_x, find_y));
            }
        }
    }
    let footer = if overlay.footer.trim().is_empty() {
        default_overlay_footer(OverlayKind::Transcript)
    } else {
        overlay.footer.as_str()
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width(footer, width as usize),
            Style::default().fg(theme.muted),
        )))
        .style(background),
        Rect::new(x, footer_y, width, 1),
    );
}

#[cfg(test)]
fn render_pager_line(
    text: &str,
    width: usize,
    row_style: Style,
    selection: Option<Range<usize>>,
    selection_style: Style,
) -> Line<'static> {
    let ranges = selection.as_slice();
    render_pager_line_ranges(text, width, row_style, ranges, selection_style)
}

fn render_pager_line_ranges(
    text: &str,
    width: usize,
    row_style: Style,
    selections: &[Range<usize>],
    selection_style: Style,
) -> Line<'static> {
    let shown = truncate_to_width(text, width);
    if selections.is_empty() {
        return Line::from(Span::styled(shown, row_style));
    }
    if shown.is_empty() {
        return Line::from(Span::styled(" ".repeat(width), selection_style));
    }
    let mut ranges = Vec::new();
    for range in selections {
        let mut start = range.start.min(shown.len());
        while !shown.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = range.end.min(shown.len());
        while !shown.is_char_boundary(end) {
            end -= 1;
        }
        if end <= start {
            continue;
        }
        if let Some((_, previous_end)) = ranges.last_mut()
            && start <= *previous_end
        {
            *previous_end = (*previous_end).max(end);
        } else {
            ranges.push((start, end));
        }
    }
    if ranges.is_empty() {
        return Line::from(Span::styled(shown, row_style));
    }
    let mut spans = Vec::new();
    let mut cursor = 0;
    for (start, end) in &ranges {
        if *start > cursor {
            spans.push(Span::styled(shown[cursor..*start].to_owned(), row_style));
        }
        spans.push(Span::styled(
            shown[*start..*end].to_owned(),
            selection_style,
        ));
        cursor = *end;
    }
    if cursor < shown.len() {
        spans.push(Span::styled(shown[cursor..].to_owned(), row_style));
    }
    let shown_width = UnicodeWidthStr::width(shown.as_str());
    if selections.iter().any(|range| range.end >= text.len()) && shown_width < width {
        spans.push(Span::styled(
            " ".repeat(width - shown_width),
            selection_style,
        ));
    }
    Line::from(spans)
}

fn render_scrollbar(frame: &mut Frame, body: Rect, total: usize, scroll: usize, theme: &Theme) {
    if body.height == 0 || body.width == 0 || total <= body.height as usize {
        return;
    }
    let track_x = body.x + body.width - 1;
    let viewport = body.height as usize;
    let thumb = ((viewport * viewport) / total).max(1);
    let max_scroll = total.saturating_sub(viewport).max(1);
    let thumb_top = (scroll * viewport.saturating_sub(thumb)) / max_scroll;
    for row in 0..viewport {
        let is_thumb = row >= thumb_top && row < thumb_top + thumb;
        let glyph = if is_thumb { "█" } else { "│" };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                glyph,
                Style::default().fg(if is_thumb { theme.accent } else { theme.muted }),
            ))),
            Rect::new(track_x, body.y + row as u16, 1, 1),
        );
    }
}
fn render_modal(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    modal: &Modal,
    stacked: usize,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    match modal {
        Modal::Approval(approval) => {
            render_approval_modal(frame, area, theme, approval, stacked, ctx, hit)
        }
        Modal::UserInput(input) => {
            render_user_input_modal(frame, area, theme, input, stacked, ctx, hit)
        }
        Modal::Permission(permission) => {
            render_permission_modal(frame, area, theme, permission, stacked, ctx, hit)
        }
        Modal::Prompt(prompt) => render_prompt_modal(frame, area, theme, prompt, stacked, ctx, hit),
        Modal::Confirm(confirm) => {
            render_confirm_modal(frame, area, theme, confirm, stacked, ctx, hit)
        }
    }
}

fn render_confirm_modal(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    confirm: &ConfirmModal,
    stacked: usize,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    let rect = centered_rect(area, 64, 10);
    let more = if stacked > 0 {
        format!("  · {stacked} more")
    } else {
        String::new()
    };
    let accent = if confirm.dangerous {
        theme.error
    } else {
        theme.accent
    };
    let inner = clear_and_block(
        frame,
        rect,
        format!(" {}{more} ", confirm.title),
        theme,
        accent,
    );
    if inner.height < 5 || inner.width < 8 {
        return;
    }
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    let footer = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    let option_y = inner.y + inner.height.saturating_sub(3);
    let message_height = option_y.saturating_sub(inner.y).max(1) as usize;
    let message = wrap_text(&confirm.message, inner.width as usize, message_height)
        .into_iter()
        .map(|line| Line::from(Span::styled(line, Style::default().fg(theme.foreground))))
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(Text::from(message)).style(background),
        Rect::new(
            inner.x,
            inner.y,
            inner.width,
            option_y.saturating_sub(inner.y).max(1),
        ),
    );
    let labels = ["No, keep", confirm.confirm_label.as_str()];
    for (index, label) in labels.iter().enumerate() {
        let selected = index == confirm.selected.min(1);
        let style = if selected {
            Style::default()
                .fg(if index == 1 && confirm.dangerous {
                    theme.error
                } else {
                    theme.accent
                })
                .bg(theme.selection)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.foreground)
        };
        let marker = if selected {
            if ctx.profile.unicode { "›" } else { ">" }
        } else {
            " "
        };
        let text = format!(" {marker} {}. {label}", index + 1);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate_to_width(&text, inner.width as usize),
                style,
            )))
            .style(if selected {
                background.bg(theme.selection)
            } else {
                background
            }),
            Rect::new(inner.x, option_y + index as u16, inner.width, 1),
        );
        hit.add(
            Rect::new(inner.x, option_y + index as u16, inner.width, 1),
            HitTarget::ConfirmOption(index),
        );
    }
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width(
                "←/→ choose · y confirm · n cancel · enter select",
                footer.width as usize,
            ),
            Style::default().fg(theme.muted),
        )))
        .style(background),
        footer,
    );
}

fn render_approval_modal(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    approval: &ApprovalModal,
    stacked: usize,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    let rect = if approval.fullscreen {
        Rect::new(
            area.x.saturating_add(1),
            area.y.saturating_add(1),
            area.width.saturating_sub(2).max(1),
            area.height.saturating_sub(2).max(1),
        )
    } else {
        centered_rect(area, 78, 16)
    };
    let more = if stacked > 0 {
        format!("  · {stacked} more")
    } else {
        String::new()
    };
    let title = format!(" Action required{more} ");
    let inner = clear_and_block(frame, rect, title, theme, theme.warning);
    if inner.height < 4 || inner.width < 8 {
        return;
    }
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    let footer = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    let content = Rect::new(inner.x, inner.y, inner.width, inner.height - 1);
    let mut options = vec!["Allow".to_owned()];
    if let Some(prefix) = approval.prefix() {
        options.push(format!(
            "Allow commands starting with `{}`",
            prefix.join(" ")
        ));
    }
    options.push("Allow for this session".to_owned());
    options.push("No, continue without running it".to_owned());
    options.push("No, and tell KL what to do differently".to_owned());
    let max_header_height = content.height.saturating_sub(options.len() as u16) as usize;
    let mut header = vec![Line::from(vec![
        Span::styled(
            approval.name.clone(),
            Style::default()
                .fg(theme.foreground)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {}", approval.action),
            Style::default().fg(theme.accent),
        ),
    ])];
    let resources = if approval.resources.is_empty() {
        vec![approval.resource.as_str()]
    } else {
        approval.resources.iter().map(String::as_str).collect()
    };
    for resource in resources
        .into_iter()
        .filter(|resource| !resource.is_empty())
    {
        header.push(Line::from(Span::styled(
            format!("resource: {resource}"),
            Style::default().fg(theme.muted),
        )));
    }
    if !approval.reason.is_empty() {
        header.push(Line::from(Span::styled(
            format!("reason: {}", approval.reason),
            Style::default().fg(theme.muted),
        )));
    }
    let header_height = header.len().min(max_header_height) as u16;
    frame.render_widget(
        Paragraph::new(Text::from(header)).style(background),
        Rect::new(content.x, content.y, content.width, header_height),
    );
    let detail_y = content.y.saturating_add(header_height);
    let option_y = content.y + content.height.saturating_sub(options.len() as u16);
    let detail_bottom = option_y;
    let detail_height = detail_bottom.saturating_sub(detail_y);
    if detail_height > 0 && !approval.args.trim().is_empty() {
        let visible = if approval.fullscreen {
            detail_height as usize
        } else {
            detail_height.saturating_sub(1) as usize
        };
        let line_count = approval.args.lines().count();
        let max_scroll = line_count.saturating_sub(visible);
        let scroll = approval.detail_scroll.min(max_scroll);
        let details = approval
            .args
            .lines()
            .skip(scroll)
            .take(visible)
            .map(|line| {
                let text = format!(" {line}");
                Line::from(Span::styled(
                    truncate_to_width(&text, content.width as usize),
                    Style::default().fg(theme.foreground),
                ))
            })
            .collect::<Vec<_>>();
        frame.render_widget(
            Paragraph::new(Text::from(details)).style(background),
            Rect::new(content.x, detail_y, content.width, detail_height),
        );
    }
    for (index, option) in options.iter().enumerate() {
        let selected = index == approval.selected.min(options.len().saturating_sub(1));
        let style = if selected {
            Style::default()
                .fg(theme.accent)
                .bg(theme.selection)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.foreground)
        };
        let marker = if selected {
            if ctx.profile.unicode { "›" } else { ">" }
        } else {
            " "
        };
        let line = format!(" {marker} {}. {option}", index + 1);
        let mut spans = vec![Span::styled(
            truncate_to_width(&line, content.width as usize),
            style,
        )];
        let used = line.width().min(content.width as usize);
        if selected && used < content.width as usize {
            spans.push(Span::styled(
                " ".repeat(content.width as usize - used),
                Style::default().bg(theme.selection),
            ));
        }
        frame.render_widget(
            Paragraph::new(Line::from(spans)).style(if selected {
                background.bg(theme.selection)
            } else {
                background
            }),
            Rect::new(content.x, option_y + index as u16, content.width, 1),
        );
        hit.add(
            Rect::new(content.x, option_y + index as u16, content.width, 1),
            HitTarget::ApprovalOption(index),
        );
    }
    let footer_text = if approval.fullscreen && approval.prefix().is_some() {
        "ctrl+a exit · PgUp/PgDn scroll · y/p/a/d/n/c · enter confirm"
    } else if approval.fullscreen {
        "ctrl+a exit · PgUp/PgDn scroll · y/a/d/n/c · enter confirm"
    } else if approval.prefix().is_some() {
        "y allow · p prefix · a/s session · d deny · n/c cancel · ←/→ choose · enter confirm"
    } else {
        "y allow · a/s session · d deny · n/c cancel · ←/→ choose · enter confirm"
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width(footer_text, footer.width as usize),
            Style::default().fg(theme.muted),
        )))
        .style(background),
        footer,
    );
}

fn render_permission_modal(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    permission: &PermissionModal,
    stacked: usize,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    let rect = if permission.fullscreen {
        Rect::new(
            area.x.saturating_add(1),
            area.y.saturating_add(1),
            area.width.saturating_sub(2).max(1),
            area.height.saturating_sub(2).max(1),
        )
    } else {
        centered_rect(area, 82, 16)
    };
    let more = if stacked > 0 {
        format!("  · {stacked} more")
    } else {
        String::new()
    };
    let inner = clear_and_block(
        frame,
        rect,
        format!(" Permissions requested{more} "),
        theme,
        theme.warning,
    );
    if inner.height < 5 || inner.width < 8 {
        return;
    }
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    let footer = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    let content = Rect::new(inner.x, inner.y, inner.width, inner.height - 1);
    let options = ["Allow for this turn", "Allow for this session", "Deny"];
    let max_header_height = content.height.saturating_sub(options.len() as u16) as usize;
    let mut header = Vec::new();
    if let Some(reason) = permission
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
    {
        header.push(Line::from(Span::styled(
            format!("reason: {reason}"),
            Style::default().fg(theme.foreground),
        )));
    }
    for line in permission.summary_lines() {
        header.push(Line::from(Span::styled(
            truncate_to_width(&line, content.width as usize),
            Style::default().fg(theme.muted),
        )));
    }
    let max_scroll = header.len().saturating_sub(max_header_height);
    let scroll = if permission.fullscreen {
        permission.detail_scroll.min(max_scroll)
    } else {
        0
    };
    let header = header
        .into_iter()
        .skip(scroll)
        .take(max_header_height)
        .collect::<Vec<_>>();
    let header_height = header.len() as u16;
    frame.render_widget(
        Paragraph::new(Text::from(header)).style(background),
        Rect::new(content.x, content.y, content.width, header_height),
    );
    let option_y = content.y + content.height.saturating_sub(options.len() as u16);
    for (index, option) in options.iter().enumerate() {
        let selected = index == permission.selected.min(options.len().saturating_sub(1));
        let style = if selected {
            Style::default()
                .fg(theme.accent)
                .bg(theme.selection)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.foreground)
        };
        let marker = if selected {
            if ctx.profile.unicode { "›" } else { ">" }
        } else {
            " "
        };
        let line = format!(" {marker} {}. {option}", index + 1);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate_to_width(&line, content.width as usize),
                style,
            )))
            .style(if selected {
                background.bg(theme.selection)
            } else {
                background
            }),
            Rect::new(content.x, option_y + index as u16, content.width, 1),
        );
        hit.add(
            Rect::new(content.x, option_y + index as u16, content.width, 1),
            HitTarget::PermissionOption(index),
        );
    }
    let footer_text = if permission.fullscreen {
        "ctrl+a exit · PgUp/PgDn scroll · y/a/s/d/n · enter confirm"
    } else {
        "y allow once · a/s session · d/n deny · ←/→ choose · enter confirm"
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width(footer_text, footer.width as usize),
            Style::default().fg(theme.muted),
        )))
        .style(background),
        footer,
    );
}

fn render_prompt_modal(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    prompt: &PromptModal,
    stacked: usize,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    let rect = centered_rect(area, 64, 8);
    let more = if stacked > 0 {
        format!("  · {stacked} more")
    } else {
        String::new()
    };
    let inner = clear_and_block(
        frame,
        rect,
        format!(" {}{more} ", prompt.title),
        theme,
        theme.accent,
    );
    if inner.height < 3 || inner.width < 6 {
        return;
    }
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    let field_y = inner.y + 1;
    let field_x = inner.x;
    let field_width = inner.width;
    hit.add(
        Rect::new(field_x, field_y, field_width, 1),
        HitTarget::PromptInput,
    );
    let prefix = if ctx.profile.unicode { "› " } else { "> " };
    let available = field_width.saturating_sub(prefix.width() as u16) as usize;
    let cursor = prompt.cursor.min(prompt.input.len());
    let (rendered, char_cursor) = if prompt.mask {
        let marker = if ctx.profile.unicode { "•" } else { "*" };
        (
            marker.repeat(prompt.input.chars().count()),
            prompt.input[..cursor].chars().count(),
        )
    } else {
        (prompt.input.clone(), prompt.input[..cursor].chars().count())
    };
    let (shown, cursor_col) = visible_edit_window(&rendered, char_cursor, available);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(prefix, Style::default().fg(theme.accent)),
            Span::styled(shown.clone(), Style::default().fg(theme.foreground)),
        ]))
        .style(background),
        Rect::new(field_x, field_y, field_width, 1),
    );
    if ctx.focused {
        let cursor_x = field_x
            .saturating_add(prefix.width() as u16)
            .saturating_add(cursor_col as u16)
            .min(field_x + field_width.saturating_sub(1));
        frame.set_cursor_position((cursor_x, field_y));
    }
    if let Some(error) = &prompt.error {
        if inner.height >= 4 {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate_to_width(error, inner.width as usize),
                    Style::default().fg(theme.error),
                )))
                .style(background),
                Rect::new(inner.x, field_y + 1, inner.width, 1),
            );
        }
    }
    let footer_y = inner.y + inner.height - 1;
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width("enter confirm · esc cancel", inner.width as usize),
            Style::default().fg(theme.muted),
        )))
        .style(background),
        Rect::new(inner.x, footer_y, inner.width, 1),
    );
}
fn render_user_input_modal(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    input: &UserInputModal,
    stacked: usize,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
) {
    let rect = centered_rect(area, 78, 20);
    let total = input.questions.len();
    let progress = if total > 1 {
        format!("  {}/{}", input.index.saturating_add(1).min(total), total)
    } else {
        String::new()
    };
    let more = if stacked > 0 {
        format!("  · {stacked} more")
    } else {
        String::new()
    };
    let inner = clear_and_block(
        frame,
        rect,
        format!(" {}{progress}{more} ", input.title),
        theme,
        theme.accent,
    );
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    if inner.height < 4 || inner.width < 8 || input.questions.is_empty() {
        render_centered_message(
            frame,
            inner,
            "No questions",
            Style::default().fg(theme.muted),
            background,
        );
        return;
    }
    let question = &input.questions[input.index.min(total - 1)];
    let footer = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    let content = Rect::new(inner.x, inner.y, inner.width, inner.height - 1);
    let bottom = content.y + content.height;
    let mut y = content.y;

    if !input.source.is_empty() && y < bottom {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate_to_width(&format!("source: {}", input.source), content.width as usize),
                Style::default().fg(theme.muted),
            )))
            .style(background),
            Rect::new(content.x, y, content.width, 1),
        );
        y += 1;
    }
    if !question.header.is_empty() && y < bottom {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate_to_width(&question.header, content.width as usize),
                Style::default()
                    .fg(theme.foreground)
                    .add_modifier(Modifier::BOLD),
            )))
            .style(background),
            Rect::new(content.x, y, content.width, 1),
        );
        y += 1;
    }
    if y < bottom {
        let lines = wrap_text(&question.question, content.width as usize, 3);
        let count = lines.len().min(bottom.saturating_sub(y) as usize);
        for (offset, line) in lines.into_iter().take(count).enumerate() {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    line,
                    Style::default().fg(theme.foreground),
                )))
                .style(background),
                Rect::new(content.x, y + offset as u16, content.width, 1),
            );
        }
        y = y.saturating_add(count as u16);
    }
    if y < bottom {
        y += 1;
    }
    let error_rows = u16::from(input.error.is_some() && bottom.saturating_sub(y) > 1);
    let custom_needed = question.options.is_empty() || question.allow_other;
    let custom_rows = u16::from(custom_needed);
    let option_budget = bottom
        .saturating_sub(y)
        .saturating_sub(error_rows + custom_rows) as usize;
    if !question.options.is_empty() && option_budget > 0 {
        let selected = input.selected.min(question.options.len() - 1);
        let start = selected
            .saturating_sub(option_budget.saturating_sub(1) / 2)
            .min(question.options.len().saturating_sub(option_budget));
        let chosen = input
            .selections
            .get(input.index)
            .cloned()
            .unwrap_or_default();
        for (offset, (index, option)) in question
            .options
            .iter()
            .enumerate()
            .skip(start)
            .take(option_budget)
            .enumerate()
        {
            let is_selected = index == selected;
            let checked = chosen.iter().any(|label| label == &option.label);
            let marker = if is_selected {
                if ctx.profile.unicode { "›" } else { ">" }
            } else {
                " "
            };
            let check = if question.multiple {
                if checked { "[x]" } else { "[ ]" }
            } else if checked {
                "(•)"
            } else {
                "( )"
            };
            let row_y = y + offset as u16;
            let style = if is_selected {
                Style::default()
                    .fg(theme.accent)
                    .bg(theme.selection)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.foreground)
            };
            let mut text = format!(" {marker} {}. {check} {}", index + 1, option.label);
            if !option.description.is_empty() {
                text.push_str("  ");
                text.push_str(&option.description);
            }
            let mut spans = vec![Span::styled(
                truncate_to_width(&text, content.width as usize),
                style,
            )];
            let used = text.width().min(content.width as usize);
            if is_selected && used < content.width as usize {
                spans.push(Span::styled(
                    " ".repeat(content.width as usize - used),
                    Style::default().bg(theme.selection),
                ));
            }
            frame.render_widget(
                Paragraph::new(Line::from(spans)).style(if is_selected {
                    background.bg(theme.selection)
                } else {
                    background
                }),
                Rect::new(content.x, row_y, content.width, 1),
            );
            hit.add(
                Rect::new(content.x, row_y, content.width, 1),
                HitTarget::UserInputOption(index),
            );
        }
        y = y.saturating_add(option_budget.min(question.options.len()) as u16);
    }
    if custom_needed && y < bottom.saturating_sub(error_rows) {
        hit.add(
            Rect::new(content.x, y, content.width, 1),
            HitTarget::UserInputCustom,
        );
        let prefix = if question.options.is_empty() {
            "Answer: "
        } else {
            "Other:  "
        };
        let custom = input.custom.get(input.index).map_or("", String::as_str);
        let annotation = if input.custom_focus {
            " (editing)"
        } else if question.allow_other {
            " (tab to edit)"
        } else {
            ""
        };
        let available =
            (content.width as usize).saturating_sub(prefix.width() + annotation.width());
        let cursor = input
            .custom_cursors
            .get(input.index)
            .copied()
            .unwrap_or(custom.len())
            .min(custom.len());
        let char_cursor = custom[..cursor].chars().count();
        let (shown, cursor_col) = visible_edit_window(custom, char_cursor, available);
        let mut spans = vec![
            Span::styled(
                prefix,
                Style::default()
                    .fg(if input.custom_focus {
                        theme.accent
                    } else {
                        theme.muted
                    })
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(shown.clone(), Style::default().fg(theme.foreground)),
            Span::styled(annotation, Style::default().fg(theme.muted)),
        ];
        frame.render_widget(
            Paragraph::new(Line::from(std::mem::take(&mut spans))).style(background),
            Rect::new(content.x, y, content.width, 1),
        );
        if input.custom_focus && ctx.focused {
            let cursor_x = content
                .x
                .saturating_add(prefix.width() as u16)
                .saturating_add(cursor_col as u16)
                .min(content.x + content.width.saturating_sub(1));
            frame.set_cursor_position((cursor_x, y));
        }
        y += 1;
    }
    if let Some(error) = &input.error {
        if y < bottom {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate_to_width(error, content.width as usize),
                    Style::default().fg(theme.error),
                )))
                .style(background),
                Rect::new(content.x, y, content.width, 1),
            );
        }
    }
    let hint = if question.allow_other {
        "tab other · space toggle · ctrl+] skip · enter next · esc cancel"
    } else if question.multiple {
        "space toggle · ↑↓ choose · ctrl+] skip · enter next · esc cancel"
    } else {
        "↑↓ choose · ctrl+] skip · enter confirm · esc cancel"
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width(hint, footer.width as usize),
            Style::default().fg(theme.muted),
        )))
        .style(background),
        footer,
    );
}

fn visible_edit_window(text: &str, cursor: usize, width: usize) -> (String, usize) {
    if width == 0 {
        return (String::new(), 0);
    }
    let chars = text.chars().collect::<Vec<_>>();
    let cursor = cursor.min(chars.len());
    let before = chars[..cursor].iter().collect::<String>();
    let after = chars[cursor..].iter().collect::<String>();
    let before_budget = width.saturating_sub(1).max(1);
    let before_shown = tail_to_width(&before, before_budget);
    let cursor_col = before_shown.width();
    let after_budget = width.saturating_sub(cursor_col);
    let after_shown = truncate_to_width(&after, after_budget);
    (format!("{before_shown}{after_shown}"), cursor_col)
}

fn tail_to_width(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let mut chars = Vec::new();
    let mut used = 0usize;
    for ch in text.chars().rev() {
        let cell = UnicodeWidthChar::width(ch).unwrap_or(0).max(1);
        if used + cell > width {
            break;
        }
        chars.push(ch);
        used += cell;
    }
    chars.into_iter().rev().collect()
}

fn wrap_text(text: &str, width: usize, max_lines: usize) -> Vec<String> {
    if width == 0 || max_lines == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut used = 0usize;
        for ch in paragraph.chars() {
            let cell = UnicodeWidthChar::width(ch).unwrap_or(0).max(1);
            if used + cell > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                used = 0;
                if lines.len() >= max_lines {
                    return lines;
                }
            }
            line.push(ch);
            used += cell;
        }
        if !line.is_empty() || paragraph.is_empty() {
            lines.push(line);
        }
        if lines.len() >= max_lines {
            break;
        }
    }
    lines.truncate(max_lines);
    lines
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        AppEvent, ApprovalModal, ChatItem, ChatItemKind, ConfirmAction, ConfirmModal, Overlay,
        OverlayItem, OverlayKind, PermissionModal, Popup, PopupItem, PopupKind, RpcTag,
        TerminalPane, ToolCell, ToolStatus, TranscriptSelection, TranscriptSelectionUnit,
        UserInputModal,
    };
    use crate::motion::{FrameRequester, MotionMode, TARGET_FRAME_INTERVAL};
    use crate::protocol::{
        GoalStatus, ProcessInfo, ProcessStatus, QuestionOption, SessionGoal, UserQuestion,
    };
    use crate::session::SessionSnapshot;
    use crate::terminal::{ColorDepth, TerminalProfile};
    use crate::theme;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;
    use serde_json::json;
    use std::time::Duration;

    fn state() -> AppState {
        let snapshot = SessionSnapshot {
            session_id: "session-1".to_owned(),
            workspace: "D:\\project".to_owned(),
            provider: "scripted".to_owned(),
            model: "scripted".to_owned(),
            message_count: 0,
            turn_state: "idle".to_owned(),
            name: Some("Demo".to_owned()),
            kind: crate::protocol::SessionKind::Main,
            parent_session_id: None,
        };
        let state = AppState::new(
            snapshot,
            true,
            true,
            theme::builtin("codex").unwrap(),
            vec!["src/main.rs".to_owned()],
            Vec::new(),
            false,
            false,
        );
        state.finish_startup();
        state
    }

    fn startup_state() -> AppState {
        let snapshot = SessionSnapshot {
            session_id: "session-1".to_owned(),
            workspace: "D:\\project".to_owned(),
            provider: "scripted".to_owned(),
            model: "scripted".to_owned(),
            message_count: 0,
            turn_state: "idle".to_owned(),
            name: Some("Demo".to_owned()),
            kind: crate::protocol::SessionKind::Main,
            parent_session_id: None,
        };
        AppState::new(
            snapshot,
            true,
            true,
            theme::builtin("codex").unwrap(),
            vec!["src/main.rs".to_owned()],
            Vec::new(),
            false,
            false,
        )
    }

    fn profile() -> TerminalProfile {
        TerminalProfile {
            color_depth: ColorDepth::TrueColor,
            unicode: true,
            mouse: true,
            focus: true,
            keyboard_enhancement: true,
        }
    }

    fn render_view(
        state: &AppState,
        width: u16,
        height: u16,
        elapsed: Duration,
        mode: MotionMode,
    ) -> (String, Presentation, FrameRequester) {
        let requester = FrameRequester::new();
        requester.set_time(elapsed);
        let terminal_profile = profile();
        let ctx = FrameContext {
            elapsed,
            mode,
            requester: &requester,
            profile: &terminal_profile,
            focused: true,
        };
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut presentation = None;
        terminal
            .draw(|frame| {
                presentation = Some(render(frame, state, &ctx));
            })
            .unwrap();
        let text = buffer_text(terminal.backend().buffer());
        (text, presentation.unwrap(), requester)
    }

    fn buffer_text(buffer: &ratatui::buffer::Buffer) -> String {
        let mut text = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                text.push_str(buffer[(x, y)].symbol());
            }
            text.push('\n');
        }
        text
    }

    fn line_of(text: &str, needle: &str) -> u16 {
        text.lines()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("missing `{needle}` in:\n{text}")) as u16
    }

    #[test]
    fn renders_chat_working_composer_footer_and_animation_deadlines() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("hello from KL".to_owned()),
        });
        state.items.push(ChatItem {
            kind: ChatItemKind::Tool(ToolCell {
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                args: "{}".to_owned(),
                summary: "running tests".to_owned(),
                output: String::new(),
                diff: None,
                status: ToolStatus::Running,
                expanded: false,
            }),
        });
        state.composer.set_text("draft prompt");
        state.turn_starting = true;

        let (text, presentation, requester) =
            render_view(&state, 80, 24, Duration::ZERO, MotionMode::Animated);
        assert!(text.contains("hello from KL"), "{text}");
        assert!(text.contains("draft prompt"), "{text}");
        assert!(text.contains("Starting turn"), "{text}");
        assert!(text.contains("enter send"), "{text}");
        assert!(text.contains("scripted/scripted"), "{text}");
        assert_eq!(presentation.next_frame, Some(TARGET_FRAME_INTERVAL));
        assert!(requester.next_deadline().is_some());
    }

    #[test]
    fn reduced_motion_is_static_and_requests_no_animation_frames() {
        let mut state = state();
        state.composer.set_text("steady");
        state.turn_starting = true;
        let (text, presentation, _) =
            render_view(&state, 80, 24, Duration::from_secs(2), MotionMode::Reduced);
        assert!(text.contains("•"), "{text}");
        assert_eq!(presentation.next_frame, None);
    }

    #[test]
    fn loaded_empty_page_shows_header_without_logo_and_keeps_status() {
        let state = state();
        let (text, presentation, _) =
            render_view(&state, 80, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains(">_ KL (v0.1.0)"), "{text}");
        assert!(text.contains("D:\\project"), "{text}");
        assert!(text.contains("Ask KL to inspect"), "{text}");
        assert!(text.contains("scripted/scripted"), "{text}");
        assert!(!text.contains("KL coding agent"), "{text}");
        assert!(
            !text
                .chars()
                .any(|ch| ('\u{2800}'..='\u{28ff}').contains(&ch)),
            "loaded empty chat must not keep the startup mark:\n{text}"
        );
        assert_eq!(presentation.next_frame, None);
    }

    #[test]
    fn startup_shows_the_animated_logo_then_enters_the_main_page() {
        let mut state = startup_state();
        let (loading, presentation, _) =
            render_view(&state, 80, 24, Duration::ZERO, MotionMode::Animated);
        assert!(loading.contains(">_ KL (v0.1.0)"), "{loading}");
        assert!(
            loading
                .chars()
                .any(|ch| ('\u{2800}'..='\u{28ff}').contains(&ch)),
            "startup must show the Braille mark:\n{loading}"
        );
        assert_eq!(
            presentation.hit_map.target_at(40, 10),
            Some(HitTarget::EmptyLogo)
        );
        assert_eq!(
            presentation.next_frame,
            Some(crate::ui::empty_state::FRAME_INTERVAL)
        );
        assert!(!loading.contains("effort medium"), "{loading}");

        state.handle(AppEvent::RpcResult {
            tag: RpcTag::Status,
            result: Ok(json!({})),
        });
        state.handle(AppEvent::RpcResult {
            tag: RpcTag::History,
            result: Ok(json!({"session_id": "session-1", "items": []})),
        });

        let (still_loading, still_presentation, _) = render_view(
            &state,
            80,
            24,
            Duration::from_millis(100),
            MotionMode::Animated,
        );
        assert!(
            still_loading
                .chars()
                .any(|ch| ('\u{2800}'..='\u{28ff}').contains(&ch)),
            "{still_loading}"
        );
        assert_eq!(
            still_presentation.next_frame,
            Some(Duration::from_millis(150))
        );

        let (loaded, loaded_presentation, _) = render_view(
            &state,
            80,
            24,
            Duration::from_millis(800),
            MotionMode::Animated,
        );
        assert!(loaded.contains(">_ KL (v0.1.0)"), "{loaded}");
        assert!(loaded.contains("scripted/scripted"), "{loaded}");
        assert!(
            !loaded
                .chars()
                .any(|ch| ('\u{2800}'..='\u{28ff}').contains(&ch)),
            "logo must disappear after startup:\n{loaded}"
        );
        assert_eq!(loaded_presentation.next_frame, None);
    }
    #[test]
    fn selection_overlay_matches_kl_content_to_codex_layout_and_hit_regions() {
        let mut state = state();
        state.overlay = Some(Overlay {
            kind: OverlayKind::Sessions,
            title: "Sessions".to_owned(),
            items: vec![
                OverlayItem {
                    label: "alpha".to_owned(),
                    detail: "D:\\alpha".to_owned(),
                    data: json!({"session_id": "a"}),
                },
                OverlayItem {
                    label: "beta".to_owned(),
                    detail: "D:\\beta".to_owned(),
                    data: json!({"session_id": "b"}),
                },
            ],
            selected: 1,
            scroll: 0,
            detail: Some("Session detail".to_owned()),
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        });
        let (text, presentation, _) =
            render_view(&state, 96, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Sessions"), "{text}");
        assert!(text.contains("› beta"), "{text}");
        assert!(text.contains("enter switch"), "{text}");
        let row = line_of(&text, "beta");
        assert_eq!(
            presentation.hit_map.target_at(4, row),
            Some(HitTarget::OverlayItem(1))
        );
    }

    #[test]
    fn session_search_overlay_renders_query_scope_results_and_hit_target() {
        let mut state = state();
        let mut search = Default::default();
        {
            let search: &mut crate::app::SessionSearchState = &mut search;
            search.editing = false;
        }
        state.overlay = Some(Overlay {
            kind: OverlayKind::SessionSearch,
            title: "Session search".to_owned(),
            items: vec![OverlayItem {
                label: "assistant  ... fix [needle] ...".to_owned(),
                detail: "Fix parser · D:\\project".to_owned(),
                data: json!({"session_id": "session-2"}),
            }],
            selected: 0,
            scroll: 0,
            detail: None,
            loading: false,
            footer: String::new(),
            filter: "needle".to_owned(),
            filter_cursor: 6,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: Some(search),
        });
        let (text, presentation, _) =
            render_view(&state, 100, 20, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Session search"), "{text}");
        assert!(text.contains("needle"), "{text}");
        assert!(
            text.contains("all workspaces · active · 1 match(es)"),
            "{text}"
        );
        assert!(text.contains("[needle]"), "{text}");
        assert!(text.contains("enter switch"), "{text}");
        let row = line_of(&text, "[needle]");
        assert_eq!(
            presentation.hit_map.target_at(6, row),
            Some(HitTarget::OverlayItem(0))
        );
    }

    #[test]
    fn context_overlay_renders_sources_and_hit_target() {
        let mut state = state();
        state.overlay = Some(Overlay {
            kind: OverlayKind::Context,
            title: "Context window & sources".to_owned(),
            items: vec![OverlayItem {
                label: "memory · notes.md".to_owned(),
                detail: "injected by Core · 42 bytes".to_owned(),
                data: json!({"kind": "memory", "label": "notes.md"}),
            }],
            selected: 0,
            scroll: 0,
            detail: Some("active window: 120 used / 6553 tokens (6433 remaining)".to_owned()),
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        });
        let (text, presentation, _) =
            render_view(&state, 110, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Context window & sources"), "{text}");
        assert!(text.contains("memory · notes.md"), "{text}");
        assert!(text.contains("r refresh"), "{text}");
        let row = line_of(&text, "memory · notes.md");
        assert_eq!(
            presentation.hit_map.target_at(6, row),
            Some(HitTarget::OverlayItem(0))
        );
    }

    #[test]
    fn hooks_overlay_renders_commands_and_hit_target() {
        let mut state = state();
        state.overlay = Some(Overlay {
            kind: OverlayKind::Hooks,
            title: "Lifecycle hooks".to_owned(),
            items: vec![OverlayItem {
                label: "pre_tool · #0".to_owned(),
                detail: "echo check".to_owned(),
                data: json!({"event": "pre_tool", "index": 0}),
            }],
            selected: 0,
            scroll: 0,
            detail: Some("1 configured hook(s)".to_owned()),
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        });
        let (text, presentation, _) =
            render_view(&state, 110, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Lifecycle hooks"), "{text}");
        assert!(text.contains("pre_tool · #0"), "{text}");
        assert!(text.contains("echo check"), "{text}");
        assert!(text.contains("r refresh"), "{text}");
        let row = line_of(&text, "pre_tool · #0");
        assert_eq!(
            presentation.hit_map.target_at(6, row),
            Some(HitTarget::OverlayItem(0))
        );
    }

    #[test]
    fn goal_overlay_renders_summary_actions_and_status_footer() {
        let mut state = state();
        state.goal = Some(SessionGoal {
            objective: "ship the migration".to_owned(),
            status: GoalStatus::Active,
            token_budget: Some(20_000),
            tokens_used: 1_250,
            time_used_seconds: 125,
            created_at_unix_ms: 1,
            updated_at_unix_ms: 2,
        });
        state.overlay = Some(Overlay {
            kind: OverlayKind::Goal,
            title: "Session goal".to_owned(),
            items: vec![
                OverlayItem {
                    label: "edit goal".to_owned(),
                    detail: "ship the migration".to_owned(),
                    data: json!({"goal_action": "edit"}),
                },
                OverlayItem {
                    label: "pause goal".to_owned(),
                    detail: "Stop automatic continuation and keep the goal".to_owned(),
                    data: json!({"goal_action": "pause"}),
                },
                OverlayItem {
                    label: "clear goal".to_owned(),
                    detail: "Remove the persisted goal".to_owned(),
                    data: json!({"goal_action": "clear"}),
                },
            ],
            selected: 1,
            scroll: 0,
            detail: Some("Status: active\nObjective: ship the migration".to_owned()),
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        });
        let (text, presentation, _) =
            render_view(&state, 120, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("KL  /  Session goal"), "{text}");
        assert!(text.contains("Status: active"), "{text}");
        assert!(text.contains("pause goal"), "{text}");
        assert!(text.contains("r refresh"), "{text}");
        let row = line_of(&text, "pause goal");
        assert_eq!(
            presentation.hit_map.target_at(4, row),
            Some(HitTarget::OverlayItem(1))
        );
    }

    #[test]
    fn process_overlay_renders_rows_footer_and_hit_target() {
        let mut state = state();
        state.overlay = Some(Overlay {
            kind: OverlayKind::Ps,
            title: "Background processes".to_owned(),
            items: vec![OverlayItem {
                label: "job-1 · running · cargo test".to_owned(),
                detail: "session: session-1\npid: 42 · pty: yes".to_owned(),
                data: json!({"id": "job-1"}),
            }],
            selected: 0,
            scroll: 0,
            detail: Some("1 background process(es) for this session.".to_owned()),
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        });
        let (text, presentation, _) =
            render_view(&state, 120, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("KL  /  Background processes"), "{text}");
        assert!(text.contains("job-1"), "{text}");
        assert!(text.contains("r refresh"), "{text}");
        assert!(text.contains("/stop stop all"), "{text}");
        let row = line_of(&text, "job-1");
        assert_eq!(
            presentation.hit_map.target_at(4, row),
            Some(HitTarget::OverlayItem(0))
        );
    }

    #[test]
    fn terminal_pane_renders_vt_screen_footer_and_mouse_target() {
        let mut state = state();
        let mut pane = TerminalPane::new(ProcessInfo {
            id: "job-1".to_owned(),
            session_id: "session-1".to_owned(),
            command: "cargo test".to_owned(),
            workspace: "D:\\project".to_owned(),
            pid: Some(42),
            status: ProcessStatus::Running,
            exit_code: None,
            pty: true,
            started_at_unix_ms: 100,
            output_truncated: false,
        });
        pane.set_size(18, 76);
        pane.append_output("hello\r\n\x1b[31mworld\x1b[0m");
        pane.truncated = true;
        state.overlay = Some(Overlay {
            kind: OverlayKind::Terminal,
            title: "Terminal".to_owned(),
            items: Vec::new(),
            selected: 0,
            scroll: 0,
            detail: None,
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: Some(pane),
            search: None,
        });
        let (text, presentation, _) =
            render_view(&state, 80, 20, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("KL  /  Terminal"), "{text}");
        assert!(text.contains("hello"), "{text}");
        assert!(text.contains("world"), "{text}");
        assert!(text.contains("Ctrl+] back"), "{text}");
        assert!(text.contains("truncated"), "{text}");
        let row = line_of(&text, "hello");
        assert_eq!(
            presentation.hit_map.target_at(4, row),
            Some(HitTarget::Pager)
        );
    }

    #[test]
    fn terminal_pane_maps_vt_truecolor_and_bold_to_ratatui() {
        let mut state = state();
        let mut pane = TerminalPane::new(ProcessInfo {
            id: "job-1".to_owned(),
            session_id: "session-1".to_owned(),
            command: "cargo test".to_owned(),
            workspace: "D:\\project".to_owned(),
            pid: Some(42),
            status: ProcessStatus::Running,
            exit_code: None,
            pty: true,
            started_at_unix_ms: 100,
            output_truncated: false,
        });
        pane.set_size(18, 76);
        pane.append_output("\x1b[1;38;2;12;34;56;48;2;65;43;21mR\x1b[0m");
        state.overlay = Some(Overlay {
            kind: OverlayKind::Terminal,
            title: "Terminal".to_owned(),
            items: Vec::new(),
            selected: 0,
            scroll: 0,
            detail: None,
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: None,
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: Some(pane),
            search: None,
        });

        let requester = FrameRequester::new();
        let terminal_profile = profile();
        let ctx = FrameContext {
            elapsed: Duration::ZERO,
            mode: MotionMode::Reduced,
            requester: &requester,
            profile: &terminal_profile,
            focused: true,
        };
        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                render(frame, &state, &ctx);
            })
            .unwrap();
        let cell = &terminal.backend().buffer()[(2, 1)];
        assert_eq!(cell.symbol(), "R");
        assert_eq!(cell.fg, Color::Rgb(12, 34, 56));
        assert_eq!(cell.bg, Color::Rgb(65, 43, 21));
        assert!(cell.modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn transcript_pager_selection_find_and_mouse_targets_are_stable() {
        let mut state = state();
        state.overlay = Some(Overlay {
            kind: OverlayKind::Transcript,
            title: "Transcript".to_owned(),
            items: Vec::new(),
            selected: 0,
            scroll: 0,
            detail: None,
            loading: false,
            footer: String::new(),
            filter: String::new(),
            filter_cursor: 0,
            transcript: Some(TranscriptSelection {
                lines: vec![
                    "first line".to_owned(),
                    "second draft".to_owned(),
                    "third line".to_owned(),
                ],
                scroll: 0,
                cursor: 1,
                cursor_column: 0,
                preferred_column: None,
                anchor: Some(crate::app::TranscriptPoint { line: 0, column: 0 }),
                selection_unit: TranscriptSelectionUnit::Character,
                last_click: None,
                find_input: true,
                find_query: "draft".to_owned(),
                matches: vec![1],
                match_index: 0,
                prompt_lines: Vec::new(),
                blocks: Vec::new(),
                marked_block: None,
                session_id: String::new(),
                allow_rewind: false,
                detailed: false,
            }),
            picker: None,
            next_cursor: None,
            loading_more: false,
            terminal: None,
            search: None,
        });
        let (text, presentation, _) =
            render_view(&state, 80, 20, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("KL  /  Transcript"), "{text}");
        assert!(text.contains("second draft"), "{text}");
        assert!(text.contains("/ draft"), "{text}");
        assert!(text.contains("y copy"), "{text}");
        let row = line_of(&text, "second draft");
        assert_eq!(
            presentation.hit_map.target_at(5, row),
            Some(HitTarget::PagerLine(1))
        );
    }

    #[test]
    fn transcript_pager_line_highlights_unicode_by_byte_range_without_spilling() {
        let row = Style::default().fg(Color::Red);
        let selection = Style::default().fg(Color::Yellow).bg(Color::Blue);

        let line = render_pager_line("中文abc", 9, row, Some(0..6), selection);
        let text: String = line
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert_eq!(text, "中文abc");
        assert_eq!(line.spans[0].content, "中文");
        assert_eq!(line.spans[0].style, selection);
        assert_eq!(line.spans[1].content, "abc");
        assert_eq!(line.spans[1].style, row);

        let line = render_pager_line("abc", 6, row, Some(1..2), selection);
        let text: String = line
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert_eq!(text, "abc");
        assert_eq!(line.spans[1].content, "b");
        assert_eq!(line.spans[1].style, selection);
        assert_eq!(line.spans[2].style, row);

        let line = render_pager_line("abc", 6, row, Some(1..3), selection);
        assert_eq!(line.spans.last().unwrap().content, "   ");
        assert_eq!(line.spans.last().unwrap().style, selection);
    }

    #[test]
    fn pager_table_selection_highlights_cells_without_pipes() {
        let row = Style::default().fg(Color::Red);
        let selection = Style::default().fg(Color::Yellow).bg(Color::Blue);
        let line =
            render_pager_line_ranges("| alpha | Beta |", 20, row, &[2..7, 10..14], selection);
        assert_eq!(line.spans[0].content, "| ");
        assert_eq!(line.spans[0].style, row);
        assert_eq!(line.spans[1].content, "alpha");
        assert_eq!(line.spans[1].style, selection);
        assert_eq!(line.spans[2].content, " | ");
        assert_eq!(line.spans[2].style, row);
        assert_eq!(line.spans[3].content, "Beta");
        assert_eq!(line.spans[3].style, selection);
        assert_eq!(line.spans[4].content, " |");
        assert_eq!(line.spans[4].style, row);
    }

    #[test]
    fn approval_and_structured_question_modals_render_and_route_clicks() {
        let mut state = state();
        state.modals.push_back(Modal::Approval(ApprovalModal {
            approval_id: "approval-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            name: "shell".to_owned(),
            action: "run tests".to_owned(),
            resource: "cargo test".to_owned(),
            resources: vec!["cargo test".to_owned()],
            reason: "verify patch".to_owned(),
            args: "cargo test --workspace".to_owned(),
            proposed_execpolicy_amendment: None,
            selected: 1,
            fullscreen: false,
            detail_scroll: 0,
        }));
        let (text, presentation, _) =
            render_view(&state, 90, 28, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Action required"), "{text}");
        assert!(text.contains("2. Allow for this session"), "{text}");
        let option_row = line_of(&text, "2. Allow for this session");
        assert_eq!(
            presentation.hit_map.target_at(30, option_row),
            Some(HitTarget::ApprovalOption(1))
        );

        state.modals.clear();
        state.modals.push_back(Modal::UserInput(UserInputModal {
            request_id: "request-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            source: "plan".to_owned(),
            title: "Need input".to_owned(),
            questions: vec![UserQuestion {
                id: "q1".to_owned(),
                header: "Choose work".to_owned(),
                question: "Which checks should run?".to_owned(),
                options: vec![
                    QuestionOption {
                        label: "Write".to_owned(),
                        description: String::new(),
                    },
                    QuestionOption {
                        label: "Test".to_owned(),
                        description: String::new(),
                    },
                ],
                multiple: true,
                allow_other: true,
            }],
            index: 0,
            selected: 0,
            selections: vec![vec!["Write".to_owned()]],
            custom: vec![String::new()],
            custom_cursors: vec![0],
            skipped: vec![false],
            custom_focus: false,
            error: None,
        }));
        let (text, presentation, _) =
            render_view(&state, 90, 28, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Which checks should run?"), "{text}");
        assert!(text.contains("1. [x] Write"), "{text}");
        let option_row = line_of(&text, "1. [x] Write");
        assert_eq!(
            presentation.hit_map.target_at(35, option_row),
            Some(HitTarget::UserInputOption(0))
        );
    }

    #[test]
    fn permission_modal_renders_summary_options_and_click_targets() {
        let mut state = state();
        state.modals.push_back(Modal::Permission(PermissionModal {
            request_id: "permission-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            reason: Some("write generated output".to_owned()),
            permissions: serde_json::from_value(json!({
                "network": {"enabled": true},
                "file_system": {
                    "entries": [{
                        "path": {"type": "path", "path": "out"},
                        "access": "write"
                    }]
                }
            }))
            .unwrap(),
            selected: 1,
            fullscreen: false,
            detail_scroll: 0,
        }));
        let (text, presentation, _) =
            render_view(&state, 90, 28, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Permissions requested"), "{text}");
        assert!(text.contains("write generated output"), "{text}");
        assert!(text.contains("network: enabled"), "{text}");
        assert!(text.contains("write: out"), "{text}");
        let option_row = line_of(&text, "2. Allow for this session");
        assert_eq!(
            presentation.hit_map.target_at(30, option_row),
            Some(HitTarget::PermissionOption(1))
        );
    }

    #[test]
    fn permission_fullscreen_scrolls_long_request_details() {
        let mut state = state();
        let entries = (0..30)
            .map(|index| {
                json!({
                    "path": {"type": "path", "path": format!("out/file-{index}.txt")},
                    "access": "write"
                })
            })
            .collect::<Vec<_>>();
        state.modals.push_back(Modal::Permission(PermissionModal {
            request_id: "permission-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            reason: Some("write generated output".to_owned()),
            permissions: serde_json::from_value(json!({
                "file_system": {"entries": entries}
            }))
            .unwrap(),
            selected: 0,
            fullscreen: true,
            detail_scroll: 10,
        }));
        let (text, _, _) = render_view(&state, 90, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("ctrl+a exit"), "{text}");
        assert!(text.contains("write: out/file-12.txt"), "{text}");
        assert!(!text.contains("write: out/file-0.txt"), "{text}");
        assert!(text.contains("Allow for this session"), "{text}");
    }

    #[test]
    fn confirm_modal_renders_selection_and_click_targets() {
        let mut state = state();
        state.modals.push_back(Modal::Confirm(ConfirmModal {
            title: "Delete session".to_owned(),
            message: "Permanently delete this session?".to_owned(),
            confirm_label: "Delete".to_owned(),
            action: ConfirmAction::DeleteCurrent,
            selected: 1,
            dangerous: true,
        }));
        let (text, presentation, _) =
            render_view(&state, 90, 28, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Delete session"), "{text}");
        assert!(text.contains("2. Delete"), "{text}");
        let row = line_of(&text, "2. Delete");
        assert_eq!(
            presentation.hit_map.target_at(30, row),
            Some(HitTarget::ConfirmOption(1))
        );
    }

    #[test]
    fn project_trust_modal_renders_disclosure_and_protected_choice() {
        let mut state = state();
        state.modals.push_back(Modal::Confirm(ConfirmModal {
            title: "Trust this project?".to_owned(),
            message: "Project rules and settings from D:/repo stay disabled until trusted.\n\nTrusted project settings can run code automatically in future sessions. Continue only if you trust these files.\n\nYour trust decision will be saved.".to_owned(),
            confirm_label: "Trust and continue".to_owned(),
            action: ConfirmAction::TrustProject {
                workspace: "D:/repo".to_owned(),
                project_root: "D:/repo".to_owned(),
            },
            selected: 1,
            dangerous: false,
        }));
        let (text, presentation, _) =
            render_view(&state, 100, 30, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Trust this project?"), "{text}");
        assert!(text.contains("2. Trust and continue"), "{text}");
        let row = line_of(&text, "2. Trust and continue");
        assert_eq!(
            presentation.hit_map.target_at(35, row),
            Some(HitTarget::ConfirmOption(1))
        );
    }

    #[test]
    fn popup_is_anchored_above_composer_and_small_terminals_stay_readable() {
        let mut state = state();
        state.composer.set_text("/he");
        state.popup = Some(Popup {
            kind: PopupKind::Command,
            items: vec![PopupItem {
                label: "/help".to_owned(),
                insert: "/help".to_owned(),
                description: "Show key bindings".to_owned(),
            }],
            selected: 0,
            start_byte: 0,
        });
        let (text, presentation, _) =
            render_view(&state, 80, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("Commands"), "{text}");
        assert!(text.contains("/help"), "{text}");
        let row = line_of(&text, "/help");
        assert_eq!(
            presentation.hit_map.target_at(25, row),
            Some(HitTarget::PopupRow(0))
        );

        let (small, presentation, _) =
            render_view(&state, 20, 5, Duration::ZERO, MotionMode::Animated);
        assert!(small.contains("Terminal too small"), "{small}");
        assert_eq!(presentation.next_frame, None);
    }

    #[test]
    fn inline_history_search_renders_footer_preview_and_match_highlight() {
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

        let mut state = state();
        state.history = vec!["build this draft".to_owned()];
        let send = |state: &mut AppState, code, modifiers| {
            state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
                code, modifiers,
            ))));
        };
        send(&mut state, KeyCode::Char('r'), KeyModifiers::CONTROL);
        for ch in "build".chars() {
            send(&mut state, KeyCode::Char(ch), KeyModifiers::NONE);
        }

        let requester = FrameRequester::new();
        let terminal_profile = profile();
        let ctx = FrameContext {
            elapsed: Duration::ZERO,
            mode: MotionMode::Reduced,
            requester: &requester,
            profile: &terminal_profile,
            focused: true,
        };
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let _ = render(frame, &state, &ctx);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let text = buffer_text(buffer);
        assert!(text.contains("reverse-i-search: build"), "{text}");
        assert!(text.contains("build this draft"), "{text}");
        let row = line_of(&text, "build this draft");
        let line = text.lines().nth(row as usize).unwrap();
        let x = line.find("build this draft").unwrap() as u16;
        assert_eq!(buffer[(x, row)].bg, state.theme.selection);
        assert_eq!(buffer[(x + 6, row)].bg, state.theme.background);
    }

    #[test]
    fn vim_search_renders_footer_and_highlights_matches() {
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

        let mut state = state();
        state.vim_enabled = true;
        state.vim_mode = crate::app::VimMode::Normal;
        state.composer.set_text("one two one");
        state.composer.cursor = 0;
        for ch in "/two".chars() {
            state.handle(AppEvent::Terminal(Event::Key(KeyEvent::new(
                KeyCode::Char(ch),
                KeyModifiers::NONE,
            ))));
        }
        let requester = FrameRequester::new();
        let terminal_profile = profile();
        let ctx = FrameContext {
            elapsed: Duration::ZERO,
            mode: MotionMode::Reduced,
            requester: &requester,
            profile: &terminal_profile,
            focused: true,
        };
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let _ = render(frame, &state, &ctx);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let text = buffer_text(buffer);
        assert!(text.contains("/two"), "{text}");
        assert!(text.contains("one two one"), "{text}");
        let row = line_of(&text, "one two one");
        let line = text.lines().nth(row as usize).unwrap();
        let before = line.find("one two one").unwrap();
        let x = UnicodeWidthStr::width(&line[..before]) as u16 + 4;
        assert_eq!(buffer[(x, row)].bg, state.theme.selection);
        assert_eq!(buffer[(x - 1, row)].bg, state.theme.background);
    }

    #[test]
    fn approval_modal_renders_every_resource() {
        let mut state = state();
        state.modals.push_back(Modal::Approval(ApprovalModal {
            approval_id: "approval-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            name: "apply_patch".to_owned(),
            action: "edit".to_owned(),
            resource: "src/lib.rs".to_owned(),
            resources: vec!["src/lib.rs".to_owned(), "docs/plan.md".to_owned()],
            reason: "edits require approval".to_owned(),
            args: "{}".to_owned(),
            proposed_execpolicy_amendment: None,
            selected: 0,
            fullscreen: false,
            detail_scroll: 0,
        }));
        let (text, _, _) = render_view(&state, 90, 28, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("resource: src/lib.rs"), "{text}");
        assert!(text.contains("resource: docs/plan.md"), "{text}");
        assert!(text.contains("No, continue without running it"), "{text}");
        assert!(
            text.contains("No, and tell KL what to do differently"),
            "{text}"
        );
    }

    fn png_fixture(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([36, 90, 180, 255]));
        let mut encoded = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        encoded.into_inner()
    }

    #[test]
    fn transcript_markdown_image_emits_screen_placement() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("diagram.png"), png_fixture(64, 64)).unwrap();
        let mut state = state();
        state.snapshot.workspace = dir.path().to_string_lossy().into_owned();
        state.graphics = crate::attachments::GraphicsProtocol::Kitty;
        state.terminal_cell_px = Some((8, 16));
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("![Diagram](diagram.png)".to_owned()),
        });

        let (_text, presentation, _) =
            render_view(&state, 80, 24, Duration::ZERO, MotionMode::Reduced);
        assert_eq!(presentation.image_placements.len(), 1);
        let placement = &presentation.image_placements[0];
        assert_eq!(
            placement.protocol,
            crate::attachments::GraphicsProtocol::Kitty
        );
        assert!(placement.area.x >= 2);
        assert!(placement.area.y >= 3);
        assert!(placement.area.right() <= 80);
        assert!(placement.area.bottom() <= 24);
    }

    #[test]
    fn approval_prefix_option_renders_and_routes_clicks() {
        let mut state = state();
        state.modals.push_back(Modal::Approval(ApprovalModal {
            approval_id: "approval-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            name: "shell".to_owned(),
            action: "shell".to_owned(),
            resource: "cargo test --all".to_owned(),
            resources: vec!["cargo test --all".to_owned()],
            reason: "shell commands require approval".to_owned(),
            args: "cargo test --all".to_owned(),
            proposed_execpolicy_amendment: Some(vec![
                "cargo".to_owned(),
                "test".to_owned(),
                "--all".to_owned(),
            ]),
            selected: 1,
            fullscreen: false,
            detail_scroll: 0,
        }));
        let (text, presentation, _) =
            render_view(&state, 110, 30, Duration::ZERO, MotionMode::Reduced);
        let label = "2. Allow commands starting with `cargo test --all`";
        assert!(text.contains(label), "{text}");
        assert!(text.contains("p prefix"), "{text}");
        let option_row = line_of(&text, label);
        assert_eq!(
            presentation.hit_map.target_at(30, option_row),
            Some(HitTarget::ApprovalOption(1))
        );
    }

    #[test]
    fn approval_fullscreen_exposes_long_details_and_scrolls() {
        let mut state = state();
        state.modals.push_back(Modal::Approval(ApprovalModal {
            approval_id: "approval-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            call_id: "call-1".to_owned(),
            name: "shell".to_owned(),
            action: "run".to_owned(),
            resource: "cargo test".to_owned(),
            resources: vec!["cargo test".to_owned()],
            reason: "inspect full output".to_owned(),
            args: (0..30)
                .map(|index| format!("detail-{index}"))
                .collect::<Vec<_>>()
                .join("\n"),
            proposed_execpolicy_amendment: None,
            selected: 0,
            fullscreen: true,
            detail_scroll: 20,
        }));
        let (text, _, _) = render_view(&state, 80, 24, Duration::ZERO, MotionMode::Reduced);
        assert!(text.contains("ctrl+a exit"), "{text}");
        assert!(text.contains("detail-20"), "{text}");
        assert!(!text.contains("detail-0"), "{text}");
        assert!(text.contains("Allow for this session"), "{text}");
    }
}
