mod connection;
mod events;
mod lease;
mod turns;
mod types;

pub use types::{EventPoll, SessionOptions, SessionSnapshot, TurnStarted};

use crate::client::{
    ClientError, ClientOptions, HandshakeInfo, connect_or_start, handshake, resolve_home,
};
use crate::protocol::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use self::events::parse_session_snapshot;
struct Inner {
    rpc: Arc<crate::client::RpcClient>,
    snapshot: SessionSnapshot,
    server_mode: bool,
    writer: bool,
    handshake: HandshakeInfo,
}

pub struct SessionClient {
    client_options: ClientOptions,
    session_options: Mutex<SessionOptions>,
    inner: Mutex<Inner>,
    event_tx: mpsc::Sender<Value>,
    event_rx: Mutex<mpsc::Receiver<Value>>,
    last_seq: AtomicU64,
    reconnect_lock: Mutex<()>,
    lease_stop: Mutex<Option<Arc<AtomicBool>>>,
}

impl SessionClient {
    pub fn open(
        client_options: ClientOptions,
        session_options: SessionOptions,
    ) -> Result<Self, ClientError> {
        let (event_tx, event_rx) = mpsc::channel();
        let (rpc, server_mode) = connect_or_start(&client_options, event_tx.clone())?;
        let handshake = handshake(&rpc, &client_options)?;

        let info = if let Some(session_id) = session_options
            .session_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            rpc.request(
                methods::SESSION_RESUME,
                Some(json!({"session_id": session_id})),
            )?
        } else {
            let workspace = session_options
                .workspace
                .clone()
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
            let workspace = std::path::absolute(&workspace).unwrap_or(workspace);
            let mut params = json!({"workspace": workspace.to_string_lossy()});
            if let Some(provider) = session_options
                .provider
                .as_deref()
                .filter(|value| !value.is_empty())
            {
                params["provider"] = json!(provider);
            }
            if let Some(model) = session_options
                .model
                .as_deref()
                .filter(|value| !value.is_empty())
            {
                params["model"] = json!(model);
            }
            if let Some(prompt_cache_key) = &session_options.prompt_cache_key {
                params["prompt_cache_key"] = serde_json::to_value(prompt_cache_key)?;
            }
            if session_options.ephemeral {
                params["ephemeral"] = json!(true);
            }
            rpc.request(methods::SESSION_CREATE, Some(params))?
        };
        let snapshot = parse_session_snapshot(&info);
        let client = Self {
            client_options,
            session_options: Mutex::new(session_options),
            inner: Mutex::new(Inner {
                rpc,
                snapshot,
                server_mode,
                writer: !server_mode,
                handshake,
            }),
            event_tx,
            event_rx: Mutex::new(event_rx),
            last_seq: AtomicU64::new(0),
            reconnect_lock: Mutex::new(()),
            lease_stop: Mutex::new(None),
        };
        if server_mode {
            client.attach_initial()?;
            let _ = client.try_acquire_lease()?;
        }
        Ok(client)
    }

    /// Connects and handshakes without creating or resuming a session.
    /// Multi-session hosts (e.g. the Tauri sidebar) list/create/switch
    /// sessions themselves via `create_session`/`switch_session`.
    pub fn open_detached(client_options: ClientOptions) -> Result<Self, ClientError> {
        let (event_tx, event_rx) = mpsc::channel();
        let (rpc, server_mode) = connect_or_start(&client_options, event_tx.clone())?;
        let handshake = handshake(&rpc, &client_options)?;
        Ok(Self {
            client_options,
            session_options: Mutex::new(SessionOptions::default()),
            inner: Mutex::new(Inner {
                rpc,
                snapshot: SessionSnapshot {
                    session_id: String::new(),
                    workspace: String::new(),
                    provider: String::new(),
                    model: String::new(),
                    message_count: 0,
                    turn_state: String::new(),
                    name: None,
                    kind: SessionKind::Main,
                    parent_session_id: None,
                },
                server_mode,
                writer: !server_mode,
                handshake,
            }),
            event_tx,
            event_rx: Mutex::new(event_rx),
            last_seq: AtomicU64::new(0),
            reconnect_lock: Mutex::new(()),
            lease_stop: Mutex::new(None),
        })
    }
    pub fn handshake(&self) -> HandshakeInfo {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .handshake
            .clone()
    }

    pub fn snapshot(&self) -> SessionSnapshot {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .snapshot
            .clone()
    }

    pub fn session_id(&self) -> String {
        self.snapshot().session_id
    }

    pub fn client_options(&self) -> ClientOptions {
        self.client_options.clone()
    }

    pub fn is_server_mode(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .server_mode
    }

    pub fn is_writer(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .writer
    }

    pub fn last_seq(&self) -> u64 {
        self.last_seq.load(Ordering::Relaxed)
    }

    pub fn request(&self, method: &str, params: Option<Value>) -> Result<Value, ClientError> {
        let rpc = self.rpc();
        rpc.request(method, params)
    }

    pub fn request_cancellable(
        &self,
        method: &str,
        params: Option<Value>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Value, ClientError> {
        let rpc = self.rpc();
        rpc.request_cancellable(method, params, cancel)
    }

    fn rpc(&self) -> Arc<crate::client::RpcClient> {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .rpc
            .clone()
    }
}

impl Drop for SessionClient {
    fn drop(&mut self) {
        self.stop_lease_renewal();
    }
}

pub fn default_workspace() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn core_home(options: &ClientOptions) -> PathBuf {
    resolve_home(options)
}
