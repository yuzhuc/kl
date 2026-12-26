use super::{TranscriptPoint, TranscriptSelection, TranscriptSelectionUnit};
use crate::ui::transcript::{self, TableCell};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TableCellPosition {
    pub(super) table_start: usize,
    pub(super) row: usize,
    pub(super) column: usize,
}

#[derive(Clone)]
struct TableRow {
    line: usize,
    logical: Option<usize>,
    cells: Vec<TableCell>,
}

struct TableBlock {
    start_line: usize,
    end_line: usize,
    columns: usize,
    rows: Vec<TableRow>,
    max_row: usize,
}

#[derive(Clone, Copy)]
struct TableSelection {
    min_row: usize,
    max_row: usize,
    min_column: usize,
    max_column: usize,
}

fn line_content(line: &str) -> (usize, &str) {
    let mut offset = if line.starts_with("KL: ") || line.starts_with("    ") {
        4
    } else if line.starts_with("  ") {
        2
    } else {
        0
    };
    loop {
        let Some(rest) = line.get(offset..) else {
            return (line.len(), "");
        };
        let trimmed = rest.trim_start();
        if !trimmed.starts_with('>') {
            return (offset, rest);
        }
        let skipped = rest.len() - trimmed.len() + 1;
        offset += skipped;
        if line.get(offset..).is_some_and(|rest| rest.starts_with(' ')) {
            offset += 1;
        }
    }
}

fn cells_for_line(line: &str) -> Vec<TableCell> {
    let (offset, content) = line_content(line);
    let mut cells = transcript::split_table_cells(content);
    for cell in &mut cells {
        cell.range.start += offset;
        cell.range.end += offset;
        cell.content_range.start += offset;
        cell.content_range.end += offset;
    }
    cells
}

fn empty_cell(at: usize) -> TableCell {
    TableCell {
        raw: String::new(),
        text: String::new(),
        range: at..at,
        content_range: at..at,
    }
}

fn fence_marker(line: &str) -> Option<(char, usize)> {
    let trimmed = line.trim_start();
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let length = trimmed.chars().take_while(|ch| *ch == marker).count();
    (length >= 3).then_some((marker, length))
}

fn fence_transition(fence: &mut Option<(char, usize)>, line: &str) -> bool {
    let trimmed = line.trim_start();
    let Some((marker, length)) = fence_marker(trimmed) else {
        return false;
    };
    let rest = trimmed
        .get(marker.len_utf8() * length..)
        .unwrap_or_default()
        .trim();
    if let Some((open_marker, open_length)) = *fence
        && marker == open_marker
        && length >= open_length
        && rest.is_empty()
    {
        *fence = None;
    } else if fence.is_none() {
        *fence = Some((marker, length));
    }
    true
}

fn parse_block_at(lines: &[String], start: usize) -> Option<TableBlock> {
    if start + 1 >= lines.len() {
        return None;
    }
    let (_, header_content) = line_content(&lines[start]);
    if !transcript::table_line_has_pipe(header_content) {
        return None;
    }
    let header = cells_for_line(&lines[start]);
    if header.len() < 2 {
        return None;
    }
    let (_, delimiter_content) = line_content(&lines[start + 1]);
    if !transcript::table_line_has_pipe(delimiter_content) {
        return None;
    }
    let delimiter = cells_for_line(&lines[start + 1]);
    let alignments = transcript::parse_table_separator(delimiter_content)?;
    if alignments.len() != header.len() {
        return None;
    }

    let columns = header.len();
    let mut rows = vec![
        TableRow {
            line: start,
            logical: Some(0),
            cells: header,
        },
        TableRow {
            line: start + 1,
            logical: None,
            cells: delimiter,
        },
    ];
    let mut index = start + 2;
    let mut logical = 1;
    while index < lines.len() {
        let (_, content) = line_content(&lines[index]);
        if content.trim().is_empty() || !transcript::table_line_has_pipe(content) {
            break;
        }
        let mut cells = cells_for_line(&lines[index]);
        cells.resize(columns, empty_cell(lines[index].len()));
        cells.truncate(columns);
        rows.push(TableRow {
            line: index,
            logical: Some(logical),
            cells,
        });
        logical += 1;
        index += 1;
    }
    Some(TableBlock {
        start_line: start,
        end_line: index.saturating_sub(1),
        columns,
        rows,
        max_row: logical.saturating_sub(1),
    })
}

fn find_block(lines: &[String], target: usize) -> Option<TableBlock> {
    let mut fence = None;
    let mut index = 0;
    while index < lines.len() {
        let (_, content) = line_content(&lines[index]);
        if fence_transition(&mut fence, content) {
            index += 1;
            continue;
        }
        if fence.is_some() {
            index += 1;
            continue;
        }
        if let Some(block) = parse_block_at(lines, index) {
            if target >= block.start_line && target <= block.end_line {
                return Some(block);
            }
            index = block.end_line + 1;
            continue;
        }
        index += 1;
    }
    None
}

impl TableRow {
    fn column_at(&self, column: usize) -> Option<usize> {
        if self.cells.is_empty() {
            return None;
        }
        for (index, cell) in self.cells.iter().enumerate() {
            if cell.content_range.start <= column && column <= cell.content_range.end {
                return Some(index);
            }
        }
        self.cells
            .iter()
            .position(|cell| column < cell.content_range.start)
            .map(|index| index.saturating_sub(1))
            .or_else(|| Some(self.cells.len().saturating_sub(1)))
    }
}

impl TableBlock {
    fn cell_at(&self, point: TranscriptPoint) -> Option<TableCellPosition> {
        let row = self.rows.iter().find(|row| row.line == point.line)?;
        let column = row.column_at(point.column)?;
        Some(TableCellPosition {
            table_start: self.start_line,
            row: row.logical.unwrap_or(0),
            column,
        })
    }

    fn cell_point(&self, logical_row: usize, column: usize) -> Option<(usize, usize)> {
        let row = self
            .rows
            .iter()
            .find(|candidate| candidate.logical == Some(logical_row))?;
        let cell = row.cells.get(column)?;
        let column = if cell.raw.is_empty() {
            cell.content_range.start
        } else {
            cell.range.start
        };
        Some((row.line, column))
    }

    fn cell_raw(&self, row: usize, column: usize) -> &str {
        self.rows
            .iter()
            .find(|candidate| candidate.logical == Some(row))
            .and_then(|row| row.cells.get(column))
            .map_or("", |cell| cell.raw.as_str())
    }

    fn selection(
        &self,
        anchor: TableCellPosition,
        active: TableCellPosition,
    ) -> Option<TableSelection> {
        (anchor.table_start == self.start_line && active.table_start == self.start_line).then_some(
            TableSelection {
                min_row: anchor.row.min(active.row),
                max_row: anchor.row.max(active.row),
                min_column: anchor.column.min(active.column),
                max_column: anchor.column.max(active.column),
            },
        )
    }

    fn markdown(&self, selection: TableSelection) -> String {
        let mut rows = Vec::new();
        let mut header = vec![String::new(); self.columns];
        if selection.min_row == 0 {
            for (column, cell) in header
                .iter_mut()
                .enumerate()
                .take(selection.max_column + 1)
                .skip(selection.min_column)
            {
                *cell = self.cell_raw(0, column).to_owned();
            }
        }
        rows.push(format!("| {} |", header.join(" | ")));

        let delimiter = self
            .rows
            .iter()
            .find(|row| row.logical.is_none())
            .map(|row| {
                (0..self.columns)
                    .map(|column| {
                        let cell = row.cells.get(column);
                        cell.filter(|cell| !cell.raw.is_empty())
                            .map_or_else(|| "---".to_owned(), |cell| cell.raw.clone())
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(|| vec!["---".to_owned(); self.columns]);
        rows.push(format!("|{}|", delimiter.join("|")));

        for row in selection.min_row.max(1)..=selection.max_row {
            let mut cells = vec![String::new(); self.columns];
            for (column, cell) in cells
                .iter_mut()
                .enumerate()
                .take(selection.max_column + 1)
                .skip(selection.min_column)
            {
                *cell = self.cell_raw(row, column).to_owned();
            }
            rows.push(format!("| {} |", cells.join(" | ")));
        }
        rows.join("\n")
    }

    fn line_ranges(&self, selection: TableSelection, line: usize) -> Vec<Range<usize>> {
        let Some(row) = self.rows.iter().find(|row| row.line == line) else {
            return Vec::new();
        };
        let Some(logical) = row.logical else {
            return Vec::new();
        };
        if logical < selection.min_row || logical > selection.max_row {
            return Vec::new();
        }
        let mut ranges = Vec::new();
        for column in selection.min_column..=selection.max_column {
            if let Some(cell) = row.cells.get(column) {
                let range = if cell.raw.is_empty() {
                    cell.content_range.clone()
                } else {
                    cell.range.clone()
                };
                if range.start < range.end {
                    ranges.push(range);
                }
            }
        }
        ranges
    }
}

fn block_for_point(
    lines: &[String],
    point: TranscriptPoint,
) -> Option<(TableBlock, TableCellPosition)> {
    let block = find_block(lines, point.line)?;
    let cell = block.cell_at(point)?;
    Some((block, cell))
}

pub(super) fn cell_key(lines: &[String], point: TranscriptPoint) -> Option<(usize, usize, usize)> {
    let (_, cell) = block_for_point(lines, point)?;
    Some((cell.table_start, cell.row, cell.column))
}

pub(super) fn snap_to_cell(lines: &[String], point: TranscriptPoint) -> Option<TranscriptPoint> {
    let (block, cell) = block_for_point(lines, point)?;
    let (line, column) = block.cell_point(cell.row, cell.column)?;
    Some(TranscriptPoint { line, column })
}

pub(super) fn sync_selection_unit(transcript: &mut TranscriptSelection) {
    if transcript.selection_unit == TranscriptSelectionUnit::Line || transcript.anchor.is_none() {
        return;
    }
    let anchor = transcript.anchor;
    let cursor = super::transcript_cursor_point(transcript);
    let anchor_key = anchor.and_then(|point| cell_key(&transcript.lines, point));
    let cursor_key = cell_key(&transcript.lines, cursor);
    match (anchor_key, cursor_key) {
        (Some((table, row, column)), Some((other, other_row, other_column))) if table == other => {
            if (row, column) != (other_row, other_column) {
                transcript.selection_unit = TranscriptSelectionUnit::Table;
            }
        }
        _ if transcript.selection_unit == TranscriptSelectionUnit::Table => {
            transcript.selection_unit = TranscriptSelectionUnit::Character;
        }
        _ => {}
    }
}

pub(super) fn move_cell(transcript: &mut TranscriptSelection, dx: isize, dy: isize) -> bool {
    let cursor = super::transcript_cursor_point(transcript);
    let Some((block, active)) = block_for_point(&transcript.lines, cursor) else {
        return false;
    };
    let row = if dy < 0 {
        active.row.saturating_sub(dy.unsigned_abs())
    } else if dy > 0 {
        active.row.saturating_add(dy as usize).min(block.max_row)
    } else {
        active.row
    };
    let column = if dx < 0 {
        active.column.saturating_sub(dx.unsigned_abs())
    } else if dx > 0 {
        active
            .column
            .saturating_add(dx as usize)
            .min(block.columns.saturating_sub(1))
    } else {
        active.column
    };
    let Some((line, column)) = block.cell_point(row, column) else {
        return false;
    };
    if transcript.anchor.is_none() {
        transcript.anchor = Some(cursor);
    }
    transcript.cursor = line;
    transcript.cursor_column = column;
    transcript.preferred_column = None;
    true
}

pub(super) fn selected_text(transcript: &TranscriptSelection) -> Option<String> {
    let anchor = transcript.anchor?;
    let cursor = super::transcript_cursor_point(transcript);
    let (block, anchor_cell) = block_for_point(&transcript.lines, anchor)?;
    let cursor_cell = block.cell_at(cursor)?;
    if anchor_cell.table_start != cursor_cell.table_start {
        return None;
    }
    if (anchor_cell.row, anchor_cell.column) == (cursor_cell.row, cursor_cell.column) {
        return Some(
            block
                .cell_raw(anchor_cell.row, anchor_cell.column)
                .to_owned(),
        );
    }
    let selection = block.selection(anchor_cell, cursor_cell)?;
    Some(block.markdown(selection))
}

pub(super) fn line_ranges(
    transcript: &TranscriptSelection,
    line: usize,
) -> Option<Vec<Range<usize>>> {
    let anchor = transcript.anchor?;
    let cursor = super::transcript_cursor_point(transcript);
    let (block, anchor_cell) = block_for_point(&transcript.lines, anchor)?;
    let cursor_cell = block.cell_at(cursor)?;
    if anchor_cell.table_start != cursor_cell.table_start {
        return None;
    }
    let selection = block.selection(anchor_cell, cursor_cell)?;
    Some(block.line_ranges(selection, line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{TranscriptPoint, TranscriptSelection, TranscriptSelectionUnit};

    fn transcript(lines: &[&str]) -> TranscriptSelection {
        TranscriptSelection {
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            scroll: 0,
            cursor: 0,
            cursor_column: 0,
            preferred_column: None,
            anchor: None,
            selection_unit: TranscriptSelectionUnit::Character,
            last_click: None,
            find_input: false,
            find_query: String::new(),
            matches: Vec::new(),
            match_index: 0,
            prompt_lines: Vec::new(),
            blocks: Vec::new(),
            marked_block: None,
            session_id: String::new(),
            allow_rewind: false,
            detailed: false,
        }
    }

    fn select(
        transcript: &mut TranscriptSelection,
        anchor: (usize, usize),
        cursor: (usize, usize),
    ) {
        transcript.anchor = Some(TranscriptPoint {
            line: anchor.0,
            column: anchor.1,
        });
        transcript.cursor = cursor.0;
        transcript.cursor_column = cursor.1;
        transcript.selection_unit = TranscriptSelectionUnit::Table;
    }

    #[test]
    fn table_selection_copies_rectangle_and_escaped_pipes() {
        let lines = [
            "KL: | Left | Right |",
            "    |---|---|",
            "    | alpha | Beta |",
            "    | Gamma | delta |",
        ];
        let mut selection = transcript(&lines);
        select(&mut selection, (2, 6), (3, 16));
        assert_eq!(
            super::super::transcript_selected_text(&selection).as_deref(),
            Some("|  |  |\n|---|---|\n| alpha | Beta |\n| Gamma | delta |")
        );

        let escaped = ["| A | B |", "|---|---|", r"| a\|b | Value |"];
        let mut selection = transcript(&escaped);
        select(&mut selection, (2, 2), (2, 10));
        assert_eq!(
            super::super::transcript_selected_text(&selection).as_deref(),
            Some("|  |  |\n|---|---|\n| a\\|b | Value |")
        );
    }

    #[test]
    fn table_selection_single_cell_and_line_ranges_stay_inside_cells() {
        let mut transcript = transcript(&[
            "    | Left | Right |",
            "    |---|---|",
            "    | alpha | Beta |",
        ]);
        select(&mut transcript, (2, 14), (2, 14));
        assert_eq!(
            super::super::transcript_selected_text(&transcript).as_deref(),
            Some("Beta")
        );

        select(&mut transcript, (2, 6), (2, 14));
        let ranges = line_ranges(&transcript, 2).unwrap();
        assert_eq!(ranges.len(), 2);
        assert_eq!(&transcript.lines[2][ranges[0].clone()], "alpha");
        assert_eq!(&transcript.lines[2][ranges[1].clone()], "Beta");
        assert!(line_ranges(&transcript, 0).unwrap().is_empty());
    }

    #[test]
    fn table_parser_skips_fenced_code_and_handles_wrapped_transcript_rows() {
        let lines = [
            "KL: ```text",
            "    | A | B |",
            "    |---|---|",
            "    | one | two |",
            "    ```",
            "KL: | C | D |",
            "    |---|---|",
            "    | three | four |",
        ];
        let mut transcript = transcript(&lines);
        select(&mut transcript, (7, 6), (7, 6));
        assert_eq!(
            super::super::transcript_selected_text(&transcript).as_deref(),
            Some("three")
        );
        assert!(cell_key(&transcript.lines, TranscriptPoint { line: 1, column: 6 }).is_none());
    }
}
