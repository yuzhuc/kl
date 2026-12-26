//! Composer-owned reverse history search.

use super::*;

impl HistorySearchState {
    pub fn display_query(&self) -> String {
        self.query.replace('\n', "↵").replace('\t', "⇥")
    }
}

impl AppState {
    pub(super) fn open_inline_history_search(&mut self) -> Vec<AppAction> {
        if !self.modals.is_empty() || self.overlay.is_some() {
            return Vec::new();
        }
        let saved_composer = self.composer.clone();
        let saved_popup = self.popup.take();
        let saved_history_recall_index = self.history_recall_index;
        let saved_history_recall_draft = self.history_recall_draft.clone();
        self.history_recall_index = None;
        self.history_recall_draft.clear();
        self.history_search = Some(HistorySearchState {
            query: String::new(),
            status: HistorySearchStatus::Idle,
            matches: Vec::new(),
            match_index: None,
            next_older: None,
            seen: Vec::new(),
            saved_composer,
            saved_popup,
            saved_history_recall_index,
            saved_history_recall_draft,
        });
        Vec::new()
    }

    pub(super) fn handle_history_search_key(&mut self, key: KeyEvent) -> Vec<AppAction> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc => self.cancel_inline_history_search(),
            KeyCode::Char('c' | 'C') if ctrl => self.cancel_inline_history_search(),
            KeyCode::Char('\u{0003}') if !ctrl && !alt => self.cancel_inline_history_search(),
            KeyCode::Enter if !ctrl && !alt => {
                if self
                    .history_search
                    .as_ref()
                    .is_some_and(|search| search.status == HistorySearchStatus::Match)
                {
                    self.history_search = None;
                    self.reset_history_recall();
                    self.refresh_popup();
                }
            }
            KeyCode::Up => self.move_inline_history_search(-1),
            KeyCode::Down => self.move_inline_history_search(1),
            KeyCode::Backspace => self.edit_inline_history_query(|query| {
                query.pop();
            }),
            KeyCode::Char('h') if ctrl => self.edit_inline_history_query(|query| {
                query.pop();
            }),
            KeyCode::Char('u') if ctrl => self.edit_inline_history_query(String::clear),
            KeyCode::Char(value) if !ctrl && !alt && !value.is_control() => {
                self.edit_inline_history_query(|query| query.push(value));
            }
            _ => {}
        }
        Vec::new()
    }

    pub(super) fn append_inline_history_search(&mut self, text: &str) {
        self.edit_inline_history_query(|query| query.push_str(&text.replace('\r', "")));
    }

    pub(super) fn move_inline_history_search(&mut self, delta: isize) {
        let Some(search) = self.history_search.as_ref() else {
            return;
        };
        if search.query.is_empty() {
            self.restore_inline_history_original();
            if let Some(search) = self.history_search.as_mut() {
                search.status = HistorySearchStatus::Idle;
                search.matches.clear();
                search.match_index = None;
                search.next_older = None;
                search.seen.clear();
            }
            return;
        }
        let query = search.query.to_lowercase();
        if delta >= 0 {
            let Some(index) = search.match_index.and_then(|index| index.checked_sub(1)) else {
                return;
            };
            self.select_inline_history_match(index);
            return;
        }
        if let Some(index) = search
            .match_index
            .and_then(|index| index.checked_add(1))
            .filter(|index| *index < search.matches.len())
        {
            self.select_inline_history_match(index);
            return;
        }
        let start = search.next_older;
        let seen = search.seen.clone();
        let found = start.and_then(|mut cursor| {
            loop {
                let index = cursor;
                let text = self.history.get(index)?.clone();
                let next = index.checked_sub(1);
                if !seen.iter().any(|candidate| candidate == &text)
                    && text.to_lowercase().contains(&query)
                {
                    return Some((index, text, next));
                }
                cursor = next?;
            }
        });
        if let Some((index, text, next_older)) = found {
            if let Some(search) = self.history_search.as_mut() {
                search.matches.push(index);
                search.match_index = Some(search.matches.len() - 1);
                search.next_older = next_older;
                search.seen.push(text.clone());
                search.status = HistorySearchStatus::Match;
            }
            self.composer.set_text(text);
        } else {
            let original = {
                let Some(search) = self.history_search.as_mut() else {
                    return;
                };
                search.next_older = None;
                if search.match_index.is_none() {
                    search.status = HistorySearchStatus::NoMatch;
                    Some(search.saved_composer.clone())
                } else {
                    None
                }
            };
            if let Some(original) = original {
                self.composer = original;
            }
        }
    }

    pub(super) fn edit_inline_history_query(&mut self, edit: impl FnOnce(&mut String)) {
        let query = {
            let Some(search) = self.history_search.as_mut() else {
                return;
            };
            edit(&mut search.query);
            search.matches.clear();
            search.match_index = None;
            search.next_older = None;
            search.seen.clear();
            search.status = HistorySearchStatus::Idle;
            search.query.clone()
        };
        if query.is_empty() {
            self.restore_inline_history_original();
            return;
        }
        let query_lower = query.to_lowercase();
        let found = (0..self.history.len()).rev().find_map(|index| {
            let text = self.history[index].clone();
            text.to_lowercase()
                .contains(&query_lower)
                .then_some((index, text))
        });
        if let Some((index, text)) = found {
            if let Some(search) = self.history_search.as_mut() {
                search.matches.push(index);
                search.match_index = Some(0);
                search.next_older = index.checked_sub(1);
                search.seen.push(text.clone());
                search.status = HistorySearchStatus::Match;
            }
            self.composer.set_text(text);
        } else {
            let original = {
                let Some(search) = self.history_search.as_mut() else {
                    return;
                };
                search.status = HistorySearchStatus::NoMatch;
                search.saved_composer.clone()
            };
            self.composer = original;
        }
    }

    fn select_inline_history_match(&mut self, match_index: usize) {
        let Some(index) = self
            .history_search
            .as_ref()
            .and_then(|search| search.matches.get(match_index).copied())
        else {
            return;
        };
        let Some(text) = self.history.get(index).cloned() else {
            return;
        };
        if let Some(search) = self.history_search.as_mut() {
            search.match_index = Some(match_index);
            search.status = HistorySearchStatus::Match;
        }
        self.composer.set_text(text);
    }

    fn restore_inline_history_original(&mut self) {
        if let Some(search) = self.history_search.as_ref() {
            self.composer = search.saved_composer.clone();
        }
    }

    pub(super) fn cancel_inline_history_search(&mut self) {
        let Some(search) = self.history_search.take() else {
            return;
        };
        self.composer = search.saved_composer;
        self.popup = search.saved_popup;
        self.history_recall_index = search.saved_history_recall_index;
        self.history_recall_draft = search.saved_history_recall_draft;
    }

    pub(crate) fn history_search_highlight_ranges(&self) -> Vec<(usize, usize)> {
        let Some(search) = self.history_search.as_ref() else {
            return Vec::new();
        };
        if search.status != HistorySearchStatus::Match || search.query.is_empty() {
            return Vec::new();
        }
        case_insensitive_match_ranges(&self.composer.text, &search.query)
    }
}

pub(super) fn case_insensitive_match_ranges(text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let query_lower = query
        .chars()
        .flat_map(char::to_lowercase)
        .collect::<String>();
    if query_lower.is_empty() {
        return Vec::new();
    }
    let mut folded = String::new();
    let mut spans = Vec::new();
    for (index, ch) in text.char_indices() {
        let end = index + ch.len_utf8();
        for lower in ch.to_lowercase() {
            let start = folded.len();
            folded.push(lower);
            spans.push((start..folded.len(), index..end));
        }
    }
    let mut ranges = Vec::new();
    let mut search_from = 0;
    while search_from < folded.len() {
        let Some(relative) = folded[search_from..].find(&query_lower) else {
            break;
        };
        let match_start = search_from + relative;
        let match_end = match_start + query_lower.len();
        let Some(first) = spans
            .iter()
            .find(|(folded_range, _)| folded_range.end > match_start)
        else {
            break;
        };
        let Some(last) = spans
            .iter()
            .rev()
            .find(|(folded_range, _)| folded_range.start < match_end)
        else {
            break;
        };
        let range = (first.1.start, last.1.end);
        if ranges.last().copied() != Some(range) {
            ranges.push(range);
        }
        search_from = match_end;
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_ranges_cover_case_and_unicode_text() {
        assert_eq!(
            case_insensitive_match_ranges("Build BUILD", "build"),
            vec![(0, 5), (6, 11)]
        );
        assert_eq!(
            case_insensitive_match_ranges("你好你好", "你好"),
            vec![(0, 6), (6, 12)]
        );
    }
}
