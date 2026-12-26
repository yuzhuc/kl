use super::ClientError;
use crate::protocol::*;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
type PendingRequests = HashMap<u64, mpsc::Sender<Result<Value, ClientError>>>;

pub struct RpcClient {
    writer: Mutex<Box<dyn Write + Send>>,
    pending: Arc<Mutex<PendingRequests>>,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    child: Mutex<Option<Child>>,
    stderr: Arc<Mutex<VecDeque<String>>>,
}

impl RpcClient {
    pub(super) fn new(
        mut reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        child: Option<Child>,
        stderr: Option<Box<dyn Read + Send>>,
        event_tx: mpsc::Sender<Value>,
    ) -> Self {
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));
        let stopping = Arc::new(AtomicBool::new(false));
        let stderr_lines = Arc::new(Mutex::new(VecDeque::new()));
        if let Some(stderr) = stderr {
            let lines = stderr_lines.clone();
            std::thread::spawn(move || drain_stderr(stderr, lines));
        }
        let reader_pending = pending.clone();
        let reader_closed = closed.clone();
        let reader_stopping = stopping.clone();
        let reader_stderr = stderr_lines.clone();
        std::thread::spawn(move || {
            read_loop(
                reader.as_mut(),
                reader_pending,
                reader_closed,
                reader_stopping,
                reader_stderr,
                event_tx,
            );
        });
        Self {
            writer: Mutex::new(writer),
            pending,
            next_id: AtomicU64::new(1),
            closed,
            stopping,
            child: Mutex::new(child),
            stderr: stderr_lines,
        }
    }

    pub fn request(&self, method: &str, params: Option<Value>) -> Result<Value, ClientError> {
        self.request_cancellable(method, params, None)
    }

    pub fn request_cancellable(
        &self,
        method: &str,
        params: Option<Value>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Value, ClientError> {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(ClientError::Cancelled);
        }
        if self.closed.load(Ordering::Relaxed) {
            return Err(ClientError::Io("core connection is closed".to_owned()));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel();
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(id, sender);
        let mut message = serde_json::Map::new();
        message.insert("jsonrpc".to_owned(), json!("2.0"));
        message.insert("kl_protocol".to_owned(), json!(PROTOCOL_VERSION));
        message.insert("id".to_owned(), json!(id));
        message.insert("method".to_owned(), json!(method));
        if let Some(params) = params {
            message.insert("params".to_owned(), params);
        }
        let mut encoded = match serde_json::to_vec(&Value::Object(message)) {
            Ok(encoded) => encoded,
            Err(error) => {
                self.pending
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&id);
                return Err(ClientError::Config(error.to_string()));
            }
        };
        encoded.push(b'\n');
        let write_result = {
            let mut writer = self
                .writer
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            writer.write_all(&encoded).and_then(|_| writer.flush())
        };
        if let Err(error) = write_result {
            self.pending
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(&id);
            return Err(ClientError::Io(error.to_string()));
        }
        let Some(cancel) = cancel else {
            return receiver.recv().unwrap_or_else(|_| {
                Err(ClientError::Io(
                    "core connection closed before the response arrived".to_owned(),
                ))
            });
        };
        loop {
            match receiver.recv_timeout(Duration::from_millis(20)) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if cancel.load(Ordering::Relaxed) {
                        self.pending
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .remove(&id);
                        return Err(ClientError::Cancelled);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(ClientError::Io(
                        "core connection closed before the response arrived".to_owned(),
                    ));
                }
            }
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    pub fn stderr_text(&self) -> String {
        self.stderr
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Drop for RpcClient {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Relaxed);
        if let Some(mut child) = self
            .child
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn read_loop(
    reader: &mut dyn Read,
    pending: Arc<Mutex<PendingRequests>>,
    closed: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    stderr: Arc<Mutex<VecDeque<String>>>,
    event_tx: mpsc::Sender<Value>,
) {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let reason = loop {
        match reader.read(&mut chunk) {
            Ok(0) => break "core connection closed".to_owned(),
            Ok(count) => {
                buffer.extend_from_slice(&chunk[..count]);
                while let Some(end) = buffer.iter().position(|byte| *byte == b'\n') {
                    let line: Vec<u8> = buffer.drain(..=end).collect();
                    let Ok(value) = serde_json::from_slice::<Value>(&line) else {
                        continue;
                    };
                    dispatch_message(value, &pending, &event_tx);
                }
            }
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(error) => break format!("core connection failed: {error}"),
        }
    };
    closed.store(true, Ordering::Relaxed);
    let mut pending = pending.lock().unwrap_or_else(|error| error.into_inner());
    for (_, sender) in pending.drain() {
        let _ = sender.send(Err(ClientError::Io(reason.clone())));
    }
    drop(pending);
    if !stopping.load(Ordering::Relaxed) {
        let stderr = stderr
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ");
        let reason = if stderr.is_empty() {
            reason
        } else {
            format!("{reason}: {stderr}")
        };
        let _ = event_tx.send(json!({
            "method": "connection.closed",
            "params": {"reason": reason}
        }));
    }
}

fn dispatch_message(
    value: Value,
    pending: &Arc<Mutex<PendingRequests>>,
    event_tx: &mpsc::Sender<Value>,
) {
    if value.get("method").and_then(Value::as_str) == Some(methods::EVENT) {
        let _ = event_tx.send(value);
        return;
    }
    let Some(id) = value.get("id").and_then(Value::as_u64) else {
        return;
    };
    let Some(sender) = pending
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(&id)
    else {
        return;
    };
    if let Some(error) = value.get("error") {
        let _ = sender.send(Err(ClientError::Rpc {
            code: error.get("code").and_then(Value::as_i64).unwrap_or(-32603),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unknown core error")
                .to_owned(),
            data: error.get("data").cloned(),
        }));
    } else {
        let _ = sender.send(Ok(value.get("result").cloned().unwrap_or(Value::Null)));
    }
}

fn drain_stderr(mut stderr: Box<dyn Read + Send>, lines: Arc<Mutex<VecDeque<String>>>) {
    let mut data = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        match stderr.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(count) => {
                data.extend_from_slice(&chunk[..count]);
                while let Some(end) = data.iter().position(|byte| *byte == b'\n') {
                    let line: Vec<u8> = data.drain(..=end).collect();
                    let line = String::from_utf8_lossy(&line).trim().to_owned();
                    if !line.is_empty() {
                        let mut lines = lines.lock().unwrap_or_else(|error| error.into_inner());
                        lines.push_back(line);
                        while lines.len() > 20 {
                            lines.pop_front();
                        }
                    }
                }
            }
        }
    }
}
