//! Core-owned background processes shared by the model `job` tool and TUI `/ps`/terminal pane.

use crate::shell::{apply_env_policy, apply_safe_git_env};
use kl_exec::CommandSpec;
use kl_policy::{Action, Effect, PolicyEngine};
use kl_protocol::{
    ProcessCleanResult, ProcessEventParams, ProcessInfo, ProcessListResult, ProcessReadResult,
    ProcessStatus,
};
use kl_sandbox::{SandboxChild, SandboxError, SandboxManager, SandboxPolicy};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_OUTPUT_BYTES: usize = 256 * 1024;
const MAX_READ_BYTES: usize = 64 * 1024;
const READ_CHUNK: usize = 8192;
const DEFAULT_ROWS: u16 = 24;
const DEFAULT_COLS: u16 = 80;
const LOST_OUTPUT_NOTICE: &str =
    "Process was running before Core restarted; its terminal is no longer recoverable.\n";

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProcessError {
    #[error("policy denied: {0}")]
    Policy(String),
    #[error("process not found: {0}")]
    NotFound(String),
    #[error("process is not running: {0}")]
    NotRunning(String),
    #[error("process has no PTY: {0}")]
    NoPty(String),
    #[error("invalid process input: {0}")]
    Invalid(String),
    #[error("process spawn failed: {0}")]
    Spawn(String),
    #[error("process io error: {0}")]
    Io(String),
}

#[derive(Clone)]
pub struct ProcessManager {
    inner: Arc<ProcessManagerInner>,
}

struct ProcessManagerInner {
    registry_path: Option<PathBuf>,
    processes: Mutex<BTreeMap<String, Arc<ProcessShared>>>,
    next_id: AtomicU64,
    listener: Mutex<Option<ProcessListener>>,
}

type ProcessListener = Arc<dyn Fn(ProcessEventParams) + Send + Sync>;

struct ProcessShared {
    info: Mutex<ProcessInfo>,
    output: Arc<Mutex<OutputBuffer>>,
    writer: Arc<Mutex<Option<Box<dyn Write + Send>>>>,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    child: Mutex<Option<LiveChild>>,
}

enum LiveChild {
    Pty(Box<dyn Child + Send + Sync>),
    Pipe(SandboxChild),
}

impl LiveChild {
    fn try_wait(&mut self) -> Result<Option<i32>, String> {
        match self {
            Self::Pty(child) => child
                .try_wait()
                .map(|status| status.map(|status| status.exit_code() as i32))
                .map_err(|error| error.to_string()),
            Self::Pipe(child) => child.try_wait().map_err(|error| error.to_string()),
        }
    }

    fn kill(&mut self) {
        match self {
            Self::Pty(child) => crate::pty::kill(child),
            Self::Pipe(child) => {
                let _ = child.kill();
            }
        }
    }
}

enum Spawned {
    Pty {
        child: Box<dyn Child + Send + Sync>,
        master: Box<dyn MasterPty + Send>,
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        pid: Option<u32>,
    },
    Pipe {
        child: SandboxChild,
        stdout: Option<Box<dyn Read + Send>>,
        stderr: Option<Box<dyn Read + Send>>,
        stdin: Option<Box<dyn Write + Send>>,
        pid: Option<u32>,
    },
}

impl ProcessManager {
    pub fn memory() -> Self {
        Self::build(None)
    }

    pub fn with_registry(path: impl Into<PathBuf>) -> Self {
        Self::build(Some(path.into()))
    }

    fn build(registry_path: Option<PathBuf>) -> Self {
        let mut processes = BTreeMap::new();
        let mut max_id = 0u64;
        let mut loaded = false;
        if let Some(path) = &registry_path {
            if let Ok(text) = fs::read_to_string(path) {
                if let Ok(infos) = serde_json::from_str::<Vec<ProcessInfo>>(&text) {
                    loaded = true;
                    for mut info in infos {
                        if let Some(id) = info
                            .id
                            .strip_prefix("job-")
                            .and_then(|value| value.parse::<u64>().ok())
                        {
                            max_id = max_id.max(id);
                        }
                        if info.status == ProcessStatus::Running {
                            info.status = ProcessStatus::Lost;
                            info.exit_code = None;
                            info.output_truncated = true;
                        }
                        processes.insert(info.id.clone(), Arc::new(ProcessShared::recovered(info)));
                    }
                }
            }
        }
        let manager = Self {
            inner: Arc::new(ProcessManagerInner {
                registry_path,
                processes: Mutex::new(processes),
                next_id: AtomicU64::new(max_id.saturating_add(1)),
                listener: Mutex::new(None),
            }),
        };
        if loaded {
            manager.persist();
        }
        manager
    }

    pub fn set_listener<F>(&self, listener: F)
    where
        F: Fn(ProcessEventParams) + Send + Sync + 'static,
    {
        *self
            .inner
            .listener
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(Arc::new(listener));
    }

    pub fn spawn(
        &self,
        sandbox: &SandboxManager,
        policy_engine: &PolicyEngine,
        session_id: &str,
        cwd: PathBuf,
        command: &str,
    ) -> Result<ProcessInfo, ProcessError> {
        let session_id = session_id.trim();
        if session_id.is_empty() {
            return Err(ProcessError::Invalid(
                "session_id must not be empty".to_owned(),
            ));
        }
        let command = command.trim();
        if command.is_empty() {
            return Err(ProcessError::Invalid(
                "command must not be empty".to_owned(),
            ));
        }
        let evaluation = policy_engine.evaluate(Action::Shell, command);
        if evaluation.effect == Effect::Deny {
            return Err(ProcessError::Policy(evaluation.reason));
        }

        let mut spec = if cfg!(windows) {
            CommandSpec::new("cmd", vec!["/C".to_owned(), command.to_owned()], cwd)
        } else {
            CommandSpec::new("sh", vec!["-c".to_owned(), command.to_owned()], cwd)
        };
        spec.max_output_bytes = MAX_OUTPUT_BYTES;
        apply_env_policy(policy_engine, &mut spec);
        apply_safe_git_env(&mut spec);
        let sandbox_policy = crate::permissions::sandbox_policy(policy_engine);

        let spawned = match sandbox.launcher(&spec, &sandbox_policy) {
            Ok(launcher) => match spawn_pty(&launcher) {
                Ok(spawned) => spawned,
                Err(_) => spawn_pipe(sandbox, &spec, &sandbox_policy)?,
            },
            Err(_) => spawn_pipe(sandbox, &spec, &sandbox_policy)?,
        };

        let id = self.allocate_id();
        let (pty, pid, live, writer, master, readers, reply_to_queries) = match spawned {
            Spawned::Pty {
                child,
                master,
                reader,
                writer,
                pid,
            } => (
                true,
                pid,
                LiveChild::Pty(child),
                Some(writer),
                Some(master),
                vec![reader],
                true,
            ),
            Spawned::Pipe {
                child,
                stdout,
                stderr,
                stdin,
                pid,
            } => {
                let mut readers = Vec::new();
                if let Some(stdout) = stdout {
                    readers.push(stdout);
                }
                if let Some(stderr) = stderr {
                    readers.push(stderr);
                }
                (
                    false,
                    pid,
                    LiveChild::Pipe(child),
                    stdin,
                    None,
                    readers,
                    false,
                )
            }
        };

        let info = ProcessInfo {
            id: id.clone(),
            session_id: session_id.to_owned(),
            command: command.to_owned(),
            workspace: policy_engine.workspace().display().to_string(),
            pid,
            status: ProcessStatus::Running,
            exit_code: None,
            pty,
            started_at_unix_ms: unix_ms(),
            output_truncated: false,
        };
        let writer = Arc::new(Mutex::new(writer));
        let output = Arc::new(Mutex::new(OutputBuffer::default()));
        let shared = Arc::new(ProcessShared {
            info: Mutex::new(info.clone()),
            output,
            writer,
            master: Mutex::new(master),
            child: Mutex::new(Some(live)),
        });
        self.inner
            .processes
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(id.clone(), Arc::clone(&shared));
        self.persist();
        self.emit_event(&id, String::new(), 0, 0, false);
        for reader in readers {
            let output = Arc::clone(&shared.output);
            let reply_writer = reply_to_queries.then(|| Arc::clone(&shared.writer));
            let manager = Arc::downgrade(&self.inner);
            let process_id = id.clone();
            thread::spawn(move || drain_reader(reader, output, reply_writer, manager, process_id));
        }
        start_monitor(Arc::downgrade(&self.inner), id);
        Ok(info)
    }

    pub fn list(&self, session_id: Option<&str>, include_finished: bool) -> ProcessListResult {
        let processes = self
            .inner
            .processes
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut items: Vec<ProcessInfo> = processes
            .values()
            .map(|process| process.snapshot())
            .filter(|info| {
                session_id.is_none_or(|session_id| info.session_id == session_id)
                    && (include_finished || info.status == ProcessStatus::Running)
            })
            .collect();
        items.sort_by(|left, right| {
            left.started_at_unix_ms
                .cmp(&right.started_at_unix_ms)
                .then_with(|| left.id.cmp(&right.id))
        });
        ProcessListResult { processes: items }
    }

    pub fn status(&self, process_id: &str) -> Result<ProcessInfo, ProcessError> {
        self.shared(process_id).map(|process| process.snapshot())
    }

    pub fn read(
        &self,
        process_id: &str,
        cursor: u64,
        limit: Option<usize>,
    ) -> Result<ProcessReadResult, ProcessError> {
        let process = self.shared(process_id)?;
        let info = process.snapshot();
        if info.status == ProcessStatus::Lost && process.output_empty() {
            return Ok(ProcessReadResult {
                process: info,
                output: LOST_OUTPUT_NOTICE.to_owned(),
                next_cursor: cursor,
                truncated: false,
            });
        }
        let limit = limit.unwrap_or(MAX_READ_BYTES).clamp(1, MAX_READ_BYTES);
        let (output, next_cursor, lost_prefix) = process
            .output
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .read(cursor, limit);
        Ok(ProcessReadResult {
            process: info,
            output,
            next_cursor,
            truncated: lost_prefix,
        })
    }

    pub fn tail(&self, process_id: &str, limit: usize) -> Result<ProcessReadResult, ProcessError> {
        let process = self.shared(process_id)?;
        let info = process.snapshot();
        if info.status == ProcessStatus::Lost && process.output_empty() {
            return Ok(ProcessReadResult {
                process: info,
                output: LOST_OUTPUT_NOTICE.to_owned(),
                next_cursor: 0,
                truncated: false,
            });
        }
        let limit = limit.clamp(1, MAX_READ_BYTES);
        let (output, next_cursor, truncated) = process
            .output
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .tail(limit);
        Ok(ProcessReadResult {
            process: info,
            output,
            next_cursor,
            truncated,
        })
    }

    pub fn write(&self, process_id: &str, input: &str) -> Result<ProcessInfo, ProcessError> {
        let process = self.shared(process_id)?;
        if process.snapshot().status != ProcessStatus::Running {
            return Err(ProcessError::NotRunning(process_id.to_owned()));
        }
        let mut writer = process
            .writer
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some(writer) = writer.as_mut() else {
            return Err(ProcessError::NotRunning(process_id.to_owned()));
        };
        writer
            .write_all(input.as_bytes())
            .and_then(|_| writer.flush())
            .map_err(|error| ProcessError::Io(error.to_string()))?;
        Ok(process.snapshot())
    }

    pub fn resize(
        &self,
        process_id: &str,
        rows: u16,
        cols: u16,
    ) -> Result<ProcessInfo, ProcessError> {
        if !(1..=500).contains(&rows) || !(1..=500).contains(&cols) {
            return Err(ProcessError::Invalid(
                "rows and cols must be between 1 and 500".to_owned(),
            ));
        }
        let process = self.shared(process_id)?;
        let info = process.snapshot();
        if !info.pty {
            return Err(ProcessError::NoPty(process_id.to_owned()));
        }
        if info.status != ProcessStatus::Running {
            return Err(ProcessError::NotRunning(process_id.to_owned()));
        }
        let master = process
            .master
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some(master) = master.as_ref() else {
            return Err(ProcessError::NotRunning(process_id.to_owned()));
        };
        master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| ProcessError::Io(error.to_string()))?;
        Ok(info)
    }

    pub fn terminate(&self, process_id: &str) -> Result<ProcessInfo, ProcessError> {
        let process = self.shared(process_id)?;
        let was_running = {
            let mut info = process
                .info
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if info.status == ProcessStatus::Running {
                info.status = ProcessStatus::Stopped;
                info.exit_code = None;
                true
            } else {
                false
            }
        };
        if was_running {
            process.stop_handles();
            self.persist();
            self.emit_event(process_id, String::new(), 0, 0, false);
        }
        Ok(process.snapshot())
    }

    pub fn clean(&self, session_id: Option<&str>) -> ProcessCleanResult {
        let ids: Vec<String> = {
            let processes = self
                .inner
                .processes
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            processes
                .iter()
                .filter(|(_, process)| {
                    session_id.is_none_or(|session_id| {
                        process
                            .info
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .session_id
                            == session_id
                    })
                })
                .map(|(id, _)| id.clone())
                .collect()
        };
        let mut stopped = 0;
        for id in &ids {
            if let Ok(before) = self.status(id) {
                if before.status == ProcessStatus::Running {
                    if let Ok(after) = self.terminate(id) {
                        if after.status == ProcessStatus::Stopped {
                            stopped += 1;
                        }
                    }
                }
            }
        }
        let removed = {
            let mut processes = self
                .inner
                .processes
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let before = processes.len();
            processes.retain(|id, _| !ids.contains(id));
            before.saturating_sub(processes.len())
        };
        if removed > 0 {
            self.persist();
        }
        ProcessCleanResult { stopped, removed }
    }

    fn shared(&self, process_id: &str) -> Result<Arc<ProcessShared>, ProcessError> {
        self.inner
            .processes
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(process_id)
            .cloned()
            .ok_or_else(|| ProcessError::NotFound(process_id.to_owned()))
    }

    fn allocate_id(&self) -> String {
        loop {
            let id = format!("job-{}", self.inner.next_id.fetch_add(1, Ordering::Relaxed));
            if !self
                .inner
                .processes
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .contains_key(&id)
            {
                return id;
            }
        }
    }

    fn mark_finished(&self, process_id: &str, status: ProcessStatus, exit_code: Option<i32>) {
        let Ok(process) = self.shared(process_id) else {
            return;
        };
        let changed = {
            let mut info = process
                .info
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if info.status != ProcessStatus::Running {
                false
            } else {
                info.status = status;
                info.exit_code = exit_code;
                true
            }
        };
        if changed {
            process.release_handles();
            self.persist();
            let total = process
                .output
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .total;
            self.emit_event(process_id, String::new(), total, total, false);
        }
    }

    fn emit_event(
        &self,
        process_id: &str,
        output: String,
        start_cursor: u64,
        next_cursor: u64,
        truncated: bool,
    ) {
        let Some(process) = self
            .inner
            .processes
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(process_id)
            .cloned()
        else {
            return;
        };
        let listener = self
            .inner
            .listener
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let Some(listener) = listener else {
            return;
        };
        let info = process.snapshot();
        listener(ProcessEventParams {
            session_id: info.session_id.clone(),
            process: info,
            start_cursor,
            next_cursor,
            output,
            truncated,
        });
    }

    fn persist(&self) {
        let Some(path) = &self.inner.registry_path else {
            return;
        };
        let processes = self
            .inner
            .processes
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        persist_processes(path, &processes);
    }
}

impl Default for ProcessManager {
    fn default() -> Self {
        Self::memory()
    }
}

impl Drop for ProcessManagerInner {
    fn drop(&mut self) {
        let processes = self
            .processes
            .get_mut()
            .unwrap_or_else(|error| error.into_inner());
        for process in processes.values() {
            let running = {
                let mut info = process
                    .info
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if info.status == ProcessStatus::Running {
                    info.status = ProcessStatus::Stopped;
                    info.exit_code = None;
                    true
                } else {
                    false
                }
            };
            if running {
                process.stop_handles();
            }
        }
        if let Some(path) = &self.registry_path {
            persist_processes(path, processes);
        }
    }
}

impl ProcessShared {
    fn recovered(info: ProcessInfo) -> Self {
        Self {
            info: Mutex::new(info),
            output: Arc::new(Mutex::new(OutputBuffer::default())),
            writer: Arc::new(Mutex::new(None)),
            master: Mutex::new(None),
            child: Mutex::new(None),
        }
    }

    fn snapshot(&self) -> ProcessInfo {
        let mut info = self
            .info
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        info.output_truncated |= self
            .output
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .dropped;
        info
    }

    fn output_empty(&self) -> bool {
        self.output
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .bytes
            .is_empty()
    }

    fn stop_handles(&self) {
        let mut child = self.child.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(child) = child.as_mut() {
            child.kill();
        }
        let _ = child.take();
        drop(child);
        self.release_handles();
    }

    fn release_handles(&self) {
        *self
            .writer
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
        *self
            .master
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
    }
}

#[derive(Default)]
struct OutputBuffer {
    bytes: Vec<u8>,
    total: u64,
    dropped: bool,
}

impl OutputBuffer {
    fn append(&mut self, chunk: &[u8]) -> (u64, u64, bool) {
        self.total = self.total.saturating_add(chunk.len() as u64);
        self.bytes.extend_from_slice(chunk);
        if self.bytes.len() > MAX_OUTPUT_BYTES {
            let excess = self.bytes.len() - MAX_OUTPUT_BYTES;
            self.bytes.drain(..excess);
            self.dropped = true;
        }
        let start = self.total.saturating_sub(self.bytes.len() as u64);
        (start, self.total, self.dropped)
    }

    fn read(&self, cursor: u64, limit: usize) -> (String, u64, bool) {
        let oldest = self.total.saturating_sub(self.bytes.len() as u64);
        let lost_prefix = cursor < oldest;
        let start = if lost_prefix {
            0
        } else {
            (cursor.saturating_sub(oldest) as usize).min(self.bytes.len())
        };
        let end = start.saturating_add(limit).min(self.bytes.len());
        let output = String::from_utf8_lossy(&self.bytes[start..end]).into_owned();
        let next_cursor = oldest.saturating_add(end as u64);
        (output, next_cursor, lost_prefix)
    }

    fn tail(&self, limit: usize) -> (String, u64, bool) {
        let start = self.bytes.len().saturating_sub(limit);
        let output = String::from_utf8_lossy(&self.bytes[start..]).into_owned();
        (output, self.total, self.dropped || start > 0)
    }
}

fn spawn_pty(launcher: &kl_sandbox::SandboxLauncher) -> Result<Spawned, String> {
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: DEFAULT_ROWS,
            cols: DEFAULT_COLS,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|error| format!("cannot open pty: {error}"))?;
    let mut command = CommandBuilder::new(launcher.program.as_os_str());
    command.args(launcher.args.iter().map(|arg| arg.as_os_str()));
    command.cwd(launcher.cwd.as_os_str());
    if launcher.clear_env {
        command.env_clear();
    }
    for (key, value) in &launcher.env {
        command.env(key, value);
    }
    let mut child = pair
        .slave
        .spawn_command(command)
        .map_err(|error| format!("cannot start pty command: {error}"))?;
    drop(pair.slave);
    let reader = match pair.master.try_clone_reader() {
        Ok(reader) => reader,
        Err(error) => {
            let _ = child.kill();
            return Err(format!("cannot read pty output: {error}"));
        }
    };
    let writer = match pair.master.take_writer() {
        Ok(writer) => writer,
        Err(error) => {
            let _ = child.kill();
            return Err(format!("cannot open pty input: {error}"));
        }
    };
    let pid = child.process_id();
    Ok(Spawned::Pty {
        child,
        master: pair.master,
        reader,
        writer,
        pid,
    })
}

fn spawn_pipe(
    sandbox: &SandboxManager,
    spec: &CommandSpec,
    policy: &SandboxPolicy,
) -> Result<Spawned, ProcessError> {
    let mut child = sandbox.spawn(spec, policy).map_err(|error| match error {
        SandboxError::Violation(violation) => ProcessError::Policy(violation.to_string()),
        other => ProcessError::Spawn(other.to_string()),
    })?;
    let stdin = child
        .stdin
        .take()
        .map(|writer| Box::new(writer) as Box<dyn Write + Send>);
    let stdout = child
        .stdout
        .take()
        .map(|reader| Box::new(reader) as Box<dyn Read + Send>);
    let stderr = child
        .stderr
        .take()
        .map(|reader| Box::new(reader) as Box<dyn Read + Send>);
    let pid = Some(child.id());
    Ok(Spawned::Pipe {
        child,
        stdout,
        stderr,
        stdin,
        pid,
    })
}

fn drain_reader(
    mut reader: Box<dyn Read + Send>,
    output: Arc<Mutex<OutputBuffer>>,
    reply_writer: Option<Arc<Mutex<Option<Box<dyn Write + Send>>>>>,
    manager: Weak<ProcessManagerInner>,
    process_id: String,
) {
    let mut chunk = [0u8; READ_CHUNK];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                if let Some(writer) = &reply_writer {
                    if chunk[..count].windows(4).any(|window| window == b"\x1b[6n") {
                        if let Some(writer) = writer
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .as_mut()
                        {
                            let _ = writer.write_all(b"\x1b[1;1R");
                            let _ = writer.flush();
                        }
                    }
                }
                let (start_cursor, next_cursor, truncated) = output
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .append(&chunk[..count]);
                if let Some(inner) = manager.upgrade() {
                    ProcessManager { inner }.emit_event(
                        &process_id,
                        String::from_utf8_lossy(&chunk[..count]).into_owned(),
                        start_cursor,
                        next_cursor,
                        truncated,
                    );
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

fn start_monitor(manager: Weak<ProcessManagerInner>, process_id: String) {
    thread::spawn(move || {
        loop {
            let Some(inner) = manager.upgrade() else {
                return;
            };
            let process = inner
                .processes
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&process_id)
                .cloned();
            drop(inner);
            let Some(process) = process else {
                return;
            };
            let status = {
                let mut child = process
                    .child
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let Some(child) = child.as_mut() else {
                    return;
                };
                child.try_wait()
            };
            match status {
                Ok(Some(code)) => {
                    if let Some(manager) = manager.upgrade() {
                        ProcessManager { inner: manager }.mark_finished(
                            &process_id,
                            ProcessStatus::Exited,
                            Some(code),
                        );
                    }
                    return;
                }
                Err(_) => {
                    if let Some(manager) = manager.upgrade() {
                        ProcessManager { inner: manager }.mark_finished(
                            &process_id,
                            ProcessStatus::Lost,
                            None,
                        );
                    }
                    return;
                }
                Ok(None) => thread::sleep(Duration::from_millis(50)),
            }
        }
    });
}

fn persist_processes(path: &Path, processes: &BTreeMap<String, Arc<ProcessShared>>) {
    let snapshot: Vec<ProcessInfo> = processes
        .values()
        .map(|process| process.snapshot())
        .collect();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&snapshot) {
        let _ = fs::write(path, text);
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kl_policy::PolicyConfig;

    fn policy(temp: &tempfile::TempDir) -> PolicyEngine {
        PolicyEngine::new(
            temp.path(),
            PolicyConfig {
                auto_approve_shell: true,
                ..PolicyConfig::default()
            },
        )
        .unwrap()
    }

    fn exit_command() -> &'static str {
        if cfg!(windows) {
            "echo process-hello"
        } else {
            "printf process-hello"
        }
    }

    fn sleep_command() -> &'static str {
        if cfg!(windows) {
            "ping 127.0.0.1 -n 30 > nul"
        } else {
            "sleep 30"
        }
    }

    #[test]
    fn spawn_list_read_and_clean_process() {
        let temp = tempfile::tempdir().unwrap();
        let policy = policy(&temp);
        let manager = ProcessManager::memory();
        let sandbox = SandboxManager::policy_only();
        let process = manager
            .spawn(
                &sandbox,
                &policy,
                "session-1",
                temp.path().to_path_buf(),
                exit_command(),
            )
            .unwrap();
        assert_eq!(process.id, "job-1");
        assert!(process.pty);

        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut output = String::new();
        let mut cursor = 0;
        loop {
            let read = manager.read(&process.id, cursor, None).unwrap();
            cursor = read.next_cursor;
            output.push_str(&read.output);
            if read.process.status == ProcessStatus::Exited && output.contains("process-hello") {
                assert_eq!(read.process.exit_code, Some(0));
                break;
            }
            assert!(std::time::Instant::now() < deadline, "output: {output}");
            thread::sleep(Duration::from_millis(20));
        }
        let list = manager.list(Some("session-1"), true);
        assert_eq!(list.processes.len(), 1);
        assert_eq!(manager.clean(Some("session-1")).removed, 1);
        assert!(manager.list(None, true).processes.is_empty());
    }

    #[test]
    fn listener_receives_output_and_terminal_status_events() {
        let temp = tempfile::tempdir().unwrap();
        let policy = policy(&temp);
        let manager = ProcessManager::memory();
        let events = Arc::new(Mutex::new(Vec::<ProcessEventParams>::new()));
        let sink = Arc::clone(&events);
        manager.set_listener(move |event| {
            sink.lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(event);
        });
        let process = manager
            .spawn(
                &SandboxManager::policy_only(),
                &policy,
                "session-1",
                temp.path().to_path_buf(),
                exit_command(),
            )
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let finished = events
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .iter()
                .any(|event| {
                    event.process.id == process.id && event.process.status == ProcessStatus::Exited
                });
            if finished {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(20));
        }
        let events = events
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        assert_eq!(events[0].process.status, ProcessStatus::Running);
        assert_eq!(events[0].session_id, "session-1");
        let output: String = events
            .iter()
            .filter(|event| !event.output.is_empty())
            .inspect(|event| {
                assert!(event.next_cursor > event.start_cursor);
                assert!(event.next_cursor >= event.start_cursor + event.output.len() as u64);
            })
            .map(|event| event.output.clone())
            .collect();
        assert!(output.contains("process-hello"), "{output}");
        assert!(
            events
                .iter()
                .any(|event| event.process.status == ProcessStatus::Exited)
        );
        let _ = manager.clean(Some("session-1"));
    }

    #[test]
    fn terminate_marks_running_process_stopped() {
        let temp = tempfile::tempdir().unwrap();
        let policy = policy(&temp);
        let manager = ProcessManager::memory();
        let sandbox = SandboxManager::policy_only();
        let process = manager
            .spawn(
                &sandbox,
                &policy,
                "session-1",
                temp.path().to_path_buf(),
                sleep_command(),
            )
            .unwrap();
        let stopped = manager.terminate(&process.id).unwrap();
        assert_eq!(stopped.status, ProcessStatus::Stopped);
        assert_eq!(
            manager.status(&process.id).unwrap().status,
            ProcessStatus::Stopped
        );
    }

    #[test]
    fn pty_write_resize_and_cursor_read_round_trip() {
        let temp = tempfile::tempdir().unwrap();
        let policy = policy(&temp);
        let manager = ProcessManager::memory();
        let sandbox = SandboxManager::policy_only();
        let command = if cfg!(windows) { "findstr ." } else { "cat" };
        let process = manager
            .spawn(
                &sandbox,
                &policy,
                "session-1",
                temp.path().to_path_buf(),
                command,
            )
            .unwrap();
        assert!(process.pty);

        let resized = manager.resize(&process.id, 40, 120).unwrap();
        assert_eq!(resized.status, ProcessStatus::Running);
        manager.write(&process.id, "process-echo\n").unwrap();

        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut output = String::new();
        let mut cursor = 0;
        loop {
            let read = manager.read(&process.id, cursor, Some(8192)).unwrap();
            cursor = read.next_cursor;
            output.push_str(&read.output);
            if output.contains("process-echo") {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "output: {output}");
            thread::sleep(Duration::from_millis(20));
        }
        let stopped = manager.terminate(&process.id).unwrap();
        assert_eq!(stopped.status, ProcessStatus::Stopped);
        let tail = manager.tail(&process.id, 8192).unwrap();
        assert!(tail.output.contains("process-echo"), "{}", tail.output);
        assert_eq!(manager.clean(Some("session-1")).removed, 1);
    }

    #[test]
    fn startup_marks_persisted_running_processes_lost() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("processes.json");
        let stale = ProcessInfo {
            id: "job-4".to_owned(),
            session_id: "session-1".to_owned(),
            command: "sleep 99".to_owned(),
            workspace: temp.path().display().to_string(),
            pid: Some(99),
            status: ProcessStatus::Running,
            exit_code: None,
            pty: true,
            started_at_unix_ms: 1,
            output_truncated: false,
        };
        fs::write(&path, serde_json::to_string(&[stale]).unwrap()).unwrap();
        let manager = ProcessManager::with_registry(&path);
        let list = manager.list(Some("session-1"), true);
        assert_eq!(list.processes.len(), 1);
        assert_eq!(list.processes[0].status, ProcessStatus::Lost);
        let read = manager.read("job-4", 0, None).unwrap();
        assert!(read.output.contains("no longer recoverable"));
        let next = manager
            .spawn(
                &SandboxManager::policy_only(),
                &policy(&temp),
                "session-1",
                temp.path().to_path_buf(),
                exit_command(),
            )
            .unwrap();
        assert_eq!(next.id, "job-5");
        let _ = manager.clean(None);
    }
}
