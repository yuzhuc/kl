use super::SessionClient;
use super::types::{EventPoll, SessionSnapshot};
use crate::protocol::{PROTOCOL_VERSION, SessionKind, methods};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

impl SessionClient {
    pub fn poll_event(&self, timeout: Duration) -> EventPoll {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let result = {
                let receiver = self
                    .event_rx
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if remaining.is_zero() {
                    receiver.try_recv().map_err(|error| match error {
                        mpsc::TryRecvError::Empty => mpsc::RecvTimeoutError::Timeout,
                        mpsc::TryRecvError::Disconnected => mpsc::RecvTimeoutError::Disconnected,
                    })
                } else {
                    receiver.recv_timeout(remaining)
                }
            };
            match result {
                Ok(value) => {
                    if self.accept_event(&value) {
                        return EventPoll::Event(value);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => return EventPoll::Timeout,
                Err(mpsc::RecvTimeoutError::Disconnected) => return EventPoll::Closed,
            }
        }
    }

    fn accept_event(&self, value: &Value) -> bool {
        if value.get("method").and_then(Value::as_str) == Some("connection.closed") {
            return true;
        }
        let Some(params) = value.get("params") else {
            return true;
        };
        let current = self.session_id();
        if let Some(session_id) = params.get("session_id").and_then(Value::as_str) {
            if session_id != current {
                return false;
            }
        }
        if let Some(seq) = params.get("seq").and_then(Value::as_u64) {
            let previous = self.last_seq.load(Ordering::Relaxed);
            if seq <= previous {
                return false;
            }
            self.last_seq.store(seq, Ordering::Relaxed);
        }
        true
    }
}

pub(super) fn parse_session_snapshot(value: &Value) -> SessionSnapshot {
    SessionSnapshot {
        session_id: value
            .get("session_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        workspace: value
            .get("workspace")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        provider: value
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        model: value
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        message_count: value
            .get("message_count")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
        turn_state: value
            .get("turn_state")
            .and_then(Value::as_str)
            .unwrap_or("idle")
            .to_owned(),
        name: value
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| value.get("task").and_then(Value::as_str))
            .map(str::to_owned),
        kind: match value.get("kind").and_then(Value::as_str) {
            Some("subagent") => SessionKind::Subagent,
            Some("side") => SessionKind::Side,
            _ => SessionKind::Main,
        },
        parent_session_id: value
            .get("parent_session_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}

pub(super) fn forward_replay(event_tx: &mpsc::Sender<Value>, attach: &Value) {
    let Some(replay) = attach.get("replay").and_then(Value::as_array) else {
        return;
    };
    for params in replay {
        let _ = event_tx.send(json!({
            "jsonrpc": "2.0",
            "kl_protocol": PROTOCOL_VERSION,
            "method": methods::EVENT,
            "params": params
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_side_session_kind_and_parent() {
        let snapshot = parse_session_snapshot(&json!({
            "session_id": "side-1",
            "workspace": "D:\\work",
            "provider": "scripted",
            "model": "scripted",
            "message_count": 3,
            "turn_state": "idle",
            "kind": "side",
            "parent_session_id": "parent-1"
        }));
        assert_eq!(snapshot.kind, SessionKind::Side);
        assert_eq!(snapshot.parent_session_id.as_deref(), Some("parent-1"));
    }
}
