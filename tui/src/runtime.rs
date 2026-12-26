use crate::app::{AppAction, AppEvent, AppState, ChatItem, ChatItemKind, ConnectionState};
use crate::attachments;
use crate::client::{ClientError, ClientOptions, resolve_home};
use crate::config::{Preferences, save_fullscreen_transcript, save_ui_preferences};
use crate::motion::FrameRequester;
use crate::notify::NotificationBackend;
use crate::protocol::{SessionAttachmentPutResult, methods};
use crate::render;
use crate::session::{EventPoll, SessionClient, SessionOptions};
use crate::terminal::TerminalProfile;
use crate::ui::{FrameContext, ImagePlacement, transcript};
use crossterm::cursor::{Hide, MoveTo, MoveToNextLine, Show};
use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, SetTitle, disable_raw_mode,
    enable_raw_mode,
};
use ratatui::backend::CrosstermBackend;
use ratatui::style::Style;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Paragraph, Widget};
use ratatui::{Terminal, TerminalOptions, Viewport};
use serde_json::Value;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("configuration error: {0}")]
    Config(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone)]
pub struct RuntimeOptions {
    pub client: ClientOptions,
    pub session: SessionOptions,
    pub auto_approve: bool,
    pub verbose: bool,
    pub start_in_agent_center: bool,
    pub no_alt_screen: bool,
}

pub fn can_use_tui() -> bool {
    io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && std::env::var_os("KL_NO_TUI").is_none()
        && !std::env::var("TERM")
            .map(|term| term.eq_ignore_ascii_case("dumb"))
            .unwrap_or(false)
}

pub fn run_interactive(options: RuntimeOptions) -> Result<i32, RuntimeError> {
    let session = Arc::new(SessionClient::open(
        options.client.clone(),
        options.session.clone(),
    )?);
    let snapshot = session.snapshot();
    let home = resolve_home(&options.client);
    let history = load_history(&home);
    let mut preferences = Preferences::load(&home).map_err(RuntimeError::Config)?;
    let no_alt_screen =
        effective_no_alt_screen(options.no_alt_screen, preferences.fullscreen_transcript);
    if let Err(error) = crate::screen_reader::initialize(&home, &mut preferences) {
        eprintln!("kl: failed to persist screen-reader detection: {error}");
    }
    let profile = TerminalProfile::detect();
    let workspace_files = crate::app::index_workspace_files(&snapshot.workspace);
    let mut state = AppState::new(
        snapshot,
        session.is_server_mode(),
        session.is_writer(),
        preferences.theme,
        workspace_files,
        history,
        options.auto_approve,
        options.verbose,
    );
    state.keymap = preferences.keymap;
    state.motion = preferences.motion;
    state.status_line = preferences.status_line;
    state.terminal_title = preferences.terminal_title;
    state.raw_output = preferences.raw_output_mode;
    state.fullscreen_transcript = preferences.fullscreen_transcript;
    state.notification_settings = preferences.notifications.clone();
    let handshake = session.handshake();
    state.server_version = handshake.server_version;
    state.server_features = handshake.features;

    let (tx, rx) = mpsc::channel::<AppEvent>();
    let notifier = NotificationBackend::new(&preferences.notifications);
    let mut tui = TuiTerminal::enter(no_alt_screen, notifier)?;
    if let Ok(size) = tui.terminal.size() {
        state.terminal_cols = size.width;
        state.terminal_rows = size.height;
    }
    state.terminal_cell_px = crate::terminal::cell_pixels();
    let mut initial_actions = Vec::new();
    if options.start_in_agent_center {
        initial_actions.extend(state.open_agent_center());
    }
    initial_actions.extend(state.initial_actions());
    if dispatch_actions(initial_actions, &mut state, &session, &tx, &home, &mut tui)? {
        return Ok(0);
    }

    let pump = SessionPump::start(Arc::clone(&session), tx.clone());
    let result = run_event_loop(&mut state, &session, &tx, &rx, &home, &mut tui, &profile);
    pump.stop();
    if let Err(error) = save_history(&home, &state.history) {
        eprintln!("kl: failed to save input history: {error}");
    }
    result
}

fn run_event_loop(
    state: &mut AppState,
    session: &Arc<SessionClient>,
    tx: &mpsc::Sender<AppEvent>,
    rx: &mpsc::Receiver<AppEvent>,
    home: &Path,
    tui: &mut TuiTerminal,
    profile: &TerminalProfile,
) -> Result<i32, RuntimeError> {
    let started = Instant::now();
    let requester = FrameRequester::new();
    requester.set_time(Duration::ZERO);
    requester.request_redraw();
    loop {
        let mut changed = false;
        while let Ok(event) = rx.try_recv() {
            let actions = state.handle(event);
            changed = true;
            if dispatch_actions(actions, state, session, tx, home, tui)? {
                return Ok(0);
            }
        }

        let mut terminal_events = 0usize;
        while terminal_events < 128 && event::poll(Duration::ZERO)? {
            let event = event::read()?;
            let actions = state.handle(AppEvent::Terminal(event));
            changed = true;
            if dispatch_actions(actions, state, session, tx, home, tui)? {
                return Ok(0);
            }
            terminal_events += 1;
        }

        let now = started.elapsed();
        requester.set_time(now);
        if changed {
            requester.request_redraw();
        }
        if requester.is_due(now) {
            requester.take_due(now);
            let ctx = FrameContext {
                elapsed: now,
                mode: state.motion,
                requester: &requester,
                profile,
                focused: state.focused,
            };
            let presentation = tui.draw(state, &ctx)?;
            state.hit_map = presentation.hit_map;
            continue;
        }

        let wait = requester
            .next_deadline()
            .map(|deadline| deadline.saturating_sub(now))
            .unwrap_or(Duration::from_millis(16))
            .min(Duration::from_millis(16));
        if wait.is_zero() {
            continue;
        }
        if event::poll(wait)? {
            let event = event::read()?;
            let actions = state.handle(AppEvent::Terminal(event));
            if dispatch_actions(actions, state, session, tx, home, tui)? {
                return Ok(0);
            }
            requester.set_time(started.elapsed());
            requester.request_redraw();
        }
    }
}

struct SessionPump {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SessionPump {
    fn start(session: Arc<SessionClient>, tx: mpsc::Sender<AppEvent>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match session.poll_event(Duration::from_millis(25)) {
                    EventPoll::Event(value) => {
                        if tx.send(AppEvent::Core(value)).is_err() {
                            break;
                        }
                    }
                    EventPoll::Timeout => {}
                    EventPoll::Closed => {
                        let _ = tx.send(AppEvent::Core(serde_json::json!({
                            "method": "connection.closed"
                        })));
                        break;
                    }
                }
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct TuiTerminal {
    terminal: Terminal<CrosstermBackend<io::Stdout>>,
    active: bool,
    alternate_screen: bool,
    last_title: String,
    notifier: NotificationBackend,
    inline_session_id: String,
    inline_committed_items: usize,
    inline_committed_key: Option<String>,
    active_images: Vec<ImagePlacement>,
    image_surface: (u16, u16),
}

impl TuiTerminal {
    fn enter(no_alt_screen: bool, notifier: NotificationBackend) -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        if no_alt_screen {
            execute!(
                stdout,
                EnableBracketedPaste,
                EnableMouseCapture,
                EnableFocusChange,
                Hide
            )?;
        } else {
            execute!(
                stdout,
                EnterAlternateScreen,
                EnableBracketedPaste,
                EnableMouseCapture,
                EnableFocusChange,
                Hide
            )?;
        }
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = if no_alt_screen {
            let (_, rows) = crossterm::terminal::size()?;
            let height = rows.saturating_sub(1).max(1);
            Terminal::with_options(
                backend,
                TerminalOptions {
                    viewport: Viewport::Inline(height),
                },
            )?
        } else {
            Terminal::new(backend)?
        };
        terminal.clear()?;
        Ok(Self {
            terminal,
            active: true,
            alternate_screen: !no_alt_screen,
            last_title: String::new(),
            notifier,
            inline_session_id: String::new(),
            inline_committed_items: 0,
            inline_committed_key: None,
            active_images: Vec::new(),
            image_surface: (0, 0),
        })
    }

    fn notify(&mut self, message: &str) {
        self.notifier.notify(message);
    }

    fn set_title(&mut self, title: &str) -> io::Result<()> {
        if self.last_title == title {
            return Ok(());
        }
        execute!(self.terminal.backend_mut(), SetTitle(title.to_owned()))?;
        self.last_title = title.to_owned();
        Ok(())
    }

    fn draw(
        &mut self,
        state: &AppState,
        ctx: &FrameContext<'_>,
    ) -> io::Result<crate::ui::Presentation> {
        if !self.alternate_screen && state.overlay.is_none() {
            self.commit_inline_scrollback(state)?;
        }
        let mut presentation = self.draw_frame(state, ctx)?;
        let size = self.terminal.size()?;
        let surface = (size.width, size.height);
        if !same_image_layout(
            &self.active_images,
            &presentation.image_placements,
            self.image_surface,
            surface,
        ) {
            if !self.active_images.is_empty() {
                self.clear_images()?;
                self.terminal.clear()?;
                presentation = self.draw_frame(state, ctx)?;
            }
            self.active_images = presentation.image_placements.clone();
            self.image_surface = surface;
            if !self.active_images.is_empty() {
                self.write_images()?;
            }
        }
        self.set_title(&state.terminal_title_text())?;
        Ok(presentation)
    }

    fn draw_frame(
        &mut self,
        state: &AppState,
        ctx: &FrameContext<'_>,
    ) -> io::Result<crate::ui::Presentation> {
        let mut output = None;
        self.terminal.draw(|frame| {
            output = Some(render::render_frame(frame, state, ctx));
        })?;
        output.ok_or_else(|| io::Error::other("renderer did not produce a frame"))
    }

    fn clear_images(&mut self) -> io::Result<()> {
        for image in &self.active_images {
            if image.protocol == attachments::GraphicsProtocol::Kitty {
                let command = attachments::kitty_delete_sequence(image.image_id);
                self.terminal.backend_mut().write_all(&command)?;
            }
        }
        self.terminal.backend_mut().flush()
    }

    fn write_images(&mut self) -> io::Result<()> {
        for image in &self.active_images {
            let bytes = attachments::positioned_image_bytes(
                image.area.x,
                image.area.y,
                image.payload.as_ref(),
            );
            self.terminal.backend_mut().write_all(&bytes)?;
        }
        self.terminal.backend_mut().flush()
    }

    fn clear_display(&mut self) -> io::Result<()> {
        self.clear_images()?;
        self.active_images.clear();
        self.image_surface = (0, 0);
        if self.alternate_screen {
            self.terminal.clear()?;
        } else {
            execute!(
                self.terminal.backend_mut(),
                Clear(ClearType::Purge),
                Clear(ClearType::All),
                MoveTo(0, 0)
            )?;
            self.terminal.clear()?;
        }
        self.inline_committed_items = 0;
        self.inline_committed_key = None;
        Ok(())
    }

    fn commit_inline_scrollback(&mut self, state: &AppState) -> io::Result<()> {
        if self.inline_session_id != state.snapshot.session_id {
            self.inline_session_id = state.snapshot.session_id.clone();
            self.inline_committed_items = 0;
            self.inline_committed_key = None;
        }
        let committed = self.inline_committed_items.min(state.items.len());
        let prefix_changed = committed > 0
            && self.inline_committed_key.as_deref()
                != Some(transcript::item_key(&state.items[committed - 1]).as_str());
        if prefix_changed {
            self.inline_committed_items = 0;
            self.inline_committed_key = None;
        } else {
            self.inline_committed_items = committed;
        }
        state
            .inline_committed_items
            .set(self.inline_committed_items);

        let stable = transcript::stable_item_count(state, self.inline_committed_items);
        if stable <= self.inline_committed_items {
            return Ok(());
        }
        if !self.active_images.is_empty() {
            self.clear_images()?;
            self.active_images.clear();
            self.image_surface = (0, 0);
            self.terminal.clear()?;
        }
        let width = self.terminal.size()?.width as usize;
        let mut lines =
            transcript::lines_for_range(state, width, "⠋", self.inline_committed_items, stable);
        if lines.is_empty() {
            self.record_inline_commit(state, stable);
            return Ok(());
        }
        if self.inline_committed_items > 0 {
            lines.insert(0, Line::default());
        }
        let background = Style::default().bg(state.theme.background);
        for chunk in lines.chunks(512) {
            let rendered = chunk.to_vec();
            self.terminal
                .insert_before(rendered.len() as u16, |buffer| {
                    let area = buffer.area;
                    Paragraph::new(Text::from(rendered))
                        .style(background)
                        .render(area, buffer);
                })?;
        }
        self.record_inline_commit(state, stable);
        Ok(())
    }

    fn record_inline_commit(&mut self, state: &AppState, count: usize) {
        self.inline_committed_items = count;
        self.inline_committed_key = count
            .checked_sub(1)
            .and_then(|index| state.items.get(index))
            .map(transcript::item_key);
        state.inline_committed_items.set(count);
    }

    fn suspend(&mut self) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        if !self.active_images.is_empty() {
            self.clear_images()?;
            self.active_images.clear();
            self.image_surface = (0, 0);
            if !self.alternate_screen {
                self.terminal.clear()?;
            }
        }
        if !self.last_title.is_empty() {
            execute!(self.terminal.backend_mut(), SetTitle(String::new()))?;
            self.last_title.clear();
        }
        if self.alternate_screen {
            execute!(
                self.terminal.backend_mut(),
                LeaveAlternateScreen,
                DisableBracketedPaste,
                DisableMouseCapture,
                DisableFocusChange,
                Show
            )?;
        } else {
            execute!(
                self.terminal.backend_mut(),
                DisableBracketedPaste,
                DisableMouseCapture,
                DisableFocusChange,
                MoveToNextLine(1),
                Show
            )?;
        }
        disable_raw_mode()?;
        self.active = false;
        io::stdout().flush().ok();
        Ok(())
    }

    fn resume(&mut self) -> io::Result<()> {
        if self.active {
            return Ok(());
        }
        enable_raw_mode()?;
        if self.alternate_screen {
            execute!(
                self.terminal.backend_mut(),
                EnterAlternateScreen,
                EnableBracketedPaste,
                EnableMouseCapture,
                EnableFocusChange,
                Hide
            )?;
        } else {
            execute!(
                self.terminal.backend_mut(),
                EnableBracketedPaste,
                EnableMouseCapture,
                EnableFocusChange,
                Hide
            )?;
        }
        self.terminal.clear()?;
        self.active = true;
        Ok(())
    }
}

impl Drop for TuiTerminal {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        if !self.last_title.is_empty() {
            let _ = execute!(self.terminal.backend_mut(), SetTitle(String::new()));
        }
        if self.alternate_screen {
            let _ = execute!(
                self.terminal.backend_mut(),
                LeaveAlternateScreen,
                DisableBracketedPaste,
                DisableMouseCapture,
                DisableFocusChange,
                Show
            );
        } else {
            let _ = execute!(
                self.terminal.backend_mut(),
                DisableBracketedPaste,
                DisableMouseCapture,
                DisableFocusChange,
                MoveToNextLine(1),
                Show
            );
        }
        let _ = disable_raw_mode();
    }
}
fn dispatch_actions(
    actions: Vec<AppAction>,
    state: &mut AppState,
    session: &Arc<SessionClient>,
    tx: &mpsc::Sender<AppEvent>,
    home: &Path,
    tui: &mut TuiTerminal,
) -> Result<bool, RuntimeError> {
    for action in actions {
        match action {
            AppAction::Rpc {
                tag,
                method,
                params,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .request_reconnecting(method, Some(params))
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult { tag, result });
                });
            }
            AppAction::SendTurn {
                prompt,
                attachment_ids,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .start_turn(&prompt, attachment_ids)
                        .map(|started| {
                            serde_json::json!({
                                "turn_id": started.turn_id,
                                "provider": started.provider,
                                "model": started.model
                            })
                        })
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::TurnStart,
                        result,
                    });
                });
            }
            AppAction::CancelTurn { turn_id } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .cancel_turn(&turn_id)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::TurnCancel,
                        result,
                    });
                });
            }
            AppAction::RespondApproval {
                approval_id,
                decision,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .respond_approval(&approval_id, decision)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::ApprovalResponse,
                        result,
                    });
                });
            }
            AppAction::RespondUserInput {
                request_id,
                action,
                answers,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .respond_user_input(&request_id, action, answers)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::UserInputResponse,
                        result,
                    });
                });
            }
            AppAction::RespondPermissions {
                request_id,
                permissions,
                scope,
                strict_auto_review,
            } => {
                let session = Arc::clone(&session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .respond_permissions(&request_id, permissions, scope, strict_auto_review)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::PermissionResponse,
                        result,
                    });
                });
            }
            AppAction::UploadBytes {
                temp_id,
                name,
                media_type,
                bytes,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .upload_attachment(&name, &media_type, &bytes)
                        .map(|attachment| {
                            serde_json::to_value(SessionAttachmentPutResult { attachment })
                                .unwrap_or(Value::Null)
                        })
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::Attachment { temp_id },
                        result,
                    });
                });
            }
            AppAction::SwitchSession(session_id) => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .switch_session(&session_id)
                        .map_err(|error| error.to_string());
                    let writer = session.is_writer();
                    let _ = tx.send(AppEvent::SessionSwitched { result, writer });
                });
            }
            AppAction::CreateSession => {
                let workspace = PathBuf::from(&state.snapshot.workspace);
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let workspace = if workspace.as_os_str().is_empty() {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    } else {
                        workspace
                    };
                    let result = session
                        .create_session(&workspace)
                        .map_err(|error| error.to_string());
                    let writer = session.is_writer();
                    let _ = tx.send(AppEvent::SessionSwitched { result, writer });
                });
            }
            AppAction::ForkSession(session_id) => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = match session_id {
                        Some(session_id) => session.fork_session_from(&session_id),
                        None => session.fork_session(),
                    }
                    .map_err(|error| error.to_string());
                    let writer = session.is_writer();
                    let _ = tx.send(AppEvent::SessionSwitched { result, writer });
                });
            }
            AppAction::StartSide {
                parent_session_id,
                prompt,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .start_side(&parent_session_id, prompt.is_none())
                        .and_then(|started| session.switch_session(&started.side.session_id))
                        .map_err(|error| error.to_string());
                    let writer = session.is_writer();
                    let _ = tx.send(AppEvent::SideSwitched {
                        result,
                        writer,
                        prompt,
                    });
                });
            }
            AppAction::CloseSide {
                session_id,
                parent_session_id,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .close_side(&session_id)
                        .and_then(|_| session.switch_session(&parent_session_id))
                        .map_err(|error| error.to_string());
                    let writer = session.is_writer();
                    let _ = tx.send(AppEvent::SideSwitched {
                        result,
                        writer,
                        prompt: None,
                    });
                });
            }
            AppAction::Rewind {
                session_id,
                from_seq,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .rewind(&session_id, from_seq)
                        .and_then(serialize_result)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::Rewind,
                        result,
                    });
                });
            }
            AppAction::LoadHistoryOlder { session_id, cursor } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .items(&session_id, 100, Some(cursor))
                        .and_then(serialize_result)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::HistoryOlder,
                        result,
                    });
                });
            }
            AppAction::LoadSessionList {
                request_id,
                params,
                append,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .list_sessions(params)
                        .and_then(serialize_result)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::SessionList { request_id, append },
                        result,
                    });
                });
            }
            AppAction::ArchiveSession {
                session_id,
                archived,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .archive_session(&session_id, archived)
                        .and_then(serialize_result)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::SessionArchive {
                            session_id,
                            archived,
                        },
                        result,
                    });
                });
            }
            AppAction::DeleteSession { session_id } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .delete_session(&session_id)
                        .and_then(serialize_result)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::SessionDelete { session_id },
                        result,
                    });
                });
            }
            AppAction::CreateWorktreeSession { name } => {
                let workspace = state.snapshot.workspace.clone();
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .request_reconnecting(
                            methods::WORKSPACE_WORKTREE,
                            Some(serde_json::json!({
                                "session_id": session.session_id(),
                                "action": "create",
                                "name": name,
                            })),
                        )
                        .and_then(|value| {
                            let base = value
                                .get("workspace")
                                .and_then(Value::as_str)
                                .map(PathBuf::from)
                                .unwrap_or_else(|| PathBuf::from(workspace));
                            let path = base.join(".kl").join("worktrees").join(&name);
                            session.create_session(&path)
                        })
                        .map_err(|error| format!("create worktree session failed: {error}"));
                    let writer = session.is_writer();
                    let _ = tx.send(AppEvent::SessionSwitched { result, writer });
                });
            }
            AppAction::PreviewSession { session_id } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .items(&session_id, 200, None)
                        .and_then(serialize_result)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::SessionPreview { session_id },
                        result,
                    });
                });
            }
            AppAction::SearchPromptHistory {
                query,
                cursor,
                limit,
                append,
            } => {
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session
                        .search_prompt_history(Some(query.clone()), cursor, Some(limit))
                        .and_then(serialize_result)
                        .map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::RpcResult {
                        tag: crate::app::RpcTag::PromptHistory { query, append },
                        result,
                    });
                });
            }
            AppAction::Reconnect => {
                state.connection = ConnectionState::Reconnecting;
                let session = Arc::clone(session);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = session.reconnect().map_err(|error| error.to_string());
                    let _ = tx.send(AppEvent::Reconnected(result));
                });
            }
            AppAction::DaemonStop { socket } => {
                state.daemon_lifecycle = true;
                tui.suspend()?;
                let result = crate::daemon::stop(&session.client_options(), socket.as_deref());
                let resumed = tui.resume();
                resumed?;
                match result {
                    Ok(true) => return Ok(true),
                    Ok(false) => {
                        state.daemon_lifecycle = false;
                        let _ =
                            state.handle(AppEvent::Notice(Err("daemon is not running".to_owned())));
                    }
                    Err(error) => {
                        state.daemon_lifecycle = false;
                        let _ = state.handle(AppEvent::Notice(Err(error)));
                    }
                }
            }
            AppAction::DaemonRestart { socket } => {
                state.daemon_lifecycle = true;
                tui.suspend()?;
                let client_options = session.client_options();
                let result =
                    crate::daemon::restart(&client_options, socket.as_deref()).and_then(|info| {
                        session
                            .reconnect()
                            .map_err(|error| error.to_string())
                            .map(|_| format!("daemon restarted (pid {})", info.pid))
                    });
                let resumed = tui.resume();
                resumed?;
                let _ = tx.send(AppEvent::DaemonRestarted(result));
            }
            AppAction::PasteClipboard => {
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = attachments::paste_clipboard();
                    let _ = tx.send(AppEvent::ClipboardResult(result));
                });
            }
            AppAction::ClearTerminal => {
                tui.clear_display()?;
                state.inline_committed_items.set(0);
            }
            AppAction::CopyText(text) => {
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result =
                        attachments::copy_text(&text).map(|_| "copied to clipboard".to_owned());
                    let _ = tx.send(AppEvent::Notice(result));
                });
            }
            AppAction::ExportMarkdown { path, content } => {
                let result = std::fs::write(&path, content)
                    .map(|_| format!("exported transcript to {}", path.display()))
                    .map_err(|error| format!("export failed: {error}"));
                let _ = state.handle(AppEvent::Notice(result));
            }
            AppAction::OpenExternalEditor(draft) => {
                let workspace = state.snapshot.workspace.clone();
                tui.suspend()?;
                let result = edit_text(&draft, &workspace);
                let resumed = tui.resume();
                resumed?;
                match result {
                    Ok(text) => {
                        let _ = state.handle(AppEvent::EditorDone(text));
                    }
                    Err(error) => state.items.push(ChatItem {
                        kind: ChatItemKind::Error(error),
                    }),
                }
            }
            AppAction::SetModelPrefs { provider, model } => {
                session.set_model(provider, model);
            }
            AppAction::SetAgent(agent) => {
                session.set_agent(agent);
            }
            AppAction::SetEffort(effort) => {
                session.set_reasoning_effort(effort);
            }
            AppAction::SaveFullscreenTranscript { enabled } => {
                match save_fullscreen_transcript(home, enabled) {
                    Ok(()) => {
                        state.fullscreen_transcript = enabled;
                        let mode = if enabled { "Fullscreen" } else { "Scrollback" };
                        state.items.push(ChatItem {
                            kind: ChatItemKind::Info(format!(
                                "Saved TUI mode: {mode}. Restart KL to apply; launch overrides still apply."
                            )),
                        });
                    }
                    Err(error) => state.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("Failed to save TUI mode: {error}")),
                    }),
                }
            }
            AppAction::SaveUiPreferences {
                status_line,
                terminal_title,
            } => {
                if let Err(error) = save_ui_preferences(home, &status_line, &terminal_title) {
                    state.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("preference save failed: {error}")),
                    });
                }
            }
            AppAction::PersistHistory => {
                if let Err(error) = save_history(home, &state.history) {
                    state.items.push(ChatItem {
                        kind: ChatItemKind::Error(format!("history save failed: {error}")),
                    });
                }
            }
            AppAction::Quit => {
                save_history(home, &state.history).ok();
                return Ok(true);
            }
        }
    }
    if let Some(message) = state.take_pending_notification() {
        tui.notify(&message);
    }
    Ok(false)
}

fn serialize_result<T: serde::Serialize>(value: T) -> Result<Value, ClientError> {
    serde_json::to_value(value)
        .map_err(|error| ClientError::Config(format!("serialize response: {error}")))
}

fn edit_text(draft: &str, workspace: &str) -> Result<String, String> {
    let editor = std::env::var("VISUAL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            std::env::var("EDITOR")
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "notepad".to_owned()
            } else {
                "vi".to_owned()
            }
        });
    // shortcut: editor commands are split on whitespace, add shell quoting if arguments with spaces are needed.
    let mut parts = editor.split_whitespace();
    let program = parts
        .next()
        .ok_or_else(|| "editor command is empty".to_owned())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!("kl-draft-{}-{now}.md", std::process::id()));
    std::fs::write(&path, draft).map_err(|error| format!("cannot write draft: {error}"))?;

    let mut command = Command::new(program);
    command
        .args(parts)
        .arg(&path)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if Path::new(workspace).is_dir() {
        command.current_dir(workspace);
    }
    let status = command.status();
    let text = std::fs::read_to_string(&path);
    let _ = std::fs::remove_file(&path);
    match status {
        Ok(status) if status.success() => {
            text.map_err(|error| format!("cannot read edited draft: {error}"))
        }
        Ok(status) => Err(format!("editor exited with {status}")),
        Err(error) => Err(format!("failed to launch {program}: {error}")),
    }
}

fn load_history(home: &Path) -> Vec<String> {
    let path = home.join("tui-history.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&text)
        .unwrap_or_default()
        .into_iter()
        .take(500)
        .collect()
}

fn save_history(home: &Path, history: &[String]) -> io::Result<()> {
    std::fs::create_dir_all(home)?;
    let text = serde_json::to_string_pretty(history).map_err(io::Error::other)?;
    std::fs::write(home.join("tui-history.json"), text)
}

fn effective_no_alt_screen(launch_override: bool, saved_fullscreen: bool) -> bool {
    launch_override || !saved_fullscreen
}

fn same_image_layout(
    previous: &[ImagePlacement],
    next: &[ImagePlacement],
    previous_surface: (u16, u16),
    next_surface: (u16, u16),
) -> bool {
    previous_surface == next_surface
        && previous.len() == next.len()
        && previous.iter().zip(next).all(|(left, right)| {
            left.image_id == right.image_id
                && left.area == right.area
                && left.protocol == right.protocol
                && Arc::ptr_eq(&left.payload, &right.payload)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ChatItem, ToolCell, ToolStatus};
    use crate::session::SessionSnapshot;
    use crate::theme::Theme;
    use ratatui::backend::{Backend, TestBackend};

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
    fn launch_override_and_saved_mode_select_alt_screen() {
        assert!(!effective_no_alt_screen(false, true));
        assert!(effective_no_alt_screen(true, true));
        assert!(effective_no_alt_screen(false, false));
        assert!(effective_no_alt_screen(true, false));
    }

    #[test]
    fn image_layout_changes_when_surface_or_placement_changes() {
        let payload = Arc::<[u8]>::from(&b"image"[..]);
        let image = ImagePlacement {
            image_id: 1,
            area: ratatui::layout::Rect::new(2, 3, 4, 2),
            protocol: crate::attachments::GraphicsProtocol::Kitty,
            payload: Arc::clone(&payload),
        };
        let same = ImagePlacement {
            payload: Arc::clone(&payload),
            ..image.clone()
        };
        assert!(same_image_layout(
            std::slice::from_ref(&image),
            std::slice::from_ref(&same),
            (80, 24),
            (80, 24),
        ));
        assert!(!same_image_layout(
            std::slice::from_ref(&image),
            std::slice::from_ref(&same),
            (80, 24),
            (100, 30),
        ));
        let moved = ImagePlacement {
            area: ratatui::layout::Rect::new(3, 3, 4, 2),
            ..image.clone()
        };
        assert!(!same_image_layout(
            std::slice::from_ref(&image),
            std::slice::from_ref(&moved),
            (80, 24),
            (80, 24),
        ));
        let repainted = ImagePlacement {
            payload: Arc::<[u8]>::from(&b"other"[..]),
            ..image.clone()
        };
        assert!(!same_image_layout(
            std::slice::from_ref(&image),
            std::slice::from_ref(&repainted),
            (80, 24),
            (80, 24),
        ));
    }

    #[test]
    fn history_round_trips_through_home() {
        let home = tempfile::tempdir().unwrap();
        let history = vec!["first".to_owned(), "second\nline".to_owned()];
        save_history(home.path(), &history).unwrap();
        assert_eq!(load_history(home.path()), history);
    }

    #[test]
    fn missing_history_is_empty() {
        let home = tempfile::tempdir().unwrap();
        assert!(load_history(home.path()).is_empty());
    }

    #[test]
    fn inline_stable_items_wait_for_streaming_and_running_tools() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(1),
                text: "prompt".to_owned(),
                attachments: Vec::new(),
            },
        });
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("partial".to_owned()),
        });
        state.streaming_assistant = Some(1);
        assert_eq!(transcript::stable_item_count(&state, 0), 1);

        state.streaming_assistant = None;
        state.items.push(ChatItem {
            kind: ChatItemKind::Tool(ToolCell {
                call_id: "call-1".to_owned(),
                name: "shell".to_owned(),
                args: String::new(),
                summary: "running".to_owned(),
                output: String::new(),
                diff: None,
                status: ToolStatus::Running,
                expanded: false,
            }),
        });
        assert_eq!(transcript::stable_item_count(&state, 1), 2);
        if let ChatItemKind::Tool(tool) = &mut state.items[2].kind {
            tool.status = ToolStatus::Ok;
            tool.output = "done".to_owned();
        }
        assert_eq!(transcript::stable_item_count(&state, 1), 3);
    }

    #[test]
    fn inline_committed_prefix_moves_to_native_scrollback_only_once() {
        let mut state = state();
        state.items.push(ChatItem {
            kind: ChatItemKind::User {
                seq: Some(1),
                text: "old prompt".to_owned(),
                attachments: Vec::new(),
            },
        });
        state.items.push(ChatItem {
            kind: ChatItemKind::Assistant("new answer".to_owned()),
        });
        let batch = transcript::lines_for_range(&state, 80, "⠋", 1, 2);
        let batch_text = plain(batch);
        assert!(batch_text.contains("new answer"));
        assert!(!batch_text.contains("old prompt"));

        state.inline_committed_items.set(1);
        let viewport = plain(transcript::lines_with_spinner(&state, 80, "⠋"));
        assert!(viewport.contains("new answer"));
        assert!(!viewport.contains("old prompt"));
    }

    #[test]
    fn inline_insert_before_reaches_native_scrollback() {
        let mut backend = TestBackend::new(20, 6);
        backend.set_cursor_position((0, 5)).unwrap();
        let mut terminal = Terminal::with_options(
            backend,
            TerminalOptions {
                viewport: Viewport::Inline(4),
            },
        )
        .unwrap();
        terminal
            .draw(|frame| frame.render_widget(Paragraph::new("live"), frame.area()))
            .unwrap();
        for text in ["first committed", "second committed", "third committed"] {
            let lines = vec![Line::from(text)];
            terminal
                .insert_before(1, |buffer| {
                    let area = buffer.area;
                    Paragraph::new(Text::from(lines)).render(area, buffer);
                })
                .unwrap();
        }
        let scrollback = terminal.backend().scrollback();
        let text = (0..scrollback.area.height)
            .map(|y| {
                (0..scrollback.area.width)
                    .map(|x| scrollback[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("first committed"), "{text}");
    }
}
