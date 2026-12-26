//! Shared Codex-style widgets composed by every KL screen.

use super::{FrameContext, HitMap, HitTarget};
use crate::motion::loading_glyph;
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub struct ListRow<'a> {
    pub label: &'a str,
    pub description: &'a str,
    pub checked: Option<bool>,
}

pub struct SelectionView<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub filter: Option<&'a str>,
    pub filter_cursor: Option<usize>,
    pub rows: &'a [ListRow<'a>],
    pub selected: usize,
    pub loading: bool,
    pub detail: Option<&'a str>,
    pub footer: &'a str,
    pub empty: &'a str,
}

pub fn render_selection<F>(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    view: &SelectionView<'_>,
    ctx: &FrameContext<'_>,
    hit: &mut HitMap,
    row_target: F,
) where
    F: Fn(usize) -> HitTarget,
{
    let background = Style::default().bg(theme.background).fg(theme.foreground);
    frame.render_widget(Block::default().style(background), area);
    if area.width < 4 || area.height < 2 {
        return;
    }
    let pad = if area.width >= 40 { 2 } else { 1 };
    let x = area.x.saturating_add(pad);
    let width = area.width.saturating_sub(pad.saturating_mul(2)).max(1);
    let mut y = area.y;
    let footer_y = area.y + area.height - 1;
    let lines_bottom = footer_y;

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width(view.title, width as usize),
            Style::default()
                .fg(theme.foreground)
                .add_modifier(Modifier::BOLD),
        )))
        .style(background),
        Rect::new(x, y, width, 1),
    );
    y = y.saturating_add(1);
    if let Some(subtitle) = view.subtitle.filter(|value| !value.is_empty()) {
        if y < lines_bottom {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate_to_width(subtitle, width as usize),
                    Style::default().fg(theme.muted),
                )))
                .style(background),
                Rect::new(x, y, width, 1),
            );
            y = y.saturating_add(1);
        }
    }
    if let Some(filter) = view.filter {
        if y < lines_bottom {
            let prefix = "Search: ";
            let available = (width as usize).saturating_sub(prefix.width());
            let cursor = view.filter_cursor;
            let (shown, cursor_col) = match cursor {
                Some(cursor) => visible_filter_window(filter, cursor, available),
                None => (truncate_to_width(filter, available), 0),
            };
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(prefix, Style::default().fg(theme.muted)),
                    Span::styled(shown, Style::default().fg(theme.foreground)),
                ]))
                .style(background),
                Rect::new(x, y, width, 1),
            );
            if cursor.is_some() && ctx.focused {
                let column = x
                    .saturating_add(prefix.width() as u16)
                    .saturating_add(cursor_col as u16)
                    .min(x + width.saturating_sub(1));
                frame.set_cursor_position((column, y));
            }
            y = y.saturating_add(1);
        }
    }
    if y < lines_bottom {
        y = y.saturating_add(1);
    }

    let list_top = y.min(lines_bottom);
    let body_height = lines_bottom.saturating_sub(list_top);
    let has_detail = view.detail.is_some_and(|value| !value.trim().is_empty())
        && width >= 72
        && body_height >= 4;
    let detail_only = has_detail && view.rows.is_empty() && !view.loading;
    let split = if has_detail && !detail_only {
        ((width as usize) * 11 / 20).max(20) as u16
    } else {
        width
    };
    let list_area = Rect::new(x, list_top, split.min(width), body_height);
    let detail_area = has_detail.then(|| {
        if detail_only {
            Rect::new(x, list_top, width, body_height)
        } else {
            Rect::new(
                x.saturating_add(split).saturating_add(2),
                list_top,
                width.saturating_sub(split).saturating_sub(2),
                body_height,
            )
        }
    });

    if view.loading {
        let glyph = loading_glyph(ctx.elapsed, ctx.mode, ctx.requester);
        render_centered_message(
            frame,
            list_area,
            &format!("{glyph} Loading…"),
            Style::default().fg(theme.muted),
            background,
        );
    } else if view.rows.is_empty() {
        if !detail_only {
            render_centered_message(
                frame,
                list_area,
                view.empty,
                Style::default().fg(theme.muted),
                background,
            );
        }
    } else {
        let selected = view.selected.min(view.rows.len() - 1);
        let viewport = list_area.height as usize;
        let start = selected
            .saturating_sub(viewport.saturating_sub(1) / 2)
            .min(view.rows.len().saturating_sub(viewport));
        for (visible_index, row_index) in (start..view.rows.len()).take(viewport).enumerate() {
            let row = &view.rows[row_index];
            let row_y = list_area.y + visible_index as u16;
            let selected_row = row_index == selected;
            let prefix = if selected_row { "› " } else { "  " };
            let check = match row.checked {
                Some(true) => "■ ",
                Some(false) => "□ ",
                None => "",
            };
            let label_style = if selected_row {
                Style::default()
                    .fg(theme.accent)
                    .bg(theme.selection)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.foreground)
            };
            let row_width = list_area.width as usize;
            let leading_width = (prefix.width() + check.width()).min(row_width);
            let label_budget = row_width.saturating_sub(leading_width);
            let mut label = truncate_to_width(row.label, label_budget);
            let description_budget = label_budget.saturating_sub(label.width().saturating_add(2));
            if !row.description.is_empty() && description_budget >= 8 {
                label = combine_label_description(&label, row.description, label_budget);
            }
            let mut spans = vec![
                Span::styled(prefix, label_style),
                Span::styled(check, label_style.fg(theme.accent)),
                Span::styled(label, label_style),
            ];
            if selected_row {
                spans.push(Span::styled(
                    " ".repeat(row_width.saturating_sub(spans_width(&spans))),
                    label_style,
                ));
            }
            frame.render_widget(
                Paragraph::new(Line::from(spans)).style(if selected_row {
                    background.bg(theme.selection)
                } else {
                    background
                }),
                Rect::new(list_area.x, row_y, list_area.width, 1),
            );
            hit.add(
                Rect::new(list_area.x, row_y, list_area.width, 1),
                row_target(row_index),
            );
        }
    }

    if let Some(detail_area) = detail_area {
        if !detail_only {
            let divider_x = x.saturating_add(split).saturating_add(1);
            let divider_style = Style::default().fg(theme.muted).bg(theme.background);
            for offset in 0..body_height {
                frame.render_widget(
                    Paragraph::new("│").style(divider_style),
                    Rect::new(
                        divider_x.min(area.x + area.width - 1),
                        list_top + offset,
                        1,
                        1,
                    ),
                );
            }
        }
        let detail_lines = view
            .detail
            .unwrap_or_default()
            .lines()
            .map(|line| {
                Line::from(Span::styled(
                    line.to_owned(),
                    Style::default().fg(theme.foreground),
                ))
            })
            .collect::<Vec<_>>();
        frame.render_widget(
            Paragraph::new(Text::from(detail_lines)).style(background),
            detail_area,
        );
    }

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_to_width(view.footer, width as usize),
            Style::default().fg(theme.muted),
        )))
        .style(background),
        Rect::new(x, footer_y, width, 1),
    );
}

pub fn render_footer(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    left: &str,
    right: &str,
    background: Style,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let width = area.width as usize;
    let mut spans = Vec::new();
    if width > left.width() + right.width() {
        spans.push(Span::styled(
            left.to_owned(),
            Style::default().fg(theme.muted),
        ));
        spans.push(Span::styled(
            " ".repeat(width.saturating_sub(left.width() + right.width())),
            Style::default().fg(theme.muted),
        ));
        spans.push(Span::styled(
            right.to_owned(),
            Style::default().fg(theme.muted),
        ));
    } else if right.width() <= width {
        spans.push(Span::styled(
            " ".repeat(width.saturating_sub(right.width())),
            Style::default().fg(theme.muted),
        ));
        spans.push(Span::styled(
            right.to_owned(),
            Style::default().fg(theme.muted),
        ));
    } else {
        spans.push(Span::styled(
            truncate_to_width(left, width),
            Style::default().fg(theme.muted),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)).style(background), area);
}

pub fn centered_rect(area: Rect, desired_width: u16, desired_height: u16) -> Rect {
    let width = desired_width.min(area.width.saturating_sub(2).max(1));
    let height = desired_height.min(area.height.saturating_sub(2).max(1));
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

pub fn modal_block<'a>(title: impl Into<String>, theme: &Theme, border: Color) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border))
        .title(Line::from(Span::styled(
            title.into(),
            Style::default()
                .fg(theme.foreground)
                .add_modifier(Modifier::BOLD),
        )))
        .style(Style::default().bg(theme.background).fg(theme.foreground))
}

pub fn clear_and_block(
    frame: &mut Frame,
    rect: Rect,
    title: impl Into<String>,
    theme: &Theme,
    border: Color,
) -> Rect {
    frame.render_widget(Clear, rect);
    let block = modal_block(title, theme, border);
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    inner
}

pub fn render_centered_message(
    frame: &mut Frame,
    area: Rect,
    message: &str,
    style: Style,
    background: Style,
) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let text = truncate_to_width(message, area.width as usize);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(text, style)))
            .alignment(Alignment::Center)
            .style(background),
        Rect::new(area.x, area.y + area.height / 2, area.width, 1),
    );
}

pub fn truncate_to_width(text: &str, width: usize) -> String {
    let mut output = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let cell = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + cell > width {
            break;
        }
        output.push(ch);
        used += cell;
    }
    output
}

fn combine_label_description(label: &str, description: &str, width: usize) -> String {
    let description = truncate_to_width(description, width);
    let room = width.saturating_sub(label.width() + 2);
    if room == 0 {
        return truncate_to_width(label, width);
    }
    let short = truncate_to_width(description.trim(), room);
    if short.is_empty() {
        truncate_to_width(label, width)
    } else {
        format!("{label}  {short}")
    }
}

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|span| span.content.width()).sum()
}

fn visible_filter_window(text: &str, cursor: usize, width: usize) -> (String, usize) {
    if width == 0 {
        return (String::new(), 0);
    }
    let cursor = cursor.min(text.len());
    let before = &text[..cursor];
    let mut start = cursor;
    let mut used = 0usize;
    for (index, ch) in before.char_indices().rev() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + ch_width > width.saturating_sub(1) {
            break;
        }
        used += ch_width;
        start = index;
    }
    let cursor_col = text[start..cursor].width();
    let mut shown = String::new();
    let mut shown_width = 0usize;
    for ch in text[start..].chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if shown_width + ch_width > width {
            break;
        }
        shown.push(ch);
        shown_width += ch_width;
    }
    (shown, cursor_col.min(width.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::visible_filter_window;

    #[test]
    fn filter_window_keeps_the_edited_cursor_visible() {
        assert_eq!(
            visible_filter_window("abcdef", 5, 4),
            ("cdef".to_owned(), 3)
        );
        assert_eq!(
            visible_filter_window("abcdef", 3, 4),
            ("abcd".to_owned(), 3)
        );
        assert_eq!(visible_filter_window("abc", 3, 8), ("abc".to_owned(), 3));
    }
}
