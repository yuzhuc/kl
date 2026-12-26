use super::discovery::{
    absolute_string, discover_endpoint, env_non_empty, locate_core, resolve_home,
};
use super::transport::{connect_endpoint, parse_tcp, start_stdio_core};
use super::{ClientError, ClientOptions, HandshakeInfo, RpcClient};
use crate::protocol::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
pub fn connect(
    options: &ClientOptions,
    event_tx: mpsc::Sender<Value>,
) -> Result<Arc<RpcClient>, ClientError> {
    let endpoint = resolve_endpoint(options)
        .ok_or_else(|| ClientError::Config("no core endpoint available".to_owned()))?;
    let home = resolve_home(options);
    connect_endpoint(&endpoint, options, &home, event_tx).map(Arc::new)
}

pub fn start_stdio(
    options: &ClientOptions,
    event_tx: mpsc::Sender<Value>,
) -> Result<Arc<RpcClient>, ClientError> {
    start_stdio_core(options, event_tx).map(Arc::new)
}

pub fn resolve_endpoint(options: &ClientOptions) -> Option<String> {
    options
        .endpoint
        .clone()
        .or_else(|| env_non_empty("KL_CORE_ENDPOINT"))
        .or_else(|| discover_endpoint(&resolve_home(options)))
}

pub fn connect_or_start(
    options: &ClientOptions,
    event_tx: mpsc::Sender<Value>,
) -> Result<(Arc<RpcClient>, bool), ClientError> {
    let home = resolve_home(options);
    let explicit = options
        .endpoint
        .clone()
        .or_else(|| env_non_empty("KL_CORE_ENDPOINT"));
    let discovered = explicit
        .is_none()
        .then(|| discover_endpoint(&home))
        .flatten();
    if let Some(endpoint) = explicit.clone().or(discovered) {
        match connect_endpoint(&endpoint, options, &home, event_tx.clone()) {
            Ok(client) => return Ok((Arc::new(client), true)),
            Err(error) => {
                if explicit.is_some() || parse_tcp(&endpoint).is_some() {
                    return Err(error);
                }
            }
        }
    }
    if options.background_core {
        if let Ok(client) = try_start_background_core(options, event_tx.clone()) {
            return Ok((client, true));
        }
    }
    let client = start_stdio(options, event_tx)?;
    Ok((client, false))
}

fn try_start_background_core(
    options: &ClientOptions,
    event_tx: mpsc::Sender<Value>,
) -> Result<Arc<RpcClient>, ClientError> {
    let core = locate_core(options.core_path.as_deref())?;
    let home = resolve_home(options);
    let socket = background_socket_name(&home);
    let mut command = Command::new(&core);
    command
        .arg("--daemon")
        .arg("--socket")
        .arg(&socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(config) = &options.config_path {
        let config = absolute_string(config);
        command
            .arg("--config")
            .arg(&config)
            .env("KL_CONFIG", &config);
    }
    if let Some(home_path) = &options.home_path {
        let home_path = absolute_string(home_path);
        command
            .arg("--home")
            .arg(&home_path)
            .env("KL_HOME", &home_path);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let status = command
        .status()
        .map_err(|error| ClientError::Io(format!("cannot start {}: {error}", core.display())))?;
    let deadline = Instant::now()
        + if status.success() {
            Duration::from_secs(10)
        } else {
            Duration::from_secs(2)
        };
    loop {
        if resolve_endpoint(options).is_some() {
            return connect(options, event_tx);
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(ClientError::Io(
        "background core did not publish an endpoint".to_owned(),
    ))
}

pub fn background_socket_name(home: &Path) -> String {
    let full = std::path::absolute(home).unwrap_or_else(|_| home.to_path_buf());
    let text = full.to_string_lossy();
    let text = if cfg!(windows) {
        text.to_uppercase()
    } else {
        text.into_owned()
    };
    let hash = Sha256::digest(text.as_bytes());
    let suffix: String = hash
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("kl-core-{suffix}")
}

pub fn handshake(
    client: &RpcClient,
    options: &ClientOptions,
) -> Result<HandshakeInfo, ClientError> {
    let mut params = json!({
        "client_name": options.client_name.as_deref().unwrap_or(CLIENT_NAME),
        "client_version": env!("CARGO_PKG_VERSION"),
        "protocol_versions": [PROTOCOL_VERSION],
        "features": ["events", "attachments", "user-input"]
    });
    let token = options
        .token
        .clone()
        .or_else(|| env_non_empty("KL_CORE_TOKEN"));
    if let Some(token) = token {
        params["token"] = json!(token);
    }
    let result = client.request(methods::HANDSHAKE, Some(params))?;
    let protocol_version = result
        .get("protocol_version")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let minimum = result
        .get("min_protocol_version")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    if protocol_version != PROTOCOL_VERSION || minimum > PROTOCOL_VERSION {
        return Err(ClientError::Config(format!(
            "incompatible core protocol {protocol_version} (client {PROTOCOL_VERSION})"
        )));
    }
    Ok(HandshakeInfo {
        server_name: result
            .get("server_name")
            .and_then(Value::as_str)
            .unwrap_or(CORE_NAME)
            .to_owned(),
        server_version: result
            .get("server_version")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned(),
        protocol_version,
        features: result
            .get("features")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    })
}
