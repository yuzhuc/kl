use super::SessionClient;
use super::events::{forward_replay, parse_session_snapshot};
use super::types::SessionSnapshot;
use crate::client::{ClientError, connect, connect_or_start, handshake};
use crate::protocol::{
    PromptHistorySearchParams, PromptHistorySearchResult, SessionArchiveResult,
    SessionDeleteResult, SessionHideResult, SessionHistoryParams, SessionHistoryResult,
    SessionItemListParams, SessionItemListResult, SessionItemReadParams, SessionItemReadResult,
    SessionListParams, SessionListResult, SessionPinResult, SessionRewindParams,
    SessionRewindResult, SessionSideCloseResult, SessionSideListParams, SessionSideListResult,
    SessionSideStartParams, SessionSideStartResult, SessionStopResult, methods,
};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::Ordering;

impl SessionClient {
    pub fn request_reconnecting(
        &self,
        method: &str,
        params: Option<Value>,
    ) -> Result<Value, ClientError> {
        match self.request(method, params.clone()) {
            Err(error) if error.is_io() && self.is_server_mode() => {
                self.reconnect()?;
                self.request(method, params)
            }
            other => other,
        }
    }

    pub fn reconnect(&self) -> Result<(), ClientError> {
        let _guard = self
            .reconnect_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        self.stop_lease_renewal();
        let server_mode = self.is_server_mode();
        let rpc = if server_mode {
            connect(&self.client_options, self.event_tx.clone())?
        } else {
            connect_or_start(&self.client_options, self.event_tx.clone())?.0
        };
        let handshake = handshake(&rpc, &self.client_options)?;
        let session_id = self.session_id();
        rpc.request(
            methods::SESSION_RESUME,
            Some(json!({"session_id": session_id})),
        )?;
        if server_mode {
            let after = self.last_seq.load(Ordering::Relaxed);
            let attach = rpc.request(
                methods::SESSION_ATTACH,
                Some(json!({"session_id": session_id, "after_seq": after})),
            )?;
            forward_replay(&self.event_tx, &attach);
        }
        {
            let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
            inner.rpc = rpc;
            inner.server_mode = server_mode;
            inner.writer = !server_mode;
            inner.handshake = handshake;
        }
        if server_mode {
            let _ = self.try_acquire_lease()?;
        }
        Ok(())
    }

    pub fn switch_session(&self, session_id: &str) -> Result<SessionSnapshot, ClientError> {
        self.stop_lease_renewal();
        let rpc = self.rpc();
        let info = rpc.request(
            methods::SESSION_RESUME,
            Some(json!({"session_id": session_id})),
        )?;
        let snapshot = parse_session_snapshot(&info);
        if self.is_server_mode() {
            let attach = rpc.request(
                methods::SESSION_ATTACH,
                Some(json!({"session_id": session_id})),
            )?;
            self.last_seq.store(
                attach.get("last_seq").and_then(Value::as_u64).unwrap_or(0),
                Ordering::Relaxed,
            );
        } else {
            self.last_seq.store(0, Ordering::Relaxed);
        }
        {
            let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
            inner.snapshot = snapshot.clone();
            inner.writer = !inner.server_mode;
        }
        self.session_options
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .session_id = Some(session_id.to_owned());
        if self.is_server_mode() {
            let _ = self.try_acquire_lease()?;
        }
        Ok(snapshot)
    }

    pub fn create_session(&self, workspace: &Path) -> Result<SessionSnapshot, ClientError> {
        self.stop_lease_renewal();
        let rpc = self.rpc();
        let workspace = std::path::absolute(workspace).unwrap_or_else(|_| workspace.to_path_buf());
        let prompt_cache_key = self
            .session_options
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .prompt_cache_key
            .clone();
        let mut params = json!({"workspace": workspace.to_string_lossy()});
        if let Some(prompt_cache_key) = prompt_cache_key {
            params["prompt_cache_key"] = serde_json::to_value(prompt_cache_key)?;
        }
        let info = rpc.request(methods::SESSION_CREATE, Some(params))?;
        let snapshot = parse_session_snapshot(&info);
        if self.is_server_mode() {
            let attach = rpc.request(
                methods::SESSION_ATTACH,
                Some(json!({"session_id": snapshot.session_id})),
            )?;
            self.last_seq.store(
                attach.get("last_seq").and_then(Value::as_u64).unwrap_or(0),
                Ordering::Relaxed,
            );
        } else {
            self.last_seq.store(0, Ordering::Relaxed);
        }
        {
            let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
            inner.snapshot = snapshot;
            inner.writer = !inner.server_mode;
        }
        if self.is_server_mode() {
            let _ = self.try_acquire_lease()?;
        }
        Ok(self.snapshot())
    }

    pub fn list_sessions(
        &self,
        params: SessionListParams,
    ) -> Result<SessionListResult, ClientError> {
        let value =
            self.request_reconnecting(
                methods::SESSION_LIST,
                Some(serde_json::to_value(params).map_err(|error| {
                    ClientError::Config(format!("session.list params: {error}"))
                })?),
            )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.list response: {error}")))
    }

    pub fn history(
        &self,
        session_id: &str,
        limit: usize,
        before_seq: Option<u64>,
    ) -> Result<SessionHistoryResult, ClientError> {
        let params = SessionHistoryParams {
            session_id: session_id.to_owned(),
            limit,
            before_seq,
        };
        let value = self.request_reconnecting(
            methods::SESSION_HISTORY,
            Some(serde_json::to_value(params).map_err(|error| {
                ClientError::Config(format!("session.history params: {error}"))
            })?),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.history response: {error}")))
    }

    pub fn items(
        &self,
        session_id: &str,
        limit: usize,
        cursor: Option<String>,
    ) -> Result<SessionItemListResult, ClientError> {
        let params = SessionItemListParams {
            session_id: session_id.to_owned(),
            limit,
            cursor,
        };
        let value = self.request_reconnecting(
            methods::SESSION_ITEM_LIST,
            Some(serde_json::to_value(params).map_err(|error| {
                ClientError::Config(format!("session.item.list params: {error}"))
            })?),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.item.list response: {error}")))
    }

    pub fn item(
        &self,
        session_id: &str,
        item_id: &str,
    ) -> Result<SessionItemReadResult, ClientError> {
        let params = SessionItemReadParams {
            session_id: session_id.to_owned(),
            item_id: item_id.to_owned(),
        };
        let value = self.request_reconnecting(
            methods::SESSION_ITEM_READ,
            Some(serde_json::to_value(params).map_err(|error| {
                ClientError::Config(format!("session.item.read params: {error}"))
            })?),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.item.read response: {error}")))
    }

    pub fn rewind(
        &self,
        session_id: &str,
        from_seq: u64,
    ) -> Result<SessionRewindResult, ClientError> {
        let params = SessionRewindParams {
            session_id: session_id.to_owned(),
            from_seq,
        };
        let value =
            self.request_reconnecting(
                methods::SESSION_REWIND,
                Some(serde_json::to_value(params).map_err(|error| {
                    ClientError::Config(format!("session.rewind params: {error}"))
                })?),
            )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.rewind response: {error}")))
    }

    pub fn search_prompt_history(
        &self,
        query: Option<String>,
        cursor: Option<usize>,
        limit: Option<usize>,
    ) -> Result<PromptHistorySearchResult, ClientError> {
        let params = PromptHistorySearchParams {
            query,
            cursor,
            limit,
        };
        let value = self.request_reconnecting(
            methods::PROMPT_HISTORY_SEARCH,
            Some(serde_json::to_value(params).map_err(|error| {
                ClientError::Config(format!("prompt.history.search params: {error}"))
            })?),
        )?;
        serde_json::from_value(value).map_err(|error| {
            ClientError::Config(format!("prompt.history.search response: {error}"))
        })
    }

    pub fn fork_session_id(&self) -> Result<String, ClientError> {
        let session_id = self.session_id();
        let result = self.request(
            methods::SESSION_FORK,
            Some(json!({"session_id": session_id})),
        )?;
        result
            .get("session_id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| ClientError::Config("session.fork returned no session_id".to_owned()))
    }

    pub fn fork_session_from(&self, session_id: &str) -> Result<SessionSnapshot, ClientError> {
        let result = self.request_reconnecting(
            methods::SESSION_FORK,
            Some(json!({"session_id": session_id})),
        )?;
        let fork_id = result
            .get("session_id")
            .and_then(Value::as_str)
            .ok_or_else(|| ClientError::Config("session.fork returned no session_id".to_owned()))?
            .to_owned();
        self.switch_session(&fork_id)
    }

    pub fn fork_session(&self) -> Result<SessionSnapshot, ClientError> {
        self.fork_session_from(&self.session_id())
    }

    pub fn start_side(
        &self,
        parent_session_id: &str,
        reuse: bool,
    ) -> Result<SessionSideStartResult, ClientError> {
        let params = SessionSideStartParams {
            parent_session_id: Some(parent_session_id.to_owned()),
            reuse,
        };
        let value = self.request_reconnecting(
            methods::SESSION_SIDE_START,
            Some(serde_json::to_value(params)?),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.side.start response: {error}")))
    }

    pub fn list_sides(
        &self,
        parent_session_id: Option<&str>,
    ) -> Result<SessionSideListResult, ClientError> {
        let params = SessionSideListParams {
            parent_session_id: parent_session_id.map(str::to_owned),
        };
        let value = self.request_reconnecting(
            methods::SESSION_SIDE_LIST,
            Some(serde_json::to_value(params)?),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.side.list response: {error}")))
    }

    pub fn close_side(&self, session_id: &str) -> Result<SessionSideCloseResult, ClientError> {
        let value = self.request_reconnecting(
            methods::SESSION_SIDE_CLOSE,
            Some(json!({"session_id": session_id})),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.side.close response: {error}")))
    }

    pub fn archive_session(
        &self,
        session_id: &str,
        archived: bool,
    ) -> Result<SessionArchiveResult, ClientError> {
        let value = self.request_reconnecting(
            methods::SESSION_ARCHIVE,
            Some(json!({"session_id": session_id, "archived": archived})),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.archive response: {error}")))
    }

    pub fn delete_session(&self, session_id: &str) -> Result<SessionDeleteResult, ClientError> {
        let value = self.request_reconnecting(
            methods::SESSION_DELETE,
            Some(json!({"session_id": session_id})),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.delete response: {error}")))
    }

    pub fn set_session_pinned(
        &self,
        session_id: &str,
        pinned: bool,
    ) -> Result<SessionPinResult, ClientError> {
        let value = self.request_reconnecting(
            methods::SESSION_PIN,
            Some(json!({"session_id": session_id, "pinned": pinned})),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.pin response: {error}")))
    }

    pub fn set_session_hidden(
        &self,
        session_id: &str,
        hidden: bool,
    ) -> Result<SessionHideResult, ClientError> {
        let value = self.request_reconnecting(
            methods::SESSION_HIDE,
            Some(json!({"session_id": session_id, "hidden": hidden})),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.hide response: {error}")))
    }

    pub fn stop_session(&self, session_id: &str) -> Result<SessionStopResult, ClientError> {
        let value = self.request_reconnecting(
            methods::SESSION_STOP,
            Some(json!({"session_id": session_id})),
        )?;
        serde_json::from_value(value)
            .map_err(|error| ClientError::Config(format!("session.stop response: {error}")))
    }

    pub(super) fn attach_initial(&self) -> Result<(), ClientError> {
        let session_id = self.session_id();
        let rpc = self.rpc();
        let attach = rpc.request(
            methods::SESSION_ATTACH,
            Some(json!({"session_id": session_id})),
        )?;
        let last_seq = attach.get("last_seq").and_then(Value::as_u64).unwrap_or(0);
        self.last_seq.store(last_seq, Ordering::Relaxed);
        let skip = self
            .session_options
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .skip_initial_replay;
        if !skip {
            self.last_seq.store(0, Ordering::Relaxed);
            forward_replay(&self.event_tx, &attach);
        }
        Ok(())
    }
}
