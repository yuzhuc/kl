//! Core-backed background terminal pane.

use super::*;
use std::fmt;

const TERMINAL_READ_LIMIT: usize = 64 * 1024;
const MAX_TERMINAL_OUTPUT_BYTES: usize = 256 * 1024;
const MAX_TERMINAL_PASTE_BYTES: usize = 256 * 1024;
const MAX_TERMINAL_SCROLLBACK_ROWS: usize = 4096;
const MAX_PENDING_TERMINAL_EVENTS: usize = 64;

pub struct TerminalPane {
    pub info: ProcessInfo,
    pub output: String,
    pub cursor: u64,
    pub scroll: usize,
    pub truncated: bool,
    pub resync_pending: bool,
    pub pending_events: Vec<ProcessEventParams>,
    pub error: Option<String>,
    parser: vt100::Parser,
    max_scroll: usize,
}

impl TerminalPane {
    pub fn new(info: ProcessInfo) -> Self {
        Self::with_size(info, 24, 80)
    }

    fn with_size(info: ProcessInfo, rows: u16, cols: u16) -> Self {
        let rows = rows.clamp(1, 500);
        let cols = cols.clamp(1, 500);
        Self {
            info,
            output: String::new(),
            cursor: 0,
            scroll: 0,
            truncated: false,
            resync_pending: false,
            pending_events: Vec::new(),
            error: None,
            parser: vt100::Parser::new(rows, cols, MAX_TERMINAL_SCROLLBACK_ROWS),
            max_scroll: 0,
        }
    }

    pub fn running(&self) -> bool {
        self.info.status == ProcessStatus::Running
    }

    pub fn footer(&self) -> &'static str {
        if self.running() && self.info.pty {
            "Esc/keys → PTY · Ctrl+] back · Shift+↑↓ scroll · Ctrl+R resize · Ctrl+T stop"
        } else if self.running() {
            "Esc/keys → input · Ctrl+] back · Shift+↑↓ scroll · Ctrl+T stop"
        } else {
            "↑↓ scroll · Esc back to processes"
        }
    }

    pub fn append_output(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        process_terminal_output(&mut self.parser, self.info.pty, text);
        self.output.push_str(text);
        self.trim_output();
        self.sync_scroll_bounds(self.scroll);
    }

    pub fn replace_output(&mut self, text: &str) {
        let (rows, cols) = self.parser.screen().size();
        self.parser = vt100::Parser::new(rows, cols, MAX_TERMINAL_SCROLLBACK_ROWS);
        self.output.clear();
        self.scroll = 0;
        self.truncated = false;
        self.append_output(text);
        self.sync_scroll_bounds(0);
    }

    pub fn set_size(&mut self, rows: u16, cols: u16) {
        let rows = rows.clamp(1, 500);
        let cols = cols.clamp(1, 500);
        self.parser.set_size(rows, cols);
        self.sync_scroll_bounds(self.scroll);
    }

    pub fn scroll_by(&mut self, delta: isize) {
        let next = if delta < 0 {
            self.scroll.saturating_sub(delta.unsigned_abs())
        } else {
            self.scroll.saturating_add(delta as usize)
        };
        self.sync_scroll_bounds(next);
    }

    pub fn scroll_to_top(&mut self) {
        self.sync_scroll_bounds(usize::MAX);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.sync_scroll_bounds(0);
    }

    pub fn max_scroll(&self) -> usize {
        self.max_scroll
    }

    pub(crate) fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    fn rows(&self) -> usize {
        usize::from(self.parser.screen().size().0)
    }

    fn trim_output(&mut self) {
        if self.output.len() <= MAX_TERMINAL_OUTPUT_BYTES {
            return;
        }
        let mut cut = self.output.len() - MAX_TERMINAL_OUTPUT_BYTES;
        while cut < self.output.len() && !self.output.is_char_boundary(cut) {
            cut += 1;
        }
        self.output.drain(..cut);
        self.truncated = true;
    }

    fn sync_scroll_bounds(&mut self, requested: usize) {
        self.parser.set_scrollback(usize::MAX);
        self.max_scroll = self.parser.screen().scrollback();
        self.parser.set_scrollback(requested);
        self.scroll = self.parser.screen().scrollback();
    }
}

impl Clone for TerminalPane {
    fn clone(&self) -> Self {
        let (rows, cols) = self.parser.screen().size();
        let mut cloned = Self::with_size(self.info.clone(), rows, cols);
        // shortcut: clones replay the bounded output tail, so scrollback older than the cap is not copied.
        process_terminal_output(&mut cloned.parser, cloned.info.pty, &self.output);
        cloned.output = self.output.clone();
        cloned.cursor = self.cursor;
        cloned.scroll = self.scroll;
        cloned.truncated = self.truncated;
        cloned.resync_pending = self.resync_pending;
        cloned.pending_events = self.pending_events.clone();
        cloned.error = self.error.clone();
        cloned.sync_scroll_bounds(self.scroll);
        cloned
    }
}

impl fmt::Debug for TerminalPane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TerminalPane")
            .field("info", &self.info)
            .field("output_len", &self.output.len())
            .field("cursor", &self.cursor)
            .field("scroll", &self.scroll)
            .field("max_scroll", &self.max_scroll)
            .field("truncated", &self.truncated)
            .field("resync_pending", &self.resync_pending)
            .field("pending_events_len", &self.pending_events.len())
            .field("error", &self.error)
            .field("screen_size", &self.parser.screen().size())
            .field("screen_scrollback", &self.parser.screen().scrollback())
            .finish()
    }
}

impl PartialEq for TerminalPane {
    fn eq(&self, other: &Self) -> bool {
        self.info == other.info
            && self.output == other.output
            && self.cursor == other.cursor
            && self.scroll == other.scroll
            && self.max_scroll == other.max_scroll
            && self.truncated == other.truncated
            && self.resync_pending == other.resync_pending
            && self.pending_events == other.pending_events
            && self.error == other.error
            && self.parser.screen().size() == other.parser.screen().size()
            && self.parser.screen().state_formatted() == other.parser.screen().state_formatted()
    }
}

enum TerminalKeyEffect {
    None,
    Back,
    Write(String),
    Resize,
    Terminate,
}

impl AppState {
    pub(super) fn open_terminal_pane(&mut self, info: ProcessInfo) -> Vec<AppAction> {
        let id = info.id.clone();
        let resize = info.status == ProcessStatus::Running && info.pty;
        let (rows, cols) = terminal_screen_size(self.terminal_cols, self.terminal_rows);
        let mut overlay = Overlay::loading(OverlayKind::Terminal);
        overlay.loading = true;
        overlay.terminal = Some(TerminalPane::with_size(info, rows, cols));
        self.overlay = Some(overlay);
        let mut actions = vec![self.terminal_read_action(&id, true, 0)];
        if resize {
            actions.push(self.terminal_resize_action(&id));
        }
        actions
    }

    pub(super) fn has_terminal_pane(&self) -> bool {
        self.overlay.as_ref().is_some_and(|overlay| {
            overlay.kind == OverlayKind::Terminal && overlay.terminal.is_some()
        })
    }

    pub(super) fn terminal_key(&mut self, key: KeyEvent) -> Vec<AppAction> {
        let Some(id) = self
            .overlay
            .as_ref()
            .and_then(|overlay| overlay.terminal.as_ref())
            .map(|pane| pane.info.id.clone())
        else {
            return Vec::new();
        };
        let mut effect = TerminalKeyEffect::None;
        if let Some(pane) = self
            .overlay
            .as_mut()
            .and_then(|overlay| overlay.terminal.as_mut())
        {
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            let shift = key.modifiers.contains(KeyModifiers::SHIFT);
            let back = ctrl && matches!(key.code, KeyCode::Char(']'));
            if back {
                effect = TerminalKeyEffect::Back;
            } else if ctrl && matches!(key.code, KeyCode::Char('r')) {
                if pane.running() && pane.info.pty {
                    effect = TerminalKeyEffect::Resize;
                }
            } else if ctrl && matches!(key.code, KeyCode::Char('t')) {
                if pane.running() {
                    effect = TerminalKeyEffect::Terminate;
                }
            } else if !pane.running() {
                if matches!(key.code, KeyCode::Esc) {
                    effect = TerminalKeyEffect::Back;
                } else {
                    scroll_terminal_key(pane, &key);
                }
            } else if shift && scroll_terminal_key(pane, &key) {
            } else if let Some(wire) = terminal_key_wire(pane, &key) {
                effect = TerminalKeyEffect::Write(wire);
            }
            if !matches!(effect, TerminalKeyEffect::None | TerminalKeyEffect::Back) {
                pane.error = None;
            }
        }
        match effect {
            TerminalKeyEffect::None => Vec::new(),
            TerminalKeyEffect::Back => self.open_overlay(OverlayKind::Ps),
            TerminalKeyEffect::Write(wire) => {
                vec![self.terminal_write_action(&id, &wire)]
            }
            TerminalKeyEffect::Resize => vec![self.terminal_resize_action(&id)],
            TerminalKeyEffect::Terminate => vec![self.terminal_terminate_action(&id)],
        }
    }

    pub(super) fn terminal_paste(&mut self, text: &str) -> Vec<AppAction> {
        let Some(pane) = self
            .overlay
            .as_mut()
            .filter(|overlay| overlay.kind == OverlayKind::Terminal)
            .and_then(|overlay| overlay.terminal.as_mut())
        else {
            return Vec::new();
        };
        if !pane.running() {
            return Vec::new();
        }
        let wire = terminal_paste_wire(text, pane.screen().bracketed_paste());
        if wire.is_empty() {
            return Vec::new();
        }
        pane.error = None;
        let process_id = pane.info.id.clone();
        vec![self.terminal_write_action(&process_id, &wire)]
    }

    pub(super) fn terminal_resize(&mut self, cols: u16, rows: u16) -> Vec<AppAction> {
        self.terminal_cols = cols;
        self.terminal_rows = rows;
        self.terminal_cell_px = crate::terminal::cell_pixels();
        let (screen_rows, screen_cols) = terminal_screen_size(cols, rows);
        let Some(id) = self
            .overlay
            .as_mut()
            .filter(|overlay| overlay.kind == OverlayKind::Terminal)
            .and_then(|overlay| overlay.terminal.as_mut())
            .and_then(|pane| {
                pane.set_size(screen_rows, screen_cols);
                (pane.running() && pane.info.pty).then(|| pane.info.id.clone())
            })
        else {
            return Vec::new();
        };
        vec![self.terminal_resize_action(&id)]
    }

    pub(super) fn terminal_refresh_after_reconnect(&mut self) -> Option<AppAction> {
        let id = {
            let overlay = self.overlay.as_mut()?;
            if overlay.kind != OverlayKind::Terminal {
                return None;
            }
            let pane = overlay.terminal.as_mut()?;
            overlay.loading = true;
            pane.pending_events.clear();
            pane.resync_pending = false;
            pane.info.id.clone()
        };
        Some(self.terminal_read_action(&id, true, 0))
    }

    pub(super) fn apply_terminal_read_result(
        &mut self,
        process_id: &str,
        result: Result<Value, String>,
    ) -> Vec<AppAction> {
        let parsed = result.and_then(|value| {
            serde_json::from_value::<ProcessReadResult>(value)
                .map_err(|error| format!("invalid process read response: {error}"))
        });
        let mut next_cursor = None;
        {
            let Some(overlay) = self.overlay.as_mut() else {
                return Vec::new();
            };
            if overlay.kind != OverlayKind::Terminal {
                return Vec::new();
            }
            let Some(pane) = overlay.terminal.as_mut() else {
                return Vec::new();
            };
            if pane.info.id != process_id {
                return Vec::new();
            }
            let was_loading = overlay.loading;
            overlay.loading = false;
            match parsed {
                Ok(read) => {
                    let output_len = read.output.len();
                    let previous_cursor = pane.cursor;
                    pane.error = None;
                    pane.info = read.process;
                    let mut need_read = false;
                    if was_loading {
                        pane.replace_output(&read.output);
                        pane.cursor = read.next_cursor;
                        pane.truncated = read.truncated || pane.info.output_truncated;
                    } else {
                        if read.truncated {
                            pane.replace_output("");
                            pane.truncated = true;
                        }
                        pane.append_output(&read.output);
                        pane.truncated |= read.truncated || pane.info.output_truncated;
                        pane.cursor = read.next_cursor;
                        if read.next_cursor > previous_cursor && output_len >= TERMINAL_READ_LIMIT {
                            need_read = true;
                        }
                    }
                    let pending = std::mem::take(&mut pane.pending_events);
                    for event in pending {
                        need_read |= apply_terminal_event(pane, event);
                    }
                    if need_read {
                        pane.resync_pending = true;
                        next_cursor = Some(pane.cursor);
                    } else {
                        pane.resync_pending = false;
                    }
                }
                Err(error) => {
                    pane.error = Some(error);
                    pane.resync_pending = false;
                }
            }
        }
        next_cursor
            .map(|cursor| vec![self.terminal_read_action(process_id, false, cursor)])
            .unwrap_or_default()
    }

    pub(super) fn handle_process_event(&mut self, params: Value) -> Vec<AppAction> {
        let Ok(event) = serde_json::from_value::<ProcessEventParams>(params) else {
            return Vec::new();
        };
        if event.session_id != self.snapshot.session_id {
            return Vec::new();
        }
        let process_id = event.process.id.clone();
        let mut next_cursor = None;
        {
            let Some(overlay) = self.overlay.as_mut() else {
                return Vec::new();
            };
            if overlay.kind != OverlayKind::Terminal {
                return Vec::new();
            }
            let Some(pane) = overlay.terminal.as_mut() else {
                return Vec::new();
            };
            if pane.info.id != event.process.id {
                return Vec::new();
            }
            if overlay.loading || pane.resync_pending {
                if pane.pending_events.len() >= MAX_PENDING_TERMINAL_EVENTS {
                    pane.pending_events.remove(0);
                }
                pane.pending_events.push(event);
                return Vec::new();
            }
            if apply_terminal_event(pane, event) && !pane.resync_pending {
                pane.resync_pending = true;
                next_cursor = Some(pane.cursor);
            }
        }
        next_cursor
            .map(|cursor| vec![self.terminal_read_action(&process_id, false, cursor)])
            .unwrap_or_default()
    }

    pub(super) fn apply_terminal_process_result(
        &mut self,
        process_id: &str,
        result: Result<Value, String>,
    ) {
        let Some(pane) = self
            .overlay
            .as_mut()
            .filter(|overlay| overlay.kind == OverlayKind::Terminal)
            .and_then(|overlay| overlay.terminal.as_mut())
        else {
            return;
        };
        if pane.info.id != process_id {
            return;
        }
        match result.and_then(|value| {
            serde_json::from_value::<ProcessInfo>(
                value.get("process").cloned().unwrap_or(Value::Null),
            )
            .map_err(|error| format!("invalid process response: {error}"))
        }) {
            Ok(info) => {
                pane.info = info;
                pane.error = None;
            }
            Err(error) => pane.error = Some(error),
        }
    }

    fn terminal_read_action(&self, process_id: &str, tail: bool, cursor: u64) -> AppAction {
        self.rpc_action(
            RpcTag::TerminalRead {
                process_id: process_id.to_owned(),
            },
            methods::PROCESS_READ,
            json!({
                "process_id": process_id,
                "cursor": cursor,
                "limit": TERMINAL_READ_LIMIT,
                "tail": tail
            }),
        )
    }

    fn terminal_write_action(&self, process_id: &str, input: &str) -> AppAction {
        self.rpc_action(
            RpcTag::TerminalWrite {
                process_id: process_id.to_owned(),
            },
            methods::PROCESS_WRITE,
            json!({"process_id": process_id, "input": input}),
        )
    }

    fn terminal_resize_action(&self, process_id: &str) -> AppAction {
        let (rows, cols) = terminal_screen_size(self.terminal_cols, self.terminal_rows);
        self.rpc_action(
            RpcTag::TerminalResize {
                process_id: process_id.to_owned(),
            },
            methods::PROCESS_RESIZE,
            json!({"process_id": process_id, "rows": rows, "cols": cols}),
        )
    }

    fn terminal_terminate_action(&self, process_id: &str) -> AppAction {
        self.rpc_action(
            RpcTag::TerminalTerminate {
                process_id: process_id.to_owned(),
            },
            methods::PROCESS_TERMINATE,
            json!({"process_id": process_id}),
        )
    }
}

fn process_terminal_output(parser: &mut vt100::Parser, pty: bool, text: &str) {
    if pty {
        parser.process(text.as_bytes());
    } else {
        parser.process(text.replace('\n', "\r\n").as_bytes());
    }
}

fn terminal_screen_size(cols: u16, rows: u16) -> (u16, u16) {
    let pad: u16 = if cols >= 40 { 2 } else { 1 };
    let screen_cols = cols.saturating_sub(pad.saturating_mul(2)).clamp(1, 500);
    let screen_rows = rows.saturating_sub(2).clamp(1, 500);
    (screen_rows, screen_cols)
}

fn scroll_terminal_key(pane: &mut TerminalPane, key: &KeyEvent) -> bool {
    let page = pane.rows().saturating_sub(1).max(1) as isize;
    match key.code {
        KeyCode::Up => pane.scroll_by(1),
        KeyCode::Down => pane.scroll_by(-1),
        KeyCode::PageUp => pane.scroll_by(page),
        KeyCode::PageDown => pane.scroll_by(-page),
        KeyCode::Home => pane.scroll_to_top(),
        KeyCode::End => pane.scroll_to_bottom(),
        _ => return false,
    }
    true
}

fn terminal_key_wire(pane: &TerminalPane, key: &KeyEvent) -> Option<String> {
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let application_cursor = pane.screen().application_cursor();
    let base = match key.code {
        KeyCode::Esc => "\x1b".to_owned(),
        KeyCode::Enter => "\r".to_owned(),
        KeyCode::Backspace if ctrl => "\x17".to_owned(),
        KeyCode::Backspace => "\x7f".to_owned(),
        KeyCode::Tab if key.modifiers.contains(KeyModifiers::SHIFT) => "\x1b[Z".to_owned(),
        KeyCode::Tab => "\t".to_owned(),
        KeyCode::BackTab => "\x1b[Z".to_owned(),
        KeyCode::Insert => "\x1b[2~".to_owned(),
        KeyCode::Delete => "\x1b[3~".to_owned(),
        KeyCode::Home => cursor_key(application_cursor, 'H'),
        KeyCode::End => cursor_key(application_cursor, 'F'),
        KeyCode::PageUp => "\x1b[5~".to_owned(),
        KeyCode::PageDown => "\x1b[6~".to_owned(),
        KeyCode::Up => cursor_key(application_cursor, 'A'),
        KeyCode::Down => cursor_key(application_cursor, 'B'),
        KeyCode::Right => cursor_key(application_cursor, 'C'),
        KeyCode::Left => cursor_key(application_cursor, 'D'),
        KeyCode::F(number) => function_key(number)?.to_owned(),
        KeyCode::Null => "\0".to_owned(),
        KeyCode::Char(ch) if ctrl => control_char(ch)?.to_string(),
        KeyCode::Char(ch) => ch.to_string(),
        _ => return None,
    };
    Some(if alt { format!("\x1b{base}") } else { base })
}

fn cursor_key(application_cursor: bool, suffix: char) -> String {
    if application_cursor {
        format!("\x1bO{suffix}")
    } else {
        format!("\x1b[{suffix}")
    }
}

fn control_char(ch: char) -> Option<char> {
    match ch.to_ascii_uppercase() {
        '@' | ' ' => Some('\0'),
        'A'..='Z' => {
            let upper = ch.to_ascii_uppercase() as u8;
            Some(char::from(upper - b'@'))
        }
        '[' => Some('\x1b'),
        '\\' => Some('\x1c'),
        ']' => Some('\x1d'),
        '^' => Some('\x1e'),
        '_' => Some('\x1f'),
        '?' => Some('\x7f'),
        _ => None,
    }
}

fn function_key(number: u8) -> Option<&'static str> {
    match number {
        1 => Some("\x1bOP"),
        2 => Some("\x1bOQ"),
        3 => Some("\x1bOR"),
        4 => Some("\x1bOS"),
        5 => Some("\x1b[15~"),
        6 => Some("\x1b[17~"),
        7 => Some("\x1b[18~"),
        8 => Some("\x1b[19~"),
        9 => Some("\x1b[20~"),
        10 => Some("\x1b[21~"),
        11 => Some("\x1b[23~"),
        12 => Some("\x1b[24~"),
        _ => None,
    }
}

fn terminal_paste_wire(text: &str, bracketed: bool) -> String {
    let mut clean = String::new();
    let mut chars = text.chars().peekable();
    let mut bytes = 0usize;
    while let Some(ch) = chars.next() {
        let ch = match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                '\n'
            }
            ch if ch == '\n' || ch == '\t' || !ch.is_control() => ch,
            _ => continue,
        };
        let len = ch.len_utf8();
        if bytes + len > MAX_TERMINAL_PASTE_BYTES {
            break;
        }
        bytes += len;
        clean.push(ch);
    }
    if clean.is_empty() {
        return clean;
    }
    if bracketed {
        format!("\x1b[200~{clean}\x1b[201~")
    } else {
        clean.replace('\n', "\r")
    }
}

fn apply_terminal_event(pane: &mut TerminalPane, event: ProcessEventParams) -> bool {
    if pane.info.id != event.process.id {
        return false;
    }
    pane.info = event.process;
    if event.output.is_empty() {
        return false;
    }
    pane.truncated |= event.truncated;
    if event.start_cursor == pane.cursor {
        pane.append_output(&event.output);
        pane.cursor = event.next_cursor;
        false
    } else {
        event.next_cursor > pane.cursor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(status: ProcessStatus) -> ProcessInfo {
        ProcessInfo {
            id: "job-1".to_owned(),
            session_id: "session-1".to_owned(),
            command: "cmd".to_owned(),
            workspace: ".".to_owned(),
            pid: Some(1),
            status,
            exit_code: None,
            pty: true,
            started_at_unix_ms: 0,
            output_truncated: false,
        }
    }

    #[test]
    fn terminal_screen_size_matches_rendered_body() {
        assert_eq!(terminal_screen_size(80, 24), (22, 76));
        assert_eq!(terminal_screen_size(30, 10), (8, 28));
        assert_eq!(terminal_screen_size(1, 1), (1, 1));
    }

    #[test]
    fn vt_screen_handles_split_sequences_cursor_erase_and_colors() {
        let mut pane = TerminalPane::with_size(info(ProcessStatus::Running), 5, 20);
        pane.append_output("\x1b[2J\x1b[H\x1b[38;2;12;34;56mR\x1b[0m");
        pane.append_output("\x1b[2;");
        pane.append_output("3H\x1b[48;2;65;43;21mG");

        let screen = pane.screen();
        assert_eq!(screen.cell(0, 0).unwrap().contents(), "R");
        assert_eq!(
            screen.cell(0, 0).unwrap().fgcolor(),
            vt100::Color::Rgb(12, 34, 56)
        );
        assert_eq!(screen.cell(1, 2).unwrap().contents(), "G");
        assert_eq!(
            screen.cell(1, 2).unwrap().bgcolor(),
            vt100::Color::Rgb(65, 43, 21)
        );
        assert_eq!(screen.cursor_position(), (1, 3));

        pane.append_output("\x1b[2;2H\x1b[K");
        assert_eq!(pane.screen().cell(1, 2).unwrap().contents(), "");
    }

    #[test]
    fn alternate_screen_switches_and_restores_primary() {
        let mut pane = TerminalPane::with_size(info(ProcessStatus::Running), 4, 20);
        pane.append_output("primary\x1b[?1049halt\x1b[?25l");

        let screen = pane.screen();
        assert!(screen.alternate_screen());
        assert!(screen.hide_cursor());
        assert!(screen.contents().contains("alt"));
        assert!(!screen.contents().contains("primary"));

        pane.append_output("\x1b[?1049l");
        let screen = pane.screen();
        assert!(!screen.alternate_screen());
        assert!(screen.contents().contains("primary"));
    }

    #[test]
    fn resize_updates_screen_geometry_and_keeps_output() {
        let mut pane = TerminalPane::with_size(info(ProcessStatus::Running), 4, 10);
        pane.append_output("1234567890\r\nabcdefghij");
        pane.set_size(3, 6);
        assert_eq!(pane.screen().size(), (3, 6));
        assert!(pane.screen().contents().contains("123456"));

        pane.append_output("\x1b[3;1Htail");
        assert_eq!(pane.screen().cell(2, 0).unwrap().contents(), "t");
    }

    #[test]
    fn scrollback_is_clamped_and_can_return_to_bottom() {
        let mut pane = TerminalPane::with_size(info(ProcessStatus::Running), 3, 10);
        for line in 0..12 {
            pane.append_output(&format!("line{line}\r\n"));
        }
        assert!(pane.max_scroll() >= 9);
        pane.scroll_by(3);
        assert_eq!(pane.scroll, 3);
        assert_eq!(pane.screen().scrollback(), 3);
        pane.scroll_to_top();
        assert_eq!(pane.scroll, pane.max_scroll());
        pane.scroll_to_bottom();
        assert_eq!(pane.scroll, 0);
    }

    #[test]
    fn non_pty_line_feeds_are_normalized_for_vt_display() {
        let mut info = info(ProcessStatus::Running);
        info.pty = false;
        let mut pane = TerminalPane::with_size(info, 3, 12);
        pane.append_output("one\ntwo");
        assert_eq!(pane.screen().cell(0, 0).unwrap().contents(), "o");
        assert_eq!(pane.screen().cell(1, 0).unwrap().contents(), "t");
        assert_eq!(pane.screen().contents(), "one\ntwo");
    }

    #[test]
    fn terminal_key_wire_covers_navigation_control_and_function_keys() {
        let mut pane = TerminalPane::with_size(info(ProcessStatus::Running), 4, 20);
        let key = |code, modifiers| KeyEvent::new(code, modifiers);

        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::Up, KeyModifiers::NONE)).as_deref(),
            Some("\x1b[A")
        );
        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::PageUp, KeyModifiers::NONE)).as_deref(),
            Some("\x1b[5~")
        );
        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::Delete, KeyModifiers::NONE)).as_deref(),
            Some("\x1b[3~")
        );
        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::F(5), KeyModifiers::NONE)).as_deref(),
            Some("\x1b[15~")
        );
        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::Tab, KeyModifiers::SHIFT)).as_deref(),
            Some("\x1b[Z")
        );
        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::Char('a'), KeyModifiers::CONTROL)).as_deref(),
            Some("\x01")
        );
        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::Char('x'), KeyModifiers::ALT)).as_deref(),
            Some("\x1bx")
        );

        pane.append_output("\x1b[?1h");
        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::Up, KeyModifiers::NONE)).as_deref(),
            Some("\x1bOA")
        );
        assert_eq!(
            terminal_key_wire(&pane, &key(KeyCode::Home, KeyModifiers::NONE)).as_deref(),
            Some("\x1bOH")
        );
    }

    #[test]
    fn pane_keeps_recent_output_bytes_and_clone_replays_screen() {
        let mut pane = TerminalPane::with_size(info(ProcessStatus::Running), 4, 20);
        pane.append_output(&"a".repeat(MAX_TERMINAL_OUTPUT_BYTES + 16));
        assert_eq!(pane.output.len(), MAX_TERMINAL_OUTPUT_BYTES);
        assert!(pane.truncated);

        let bounded = pane.clone();
        assert_eq!(bounded.output.len(), MAX_TERMINAL_OUTPUT_BYTES);
        assert!(bounded.truncated);

        let mut pane = TerminalPane::with_size(info(ProcessStatus::Running), 4, 20);
        pane.append_output("\x1b[31mclone\x1b[0m\r\nok");
        let mut clone = pane.clone();
        assert_eq!(pane, clone);
        clone.append_output("z");
        assert_ne!(pane, clone);
        assert!(clone.screen().contents().ends_with('z'));
    }
}
