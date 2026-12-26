use kl_exec::CommandSpec;
use kl_policy::Action;
use kl_protocol::{
    McpEventKind, McpEventNotification, McpEventParams, McpInspectResult, McpPromptArgumentInfo,
    McpPromptGetResult, McpPromptInfo, McpPromptMessage, McpResourceContentInfo, McpResourceInfo,
    McpResourceReadResult, McpResourceSubscriptionInfo, McpResourceTemplateInfo, McpServerInfo,
    McpToolInfo, QuestionOption, UserInputAction, UserInputAnswer, UserQuestion,
};
use kl_sandbox::{SandboxChild, SandboxError, SandboxManager, SandboxPolicy};
use kl_tools::{
    PolicyRequest, Tool, ToolContext, ToolError, ToolOutcome, ToolRegistry, ToolSource,
    UserInputGate, UserInputRequest,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::Emitter;

const CONFIG_FILE: &str = "mcp.toml";
const RESOURCE_TEXT_LIMIT: usize = 16 * 1024;
const RESOURCE_BLOB_LIMIT: usize = 64 * 1024;
const MCP_CONTEXT_LIMIT: usize = 64 * 1024;
const HTTP_RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub enum McpTransport {
    #[serde(rename = "stdio")]
    Stdio,
    #[serde(rename = "http", alias = "streamable_http", alias = "streamable-http")]
    StreamableHttp,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct McpConfig {
    #[serde(default)]
    pub servers: BTreeMap<String, McpServerConfig>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct McpServerConfig {
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub transport: Option<McpTransport>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default)]
    pub context_resources: Vec<String>,
}

fn enabled_by_default() -> bool {
    true
}

impl McpConfig {
    pub fn enabled_servers(&self) -> impl Iterator<Item = (&str, &McpServerConfig)> {
        self.servers
            .iter()
            .filter(|(_, server)| server.enabled)
            .map(|(name, server)| (name.as_str(), server))
    }
}

impl McpServerConfig {
    fn transport(&self) -> McpTransport {
        if let Some(transport) = self.transport {
            return transport;
        }
        if self
            .url
            .as_deref()
            .is_some_and(|url| !url.trim().is_empty())
        {
            return McpTransport::StreamableHttp;
        }
        McpTransport::Stdio
    }
}

pub fn load_config(home: &Path) -> Result<McpConfig, McpError> {
    let path = home.join(CONFIG_FILE);
    if !path.exists() {
        return Ok(McpConfig::default());
    }
    let text = std::fs::read_to_string(path)?;
    Ok(toml::from_str(&text)?)
}

#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid mcp config: {0}")]
    Config(#[from] toml::de::Error),
    #[error("mcp server timed out waiting for {0}")]
    Timeout(String),
    #[error("mcp server error: {0}")]
    Server(String),
    #[error("invalid mcp response: {0}")]
    Protocol(String),
    #[error("mcp sandbox error: {0}")]
    Sandbox(String),
}

struct Io {
    stdin: Box<dyn Write + Send>,
    lines: Receiver<String>,
    next_id: u64,
}

type NotificationHandler = Arc<dyn Fn(&str, &Value) + Send + Sync>;
type NotificationCell = Arc<Mutex<Option<NotificationHandler>>>;
type ActiveStdioResponse = Arc<Mutex<Option<(u64, mpsc::Sender<Value>)>>>;

fn notify_handler(cell: &NotificationCell, method: &str, params: &Value) {
    let handler = cell
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    if let Some(handler) = handler {
        handler(method, params);
    }
}

struct StdioTransport {
    stdin: Mutex<Box<dyn Write + Send>>,
    next_id: AtomicU64,
    active: ActiveStdioResponse,
    request_lock: Mutex<()>,
    handler: NotificationCell,
}

impl StdioTransport {
    fn new(io: Io) -> Self {
        let Io {
            stdin,
            lines,
            next_id,
        } = io;
        let active: ActiveStdioResponse = Arc::new(Mutex::new(None));
        let handler: NotificationCell = Arc::new(Mutex::new(None));
        let reader_active = active.clone();
        let reader_handler = handler.clone();
        std::thread::spawn(move || {
            for line in lines {
                let Ok(message) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if let Some(method) = message.get("method").and_then(Value::as_str)
                    && message.get("id").is_none()
                {
                    notify_handler(
                        &reader_handler,
                        method,
                        message.get("params").unwrap_or(&Value::Null),
                    );
                    continue;
                }
                let active = reader_active
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if let Some((_, sender)) = active.as_ref() {
                    let _ = sender.send(message);
                }
            }
        });
        Self {
            stdin: Mutex::new(stdin),
            next_id: AtomicU64::new(next_id),
            active,
            request_lock: Mutex::new(()),
            handler,
        }
    }
}

struct HttpState {
    next_id: u64,
    session_id: Option<String>,
    protocol_version: Option<String>,
}

struct HttpTransport {
    url: String,
    headers: BTreeMap<String, String>,
    state: Mutex<HttpState>,
    handler: NotificationCell,
    listener_stop: Mutex<Option<Arc<AtomicBool>>>,
}

enum ClientTransport {
    Stdio {
        transport: StdioTransport,
        child: Mutex<Option<SandboxChild>>,
    },
    Http(HttpTransport),
}

pub struct McpClient {
    transport: ClientTransport,
    timeout: Duration,
    capabilities: Value,
}

impl McpClient {
    pub fn connect(
        config: &McpServerConfig,
        timeout: Duration,
        sandbox: &SandboxManager,
        policy: &SandboxPolicy,
    ) -> Result<Self, McpError> {
        let transport = match config.transport() {
            McpTransport::Stdio => {
                let (io, child) = connect_stdio(config, sandbox, policy)?;
                ClientTransport::Stdio {
                    transport: StdioTransport::new(io),
                    child: Mutex::new(Some(child)),
                }
            }
            McpTransport::StreamableHttp => ClientTransport::Http(HttpTransport::new(config)?),
        };
        let mut client = Self {
            transport,
            timeout,
            capabilities: Value::Null,
        };
        let initialized = client.request(
            "initialize",
            json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "kl", "version": env!("CARGO_PKG_VERSION")}
            }),
        )?;
        if let ClientTransport::Http(http) = &client.transport {
            let version = initialized
                .get("protocolVersion")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|version| !version.is_empty())
                .unwrap_or("2025-03-26");
            http.state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .protocol_version = Some(version.to_owned());
        }
        client.capabilities = initialized
            .get("capabilities")
            .cloned()
            .unwrap_or_else(|| json!({}));
        client.notify("notifications/initialized", json!({}))?;
        Ok(client)
    }

    #[cfg(test)]
    fn from_stdio(io: Io, timeout: Duration) -> Self {
        Self {
            transport: ClientTransport::Stdio {
                transport: StdioTransport::new(io),
                child: Mutex::new(None),
            },
            timeout,
            capabilities: Value::Null,
        }
    }

    pub fn capabilities(&self) -> Vec<String> {
        let mut capabilities: Vec<String> = self
            .capabilities
            .as_object()
            .map(|capabilities| capabilities.keys().cloned().collect())
            .unwrap_or_default();
        capabilities.sort();
        capabilities
    }

    pub fn set_notification_handler<F>(&self, handler: F)
    where
        F: Fn(&str, &Value) + Send + Sync + 'static,
    {
        let handler: NotificationHandler = Arc::new(handler);
        match &self.transport {
            ClientTransport::Stdio { transport, .. } => {
                *transport
                    .handler
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()) = Some(handler);
            }
            ClientTransport::Http(http) => {
                *http
                    .handler
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()) = Some(handler);
            }
        }
    }

    fn supports_resource_subscribe(&self) -> bool {
        self.capabilities
            .pointer("/resources/subscribe")
            .and_then(Value::as_bool)
            == Some(true)
    }

    pub fn subscribe_resource(&self, uri: &str) -> Result<(), McpError> {
        let uri = uri.trim();
        if uri.is_empty() {
            return Err(McpError::Protocol(
                "resource uri must not be empty".to_owned(),
            ));
        }
        self.request("resources/subscribe", json!({"uri": uri}))?;
        if let ClientTransport::Http(http) = &self.transport {
            http.start_listener(self.timeout);
        }
        Ok(())
    }

    pub fn unsubscribe_resource(&self, uri: &str) -> Result<(), McpError> {
        let uri = uri.trim();
        if uri.is_empty() {
            return Err(McpError::Protocol(
                "resource uri must not be empty".to_owned(),
            ));
        }
        self.request("resources/unsubscribe", json!({"uri": uri}))?;
        Ok(())
    }

    pub fn list_tools(&self) -> Result<Vec<McpToolSpec>, McpError> {
        let result = self.request("tools/list", json!({}))?;
        let tools = result
            .get("tools")
            .and_then(Value::as_array)
            .ok_or_else(|| McpError::Protocol("tools/list returned no tools array".to_owned()))?;
        Ok(tools
            .iter()
            .filter_map(|tool| {
                let name = tool.get("name")?.as_str()?.to_owned();
                Some(McpToolSpec {
                    name,
                    description: tool
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    parameters: tool
                        .get("inputSchema")
                        .cloned()
                        .unwrap_or_else(|| json!({"type": "object"})),
                })
            })
            .collect())
    }
}

fn connect_stdio(
    config: &McpServerConfig,
    sandbox: &SandboxManager,
    policy: &SandboxPolicy,
) -> Result<(Io, SandboxChild), McpError> {
    if config.command.trim().is_empty() {
        return Err(McpError::Protocol(
            "stdio MCP server requires a command".to_owned(),
        ));
    }
    let spec = CommandSpec::new(
        &config.command,
        config.args.clone(),
        policy.workspace.clone(),
    );
    let mut child = sandbox.spawn(&spec, policy).map_err(sandbox_error)?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| McpError::Io(std::io::Error::other("mcp stdin unavailable")))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| McpError::Io(std::io::Error::other("mcp stdout unavailable")))?;
    // The sandbox backends always pipe stderr; drain it so a chatty server
    // cannot fill the pipe and block on its own writes.
    if let Some(mut stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        });
    }
    let (sender, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { return };
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    Ok((
        Io {
            stdin: Box::new(stdin),
            lines,
            next_id: 1,
        },
        child,
    ))
}

impl McpClient {
    pub fn list_resources(&self, server: &str) -> Result<Vec<McpResourceInfo>, McpError> {
        let result = self.request("resources/list", json!({}))?;
        let resources = result
            .get("resources")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                McpError::Protocol("resources/list returned no resources array".to_owned())
            })?;
        Ok(resources
            .iter()
            .filter_map(|resource| {
                let uri = resource.get("uri")?.as_str()?.trim();
                if uri.is_empty() {
                    return None;
                }
                let name = resource
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .unwrap_or(uri);
                Some(McpResourceInfo {
                    server: server.to_owned(),
                    uri: uri.to_owned(),
                    name: name.to_owned(),
                    description: resource
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    mime_type: resource
                        .get("mimeType")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                })
            })
            .collect())
    }

    pub fn list_resource_templates(
        &self,
        server: &str,
    ) -> Result<Vec<McpResourceTemplateInfo>, McpError> {
        let result = self.request("resources/templates/list", json!({}))?;
        let templates = result
            .get("resourceTemplates")
            .or_else(|| result.get("resource_templates"))
            .and_then(Value::as_array)
            .ok_or_else(|| {
                McpError::Protocol(
                    "resources/templates/list returned no resourceTemplates array".to_owned(),
                )
            })?;
        Ok(templates
            .iter()
            .filter_map(|template| {
                let uri_template = template
                    .get("uriTemplate")
                    .or_else(|| template.get("uri_template"))?
                    .as_str()?
                    .trim();
                if uri_template.is_empty() {
                    return None;
                }
                let name = template
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .unwrap_or(uri_template);
                Some(McpResourceTemplateInfo {
                    server: server.to_owned(),
                    uri_template: uri_template.to_owned(),
                    name: name.to_owned(),
                    description: template
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    mime_type: template
                        .get("mimeType")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                })
            })
            .collect())
    }

    pub fn list_prompts(&self, server: &str) -> Result<Vec<McpPromptInfo>, McpError> {
        let result = self.request("prompts/list", json!({}))?;
        let prompts = result
            .get("prompts")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                McpError::Protocol("prompts/list returned no prompts array".to_owned())
            })?;
        Ok(prompts
            .iter()
            .filter_map(|prompt| {
                let name = prompt.get("name")?.as_str()?.trim();
                if name.is_empty() {
                    return None;
                }
                let arguments = prompt
                    .get("arguments")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|argument| {
                        let name = argument.get("name")?.as_str()?.trim();
                        if name.is_empty() {
                            return None;
                        }
                        Some(McpPromptArgumentInfo {
                            name: name.to_owned(),
                            description: argument
                                .get("description")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                            required: argument
                                .get("required")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                        })
                    })
                    .collect();
                Some(McpPromptInfo {
                    server: server.to_owned(),
                    name: name.to_owned(),
                    description: prompt
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    arguments,
                })
            })
            .collect())
    }

    pub fn read_resource(
        &self,
        server: &str,
        uri: &str,
    ) -> Result<McpResourceReadResult, McpError> {
        let uri = uri.trim();
        if uri.is_empty() {
            return Err(McpError::Protocol(
                "resource uri must not be empty".to_owned(),
            ));
        }
        let result = self.request("resources/read", json!({"uri": uri}))?;
        let entries = result
            .get("contents")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                McpError::Protocol("resources/read returned no contents array".to_owned())
            })?;
        let mut contents = Vec::with_capacity(entries.len());
        for entry in entries {
            let mut truncated = false;
            let text = entry
                .get("text")
                .and_then(Value::as_str)
                .map(|text| capped_value(text, RESOURCE_TEXT_LIMIT, &mut truncated));
            let blob = entry
                .get("blob")
                .and_then(Value::as_str)
                .map(|blob| capped_value(blob, RESOURCE_BLOB_LIMIT, &mut truncated));
            contents.push(McpResourceContentInfo {
                uri: entry
                    .get("uri")
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or(uri)
                    .to_owned(),
                mime_type: entry
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                text,
                blob,
                truncated,
            });
        }
        Ok(McpResourceReadResult {
            server: server.to_owned(),
            uri: uri.to_owned(),
            contents,
        })
    }

    pub fn get_prompt(
        &self,
        server: &str,
        name: &str,
        arguments: &BTreeMap<String, String>,
    ) -> Result<McpPromptGetResult, McpError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(McpError::Protocol(
                "prompt name must not be empty".to_owned(),
            ));
        }
        let result = self.request("prompts/get", json!({"name": name, "arguments": arguments}))?;
        let entries = result
            .get("messages")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                McpError::Protocol("prompts/get returned no messages array".to_owned())
            })?;
        let mut messages = Vec::new();
        for message in entries {
            let text = prompt_content_text(message.get("content").unwrap_or(&Value::Null));
            if text.is_empty() {
                continue;
            }
            let mut truncated = false;
            messages.push(McpPromptMessage {
                role: message
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("user")
                    .to_owned(),
                text: capped_value(&text, RESOURCE_TEXT_LIMIT, &mut truncated),
            });
        }
        Ok(McpPromptGetResult {
            server: server.to_owned(),
            name: name.to_owned(),
            description: result
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .filter(|description| !description.is_empty()),
            messages,
        })
    }

    pub fn call_tool(
        &self,
        name: &str,
        arguments: &Value,
        timeout: Duration,
    ) -> Result<Value, McpError> {
        self.call_tool_with_input(name, arguments, timeout, None, "", "")
    }

    pub fn call_tool_with_input(
        &self,
        name: &str,
        arguments: &Value,
        timeout: Duration,
        input: Option<&dyn UserInputGate>,
        turn_id: &str,
        call_id: &str,
    ) -> Result<Value, McpError> {
        self.request_with_timeout(
            "tools/call",
            json!({"name": name, "arguments": arguments}),
            timeout,
            input.map(|gate| McpInput {
                gate,
                turn_id,
                call_id,
            }),
        )
    }

    fn notify(&self, method: &str, params: Value) -> Result<(), McpError> {
        let message = json!({"jsonrpc": "2.0", "method": method, "params": params});
        match &self.transport {
            ClientTransport::Stdio { transport, .. } => {
                let mut stdin = transport
                    .stdin
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                writeln!(stdin, "{message}")?;
                stdin.flush()?;
                Ok(())
            }
            ClientTransport::Http(http) => {
                let mut state = http.state.lock().unwrap_or_else(|error| error.into_inner());
                http_send(http, &mut state, &message, self.timeout, method).map(|_| ())
            }
        }
    }

    fn request(&self, method: &str, params: Value) -> Result<Value, McpError> {
        self.request_with_timeout(method, params, self.timeout, None)
    }

    fn request_with_timeout(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        input: Option<McpInput<'_>>,
    ) -> Result<Value, McpError> {
        match &self.transport {
            ClientTransport::Stdio { transport, .. } => {
                request_stdio(transport, method, params, timeout, input)
            }
            ClientTransport::Http(http) => {
                let mut state = http.state.lock().unwrap_or_else(|error| error.into_inner());
                let id = state.next_id;
                state.next_id += 1;
                let message = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "method": method,
                    "params": params
                });
                request_http(http, &mut state, &message, id, timeout, input, method)
            }
        }
    }
}

fn request_stdio(
    transport: &StdioTransport,
    method: &str,
    params: Value,
    timeout: Duration,
    input: Option<McpInput<'_>>,
) -> Result<Value, McpError> {
    let _guard = transport
        .request_lock
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let id = transport.next_id.fetch_add(1, Ordering::SeqCst);
    let (sender, receiver) = mpsc::channel();
    *transport
        .active
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some((id, sender));

    let result = (|| {
        {
            let mut stdin = transport
                .stdin
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            writeln!(
                stdin,
                "{}",
                json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
            )?;
            stdin.flush()?;
        }
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(McpError::Timeout(method.to_owned()));
            }
            let message = match receiver.recv_timeout(remaining) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    return Err(McpError::Timeout(method.to_owned()));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(McpError::Protocol("mcp server closed stdout".to_owned()));
                }
            };
            if let Some(server_method) = message.get("method").and_then(Value::as_str) {
                let response = server_request_response(
                    server_method,
                    message.get("params").unwrap_or(&Value::Null),
                    message.get("id").cloned().unwrap_or(Value::Null),
                    input,
                );
                let mut stdin = transport
                    .stdin
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                writeln!(stdin, "{response}")?;
                stdin.flush()?;
                continue;
            }
            if message.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(McpError::Server(error.to_string()));
            }
            return Ok(message.get("result").cloned().unwrap_or(Value::Null));
        }
    })();
    *transport
        .active
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = None;
    result
}

impl HttpTransport {
    fn new(config: &McpServerConfig) -> Result<Self, McpError> {
        let url = config
            .url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .ok_or_else(|| McpError::Protocol("HTTP MCP server requires a url".to_owned()))?;
        let lower = url.to_ascii_lowercase();
        if url.len() > 4096
            || url
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
            || !(lower.starts_with("http://") || lower.starts_with("https://"))
        {
            return Err(McpError::Protocol(
                "HTTP MCP url must be an http:// or https:// URL without whitespace".to_owned(),
            ));
        }
        for (name, value) in &config.headers {
            if !valid_header_name(name) || !valid_header_value(value) {
                return Err(McpError::Protocol(format!(
                    "invalid HTTP header in mcp.toml: {name}"
                )));
            }
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "accept"
                    | "content-type"
                    | "content-length"
                    | "transfer-encoding"
                    | "connection"
                    | "mcp-session-id"
                    | "mcp-protocol-version"
            ) {
                return Err(McpError::Protocol(format!(
                    "reserved MCP HTTP header: {name}"
                )));
            }
        }
        Ok(Self {
            url: url.to_owned(),
            headers: config.headers.clone(),
            state: Mutex::new(HttpState {
                next_id: 1,
                session_id: None,
                protocol_version: None,
            }),
            handler: Arc::new(Mutex::new(None)),
            listener_stop: Mutex::new(None),
        })
    }

    fn start_listener(&self, timeout: Duration) {
        let mut listener = self
            .listener_stop
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if listener.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        *listener = Some(stop.clone());
        drop(listener);
        let (session_id, protocol_version) = {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            (state.session_id.clone(), state.protocol_version.clone())
        };
        let url = self.url.clone();
        let headers = self.headers.clone();
        let handler = self.handler.clone();
        std::thread::spawn(move || {
            http_listen(
                url,
                headers,
                session_id,
                protocol_version,
                timeout,
                handler,
                stop,
            );
        });
    }

    fn stop_listener(&self) {
        if let Some(stop) = self
            .listener_stop
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

fn valid_header_value(value: &str) -> bool {
    value.len() <= 8192
        && value
            .bytes()
            .all(|byte| byte == b'\t' || (byte >= 0x20 && byte != 0x7f))
}

fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(timeout)
        .timeout_connect(timeout)
        .redirects(0)
        .build()
}

fn http_request(
    agent: &ureq::Agent,
    method: &str,
    http: &HttpTransport,
    state: &HttpState,
) -> ureq::Request {
    let mut request = agent.request(method, &http.url);
    for (name, value) in &http.headers {
        request = request.set(name, value);
    }
    if let Some(session_id) = &state.session_id {
        request = request.set("Mcp-Session-Id", session_id);
    }
    if let Some(version) = &state.protocol_version {
        request = request.set("MCP-Protocol-Version", version);
    }
    request
}

fn http_send(
    http: &HttpTransport,
    state: &mut HttpState,
    message: &Value,
    timeout: Duration,
    method: &str,
) -> Result<ureq::Response, McpError> {
    let body = serde_json::to_vec(message)
        .map_err(|error| McpError::Protocol(format!("cannot encode MCP HTTP request: {error}")))?;
    let agent = http_agent(timeout);
    let request = http_request(&agent, "POST", http, state)
        .set("Content-Type", "application/json")
        .set("Accept", "application/json, text/event-stream");
    let response = match request.send_bytes(&body) {
        Ok(response) => response,
        Err(ureq::Error::Status(status, response)) => {
            let detail = response_excerpt(response);
            return Err(McpError::Server(if detail.is_empty() {
                format!("HTTP {status} for {method}")
            } else {
                format!("HTTP {status} for {method}: {detail}")
            }));
        }
        Err(ureq::Error::Transport(error)) => {
            let detail = error.to_string();
            let lower = detail.to_ascii_lowercase();
            return if lower.contains("timed out") || lower.contains("timeout") {
                Err(McpError::Timeout(method.to_owned()))
            } else {
                Err(McpError::Server(format!(
                    "HTTP transport error for {method}: {detail}"
                )))
            };
        }
    };
    if let Some(session_id) = response.header("mcp-session-id") {
        let session_id = session_id.trim();
        if session_id.len() > 1024 || session_id.bytes().any(|byte| byte <= 0x20 || byte == 0x7f) {
            return Err(McpError::Protocol(
                "MCP server returned an invalid Mcp-Session-Id header".to_owned(),
            ));
        }
        if !session_id.is_empty() {
            state.session_id = Some(session_id.to_owned());
        }
    }
    if !(200..300).contains(&response.status()) {
        let status = response.status();
        let detail = response_excerpt(response);
        return Err(McpError::Server(if detail.is_empty() {
            format!("unexpected HTTP {status} for {method}")
        } else {
            format!("unexpected HTTP {status} for {method}: {detail}")
        }));
    }
    Ok(response)
}

fn response_excerpt(response: ureq::Response) -> String {
    let mut bytes = Vec::new();
    let _ = response.into_reader().take(512).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

fn request_http(
    http: &HttpTransport,
    state: &mut HttpState,
    message: &Value,
    request_id: u64,
    timeout: Duration,
    input: Option<McpInput<'_>>,
    method: &str,
) -> Result<Value, McpError> {
    let response = http_send(http, state, message, timeout, method)?;
    let content_type = response.content_type().to_ascii_lowercase();
    match content_type.as_str() {
        "application/json" => {
            let bytes = read_http_body(response, HTTP_RESPONSE_LIMIT)?;
            let payload = serde_json::from_slice::<Value>(&bytes).map_err(|error| {
                McpError::Protocol(format!("invalid MCP JSON response: {error}"))
            })?;
            let mut result = None;
            process_http_payload(
                &payload,
                request_id,
                http,
                state,
                timeout,
                input,
                &mut result,
            )?;
            result.ok_or_else(|| {
                McpError::Protocol(format!("MCP response for {method} did not contain result"))
            })
        }
        "text/event-stream" => {
            read_http_sse(response, request_id, http, state, timeout, input, method)
        }
        other => Err(McpError::Protocol(format!(
            "unsupported MCP HTTP content type: {other}"
        ))),
    }
}

fn read_http_body(response: ureq::Response, limit: usize) -> Result<Vec<u8>, McpError> {
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(McpError::Protocol(
            "MCP HTTP response exceeded the size limit".to_owned(),
        ));
    }
    Ok(bytes)
}

fn read_http_sse(
    response: ureq::Response,
    request_id: u64,
    http: &HttpTransport,
    state: &mut HttpState,
    timeout: Duration,
    input: Option<McpInput<'_>>,
    method: &str,
) -> Result<Value, McpError> {
    let mut reader = BufReader::new(response.into_reader().take(HTTP_RESPONSE_LIMIT as u64 + 1));
    let mut data = String::new();
    let mut result = None;
    let mut total = 0usize;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            if !data.is_empty() {
                dispatch_sse_event(&data, request_id, http, state, timeout, input, &mut result)?;
            }
            break;
        }
        total = total.saturating_add(read);
        if total > HTTP_RESPONSE_LIMIT {
            return Err(McpError::Protocol(
                "MCP SSE response exceeded the size limit".to_owned(),
            ));
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            if !data.is_empty() {
                dispatch_sse_event(&data, request_id, http, state, timeout, input, &mut result)?;
                data.clear();
                if result.is_some() {
                    break;
                }
            }
            continue;
        }
        if line.starts_with(':') {
            continue;
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        if field == "data" {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value.strip_prefix(' ').unwrap_or(value));
        }
    }
    result.ok_or_else(|| {
        McpError::Protocol(format!(
            "MCP SSE response for {method} did not contain result"
        ))
    })
}

fn dispatch_sse_event(
    data: &str,
    request_id: u64,
    http: &HttpTransport,
    state: &mut HttpState,
    timeout: Duration,
    input: Option<McpInput<'_>>,
    result: &mut Option<Value>,
) -> Result<(), McpError> {
    if data.trim().is_empty() {
        return Ok(());
    }
    let payload = serde_json::from_str::<Value>(data)
        .map_err(|error| McpError::Protocol(format!("invalid MCP SSE payload: {error}")))?;
    process_http_payload(&payload, request_id, http, state, timeout, input, result)
}

fn process_http_payload(
    payload: &Value,
    request_id: u64,
    http: &HttpTransport,
    state: &mut HttpState,
    timeout: Duration,
    input: Option<McpInput<'_>>,
    result: &mut Option<Value>,
) -> Result<(), McpError> {
    match payload {
        Value::Array(items) => {
            for item in items {
                process_http_payload(item, request_id, http, state, timeout, input, result)?;
                if result.is_some() {
                    break;
                }
            }
        }
        Value::Object(object) => {
            if let Some(server_method) = object.get("method").and_then(Value::as_str) {
                if let Some(server_id) = object.get("id") {
                    let response = server_request_response(
                        server_method,
                        object.get("params").unwrap_or(&Value::Null),
                        server_id.clone(),
                        input,
                    );
                    let _ = http_send(http, state, &response, timeout, server_method)?;
                } else {
                    notify_handler(
                        &http.handler,
                        server_method,
                        object.get("params").unwrap_or(&Value::Null),
                    );
                }
                return Ok(());
            }
            if object.get("id").and_then(Value::as_u64) != Some(request_id) {
                return Ok(());
            }
            if let Some(error) = object.get("error") {
                return Err(McpError::Server(error.to_string()));
            }
            *result = Some(object.get("result").cloned().unwrap_or(Value::Null));
        }
        _ => {}
    }
    Ok(())
}

fn http_listen(
    url: String,
    headers: BTreeMap<String, String>,
    session_id: Option<String>,
    protocol_version: Option<String>,
    timeout: Duration,
    handler: NotificationCell,
    stop: Arc<AtomicBool>,
) {
    let read_timeout = timeout.clamp(Duration::from_secs(1), Duration::from_secs(15));
    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(read_timeout.min(Duration::from_secs(3)))
            .timeout_read(read_timeout)
            .timeout_write(read_timeout)
            .redirects(0)
            .build();
        let mut request = agent.get(&url).set("Accept", "text/event-stream");
        for (name, value) in &headers {
            request = request.set(name, value);
        }
        if let Some(session_id) = &session_id {
            request = request.set("Mcp-Session-Id", session_id);
        }
        if let Some(version) = &protocol_version {
            request = request.set("MCP-Protocol-Version", version);
        }
        match request.call() {
            Ok(response) => {
                let content_type = response
                    .header("content-type")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if !content_type.contains("text/event-stream") {
                    return;
                }
                read_notification_sse(response, &handler, &stop);
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(ureq::Error::Status(_, _)) => return,
            Err(ureq::Error::Transport(_)) => {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

fn read_notification_sse(response: ureq::Response, handler: &NotificationCell, stop: &AtomicBool) {
    let mut reader = BufReader::new(response.into_reader());
    let mut data = String::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            if !data.is_empty() {
                dispatch_notification_data(&data, handler);
                data.clear();
            }
            continue;
        }
        if line.starts_with(':') {
            continue;
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        if field != "data" {
            continue;
        }
        let value = value.strip_prefix(' ').unwrap_or(value);
        if data.len().saturating_add(value.len()) > HTTP_RESPONSE_LIMIT {
            break;
        }
        if !data.is_empty() {
            data.push('\n');
        }
        data.push_str(value);
    }
    if !data.is_empty() {
        dispatch_notification_data(&data, handler);
    }
}

fn dispatch_notification_data(data: &str, handler: &NotificationCell) {
    let Ok(value) = serde_json::from_str::<Value>(data) else {
        return;
    };
    dispatch_notification_value(&value, handler);
}

fn dispatch_notification_value(value: &Value, handler: &NotificationCell) {
    match value {
        Value::Array(items) => {
            for item in items {
                dispatch_notification_value(item, handler);
            }
        }
        Value::Object(object) => {
            let Some(method) = object.get("method").and_then(Value::as_str) else {
                return;
            };
            if object.get("id").is_some() {
                return;
            }
            notify_handler(
                handler,
                method,
                object.get("params").unwrap_or(&Value::Null),
            );
        }
        _ => {}
    }
}

#[derive(Clone, Copy)]
struct McpInput<'a> {
    gate: &'a dyn UserInputGate,
    turn_id: &'a str,
    call_id: &'a str,
}

#[derive(Clone)]
enum ElicitationFieldKind {
    String,
    Choice(Vec<String>),
    Boolean,
    Multiple(Vec<String>),
}

struct ElicitationField {
    id: String,
    kind: ElicitationFieldKind,
    required: bool,
}

struct ElicitationPlan {
    title: String,
    questions: Vec<UserQuestion>,
    fields: Vec<ElicitationField>,
}

fn server_request_response(
    method: &str,
    params: &Value,
    id: Value,
    input: Option<McpInput<'_>>,
) -> Value {
    match method {
        "elicitation/create" => {
            let result = elicit(params, input, &id).unwrap_or_else(|| json!({"action": "decline"}));
            json!({"jsonrpc": "2.0", "id": id, "result": result})
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": -32601, "message": format!("unsupported MCP request: {method}")}
        }),
    }
}

fn elicit(params: &Value, input: Option<McpInput<'_>>, request_key: &Value) -> Option<Value> {
    let plan = map_elicitation(params)?;
    let input = input?;
    let response = input.gate.request(UserInputRequest {
        request_id: format!("{}:{}:mcp:{}", input.turn_id, input.call_id, request_key),
        turn_id: input.turn_id.to_owned(),
        call_id: input.call_id.to_owned(),
        source: "mcp".to_owned(),
        title: plan.title,
        questions: plan.questions,
    });
    if response.action != UserInputAction::Submit {
        return Some(json!({"action": "cancel"}));
    }
    let mut content = serde_json::Map::new();
    for field in &plan.fields {
        let answer = response.answers.get(&field.id);
        match elicitation_answer(field, answer) {
            Some(value) => {
                content.insert(field.id.clone(), value);
            }
            None if field.required => return Some(json!({"action": "decline"})),
            None => {}
        }
    }
    Some(json!({"action": "accept", "content": Value::Object(content)}))
}

fn map_elicitation(params: &Value) -> Option<ElicitationPlan> {
    let schema = params.get("requestedSchema")?.as_object()?;
    if schema
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("object")
        != "object"
    {
        return None;
    }
    let properties = schema.get("properties")?.as_object()?;
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if required.iter().any(|name| !properties.contains_key(*name)) {
        return None;
    }
    let title = params
        .get("message")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|message| !message.is_empty())
        .unwrap_or("MCP server requests input")
        .to_owned();
    let mut questions = Vec::new();
    let mut fields = Vec::new();
    for (id, property) in properties {
        let required = required.iter().any(|name| name == id);
        let Some(kind) = elicitation_kind(property) else {
            if required {
                return None;
            }
            continue;
        };
        let header = property
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(id);
        let question = property
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(header);
        let options = match &kind {
            ElicitationFieldKind::String => Vec::new(),
            ElicitationFieldKind::Boolean => ["Yes", "No"]
                .into_iter()
                .map(|label| QuestionOption {
                    label: label.to_owned(),
                    description: String::new(),
                })
                .collect(),
            ElicitationFieldKind::Choice(values) | ElicitationFieldKind::Multiple(values) => values
                .iter()
                .map(|label| QuestionOption {
                    label: label.clone(),
                    description: String::new(),
                })
                .collect(),
        };
        questions.push(UserQuestion {
            id: id.clone(),
            header: header.to_owned(),
            question: question.to_owned(),
            options,
            multiple: matches!(kind, ElicitationFieldKind::Multiple(_)),
            allow_other: match &kind {
                ElicitationFieldKind::String => true,
                ElicitationFieldKind::Multiple(values) => values.is_empty(),
                _ => false,
            },
        });
        fields.push(ElicitationField {
            id: id.clone(),
            kind,
            required,
        });
    }
    (!questions.is_empty()).then_some(ElicitationPlan {
        title,
        questions,
        fields,
    })
}

fn elicitation_kind(property: &Value) -> Option<ElicitationFieldKind> {
    match property.get("type").and_then(Value::as_str)? {
        "string" => {
            let Some(values) = property.get("enum") else {
                return Some(ElicitationFieldKind::String);
            };
            Some(ElicitationFieldKind::Choice(string_list(values)?))
        }
        "boolean" => Some(ElicitationFieldKind::Boolean),
        "array" => {
            let items = property.get("items")?;
            if items.get("type").and_then(Value::as_str) != Some("string") {
                return None;
            }
            let values = match items.get("enum") {
                Some(enum_values) => string_list(enum_values)?,
                None => Vec::new(),
            };
            Some(ElicitationFieldKind::Multiple(values))
        }
        _ => None,
    }
}

fn string_list(value: &Value) -> Option<Vec<String>> {
    let values = value.as_array()?;
    if values.is_empty() {
        return None;
    }
    values
        .iter()
        .map(|value| value.as_str().map(str::to_owned))
        .collect()
}

fn elicitation_answer(field: &ElicitationField, answer: Option<&UserInputAnswer>) -> Option<Value> {
    match &field.kind {
        ElicitationFieldKind::String => match answer? {
            UserInputAnswer::Text(value) => Some(Value::String(value.clone())),
            UserInputAnswer::Selected(values) => values.first().cloned().map(Value::String),
            UserInputAnswer::Boolean(_) => None,
        },
        ElicitationFieldKind::Choice(options) => {
            let value = match answer? {
                UserInputAnswer::Text(value) => value.as_str(),
                UserInputAnswer::Selected(values) => values.first()?.as_str(),
                UserInputAnswer::Boolean(_) => return None,
            };
            options
                .iter()
                .any(|option| option == value)
                .then(|| Value::String(value.to_owned()))
        }
        ElicitationFieldKind::Boolean => {
            let value = match answer? {
                UserInputAnswer::Boolean(value) => *value,
                UserInputAnswer::Selected(values) => boolean_value(values.first()?)?,
                UserInputAnswer::Text(value) => boolean_value(value)?,
            };
            Some(Value::Bool(value))
        }
        ElicitationFieldKind::Multiple(options) => {
            let values = match answer? {
                UserInputAnswer::Selected(values) => values,
                UserInputAnswer::Text(value) => {
                    let values: Vec<String> = value
                        .split(',')
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_owned)
                        .collect();
                    if options.is_empty() || options.iter().all(|option| values.contains(option)) {
                        return Some(Value::Array(
                            values.into_iter().map(Value::String).collect(),
                        ));
                    }
                    return None;
                }
                UserInputAnswer::Boolean(_) => return None,
            };
            if options.is_empty() {
                return Some(Value::Array(
                    values.iter().cloned().map(Value::String).collect(),
                ));
            }
            options
                .iter()
                .all(|option| values.contains(option))
                .then(|| Value::Array(values.iter().cloned().map(Value::String).collect()))
        }
    }
}

fn boolean_value(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "y" | "1" => Some(true),
        "false" | "no" | "n" | "0" => Some(false),
        _ => None,
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        match &self.transport {
            ClientTransport::Stdio { child, .. } => {
                if let Some(mut child) = child
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .take()
                {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
            ClientTransport::Http(http) => {
                http.stop_listener();
                let state = http.state.lock().unwrap_or_else(|error| error.into_inner());
                if state.session_id.is_some() {
                    let timeout = self
                        .timeout
                        .min(Duration::from_millis(250))
                        .max(Duration::from_millis(50));
                    let agent = http_agent(timeout);
                    let _ = http_request(&agent, "DELETE", http, &state).call();
                }
            }
        }
    }
}

fn sandbox_error(error: SandboxError) -> McpError {
    match error {
        SandboxError::Io(error) => McpError::Io(error),
        other => McpError::Sandbox(other.to_string()),
    }
}

#[derive(Debug, Clone)]
pub struct McpContextResource {
    pub server: String,
    pub uri: String,
    pub text: String,
    pub truncated: bool,
}

#[derive(Clone)]
pub struct McpRuntime {
    pub workspace: PathBuf,
    pub tools: Arc<ToolRegistry>,
    pub clients: BTreeMap<String, Arc<McpClient>>,
    pub inspect: McpInspectResult,
    pub context_resources: Vec<McpContextResource>,
    pub context_bindings: BTreeMap<String, Vec<String>>,
    pub tool_names: BTreeMap<String, Vec<String>>,
    pending_refresh: Arc<Mutex<BTreeSet<String>>>,
    pending_resource_updates: Arc<Mutex<BTreeMap<String, BTreeSet<String>>>>,
}

impl Default for McpRuntime {
    fn default() -> Self {
        Self {
            workspace: PathBuf::new(),
            tools: Arc::new(ToolRegistry::empty()),
            clients: BTreeMap::new(),
            inspect: McpInspectResult::default(),
            context_resources: Vec::new(),
            context_bindings: BTreeMap::new(),
            tool_names: BTreeMap::new(),
            pending_refresh: Arc::new(Mutex::new(BTreeSet::new())),
            pending_resource_updates: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }
}

impl McpRuntime {
    pub fn take_pending_refresh(&self) -> Vec<String> {
        let mut pending = self
            .pending_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        std::mem::take(&mut *pending).into_iter().collect()
    }

    pub fn take_pending_resource_updates(&self) -> BTreeMap<String, BTreeSet<String>> {
        let mut pending = self
            .pending_resource_updates
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        std::mem::take(&mut *pending)
    }

    pub fn reload_context_resources(&mut self) {
        let previous = self.context_resources.clone();
        let mut resources = Vec::new();
        let mut used = 0usize;
        for (server, uris) in &self.context_bindings {
            let Some(client) = self.clients.get(server) else {
                continue;
            };
            for uri in uris {
                let limit = MCP_CONTEXT_LIMIT.saturating_sub(used);
                if limit == 0 {
                    break;
                }
                let entries = match read_context_resource(client, server, uri, limit) {
                    Ok(entries) => entries,
                    Err(_) => previous
                        .iter()
                        .filter(|resource| resource.server == *server && resource.uri == *uri)
                        .cloned()
                        .collect(),
                };
                for entry in entries {
                    let remaining = MCP_CONTEXT_LIMIT.saturating_sub(used);
                    if remaining == 0 {
                        break;
                    }
                    let mut truncated = entry.truncated;
                    let text = capped_value(&entry.text, remaining, &mut truncated);
                    used += text.len();
                    resources.push(McpContextResource {
                        server: entry.server,
                        uri: entry.uri,
                        text,
                        truncated,
                    });
                }
            }
        }
        self.context_resources = resources;
    }
}

fn read_context_resource(
    client: &McpClient,
    server: &str,
    uri: &str,
    limit: usize,
) -> Result<Vec<McpContextResource>, McpError> {
    let result = client.read_resource(server, uri)?;
    let mut resources = Vec::new();
    let mut used = 0usize;
    for content in result.contents {
        let Some(text) = content.text else {
            continue;
        };
        if text.trim().is_empty() {
            continue;
        }
        let remaining = limit.saturating_sub(used);
        if remaining == 0 {
            break;
        }
        let mut truncated = content.truncated;
        let text = capped_value(&text, remaining, &mut truncated);
        used += text.len();
        resources.push(McpContextResource {
            server: server.to_owned(),
            uri: content.uri,
            text,
            truncated,
        });
    }
    Ok(resources)
}

fn mcp_event_kind(method: &str) -> Option<McpEventKind> {
    match method {
        "notifications/resources/updated" => Some(McpEventKind::ResourceUpdated),
        "notifications/resources/list_changed" => Some(McpEventKind::ResourcesListChanged),
        "notifications/tools/list_changed" => Some(McpEventKind::ToolsListChanged),
        "notifications/prompts/list_changed" => Some(McpEventKind::PromptsListChanged),
        _ => None,
    }
}

pub fn load_runtime(
    home: &Path,
    tools: Arc<ToolRegistry>,
    timeout: Duration,
    sandbox: &SandboxManager,
    workspace: &Path,
    emitter: &Emitter,
) -> McpRuntime {
    let workspace = dunce::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    let policy = SandboxPolicy::workspace(&workspace);
    let mut runtime = McpRuntime {
        workspace,
        tools: tools.clone(),
        ..McpRuntime::default()
    };
    let config = match load_config(home) {
        Ok(config) => config,
        Err(error) => {
            eprintln!(
                "mcp: cannot read {}: {error}",
                home.join(CONFIG_FILE).display()
            );
            return runtime;
        }
    };
    let mut context_bytes = 0usize;
    for (name, server) in &config.servers {
        if !server.enabled {
            runtime.inspect.servers.push(McpServerInfo {
                name: name.clone(),
                enabled: false,
                connected: false,
                error: None,
                capabilities: Vec::new(),
                tool_count: 0,
                resource_count: 0,
                template_count: 0,
                prompt_count: 0,
            });
            continue;
        }
        let client = match McpClient::connect(server, timeout, sandbox, &policy) {
            Ok(client) => Arc::new(client),
            Err(error) => {
                let message = error.to_string();
                eprintln!("mcp: server {name} unavailable: {message}");
                runtime.inspect.servers.push(McpServerInfo {
                    name: name.clone(),
                    enabled: true,
                    connected: false,
                    error: Some(message),
                    capabilities: Vec::new(),
                    tool_count: 0,
                    resource_count: 0,
                    template_count: 0,
                    prompt_count: 0,
                });
                continue;
            }
        };
        let server_name = name.clone();
        let event_emitter = emitter.clone();
        let pending_refresh = runtime.pending_refresh.clone();
        let pending_resource_updates = runtime.pending_resource_updates.clone();
        client.set_notification_handler(move |method, params| {
            let Some(kind) = mcp_event_kind(method) else {
                return;
            };
            let uri = params
                .get("uri")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|uri| !uri.is_empty())
                .map(str::to_owned);
            match kind {
                McpEventKind::ResourceUpdated => {
                    if let Some(uri) = &uri {
                        pending_resource_updates
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .entry(server_name.clone())
                            .or_default()
                            .insert(uri.clone());
                    }
                }
                _ => {
                    pending_refresh
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .insert(server_name.clone());
                }
            }
            let _ = event_emitter.send(&McpEventNotification::new(McpEventParams {
                server: server_name.clone(),
                kind,
                uri,
            }));
        });
        let capabilities = client.capabilities();
        let mut errors = Vec::new();
        let mut tool_count = 0usize;
        let mut registered_tool_names = Vec::new();
        if capabilities.is_empty() || capabilities.iter().any(|capability| capability == "tools") {
            match client.list_tools() {
                Ok(specs) => {
                    tool_count = specs.len();
                    for spec in specs {
                        let name_tool = tool_name(name, &spec.name);
                        registered_tool_names.push(name_tool.clone());
                        let description = spec.description.clone();
                        tools.register(Arc::new(McpTool::new(name, spec, client.clone())));
                        runtime.inspect.tools.push(McpToolInfo {
                            name: name_tool,
                            description,
                            source: "mcp".to_owned(),
                        });
                    }
                }
                Err(error) => errors.push(format!("tools/list failed: {error}")),
            }
        }
        runtime
            .tool_names
            .insert(name.clone(), registered_tool_names);

        let mut resource_count = 0usize;
        let mut template_count = 0usize;
        let mut prompt_count = 0usize;
        if capabilities
            .iter()
            .any(|capability| capability == "resources")
        {
            match client.list_resources(name) {
                Ok(resources) => {
                    resource_count = resources.len();
                    runtime.inspect.resources.extend(resources);
                }
                Err(error) => errors.push(format!("resources/list failed: {error}")),
            }
            match client.list_resource_templates(name) {
                Ok(templates) => {
                    template_count = templates.len();
                    runtime.inspect.templates.extend(templates);
                }
                Err(error) => errors.push(format!("resources/templates/list failed: {error}")),
            }
        }
        if capabilities
            .iter()
            .any(|capability| capability == "prompts")
        {
            match client.list_prompts(name) {
                Ok(prompts) => {
                    prompt_count = prompts.len();
                    runtime.inspect.prompts.extend(prompts);
                }
                Err(error) => errors.push(format!("prompts/list failed: {error}")),
            }
        }

        let context_uris = server
            .context_resources
            .iter()
            .map(|uri| uri.trim())
            .filter(|uri| !uri.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if !context_uris.is_empty() {
            runtime
                .context_bindings
                .insert(name.clone(), context_uris.clone());
        }
        let mut subscribed = BTreeSet::new();
        for uri in &context_uris {
            if context_bytes >= MCP_CONTEXT_LIMIT {
                break;
            }
            let remaining = MCP_CONTEXT_LIMIT.saturating_sub(context_bytes);
            match read_context_resource(&client, name, uri, remaining) {
                Ok(entries) => {
                    for entry in entries {
                        context_bytes += entry.text.len();
                        runtime.context_resources.push(entry);
                    }
                    if client.supports_resource_subscribe() && subscribed.insert(uri.clone()) {
                        match client.subscribe_resource(uri) {
                            Ok(()) => {
                                runtime
                                    .inspect
                                    .subscriptions
                                    .push(McpResourceSubscriptionInfo {
                                        server: name.clone(),
                                        uri: uri.to_owned(),
                                    })
                            }
                            Err(error) => {
                                errors.push(format!("resources/subscribe {uri} failed: {error}"))
                            }
                        }
                    }
                }
                Err(error) => errors.push(format!("resources/read {uri} failed: {error}")),
            }
        }

        runtime.inspect.servers.push(McpServerInfo {
            name: name.clone(),
            enabled: true,
            connected: true,
            error: (!errors.is_empty()).then(|| errors.join("; ")),
            capabilities,
            tool_count,
            resource_count,
            template_count,
            prompt_count,
        });
        runtime.clients.insert(name.clone(), client);
    }
    runtime
}

#[derive(Debug, Clone)]
pub struct McpToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

pub struct McpTool {
    name: String,
    description: String,
    parameters: Value,
    server: String,
    tool: String,
    client: Arc<McpClient>,
}

impl McpTool {
    pub fn new(server: &str, spec: McpToolSpec, client: Arc<McpClient>) -> Self {
        Self {
            name: tool_name(server, &spec.name),
            description: spec.description,
            parameters: spec.parameters,
            server: server.to_owned(),
            tool: spec.name,
            client,
        }
    }
}

impl Tool for McpTool {
    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn parameters(&self) -> Value {
        self.parameters.clone()
    }

    fn policy_request(&self, _args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Plugin,
            resource: format!("mcp:{}:{}", self.server, self.tool),
        })
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let result = self
            .client
            .call_tool_with_input(
                &self.tool,
                args,
                context.timeout,
                context.input,
                context.turn_id,
                context.call_id,
            )
            .map_err(|error| ToolError::Execution(error.to_string()))?;
        let text = content_text(&result);
        let output = if text.is_empty() {
            serde_json::to_string(&result)
                .map_err(|error| ToolError::Execution(error.to_string()))?
        } else {
            text
        };
        if result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return Err(ToolError::Execution(output));
        }
        Ok(ToolOutcome::ok(
            format!("called mcp tool {}", self.tool),
            output,
        ))
    }

    fn source(&self) -> ToolSource {
        ToolSource::Mcp
    }

    fn defer_loading(&self) -> bool {
        true
    }

    fn max_result_chars(&self) -> usize {
        30_000
    }
}

fn content_text(result: &Value) -> String {
    result
        .get("content")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn capped_value(value: &str, limit: usize, truncated: &mut bool) -> String {
    if value.len() <= limit {
        return value.to_owned();
    }
    *truncated = true;
    let mut end = limit.min(value.len());
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_owned()
}

fn prompt_content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(prompt_content_text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(object) => {
            if let Some(text) = object.get("text").and_then(Value::as_str) {
                return text.to_owned();
            }
            if let Some(resource) = object.get("resource") {
                if let Some(text) = resource.get("text").and_then(Value::as_str) {
                    return text.to_owned();
                }
                if let Some(uri) = resource.get("uri").and_then(Value::as_str) {
                    return uri.to_owned();
                }
            }
            if let Some(content) = object.get("content") {
                return prompt_content_text(content);
            }
            if let Some(uri) = object.get("uri").and_then(Value::as_str) {
                return object
                    .get("name")
                    .and_then(Value::as_str)
                    .map_or_else(|| uri.to_owned(), |name| format!("{name} ({uri})"));
            }
            object
                .get("type")
                .and_then(Value::as_str)
                .map_or_else(String::new, |kind| format!("[{kind} content]"))
        }
        _ => String::new(),
    }
}

pub fn tool_name(server: &str, tool: &str) -> String {
    format!("mcp__{}__{}", sanitize(server), sanitize(tool))
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn fake_server_binary() -> std::path::PathBuf {
    if let Some(path) = option_env!("CARGO_BIN_EXE_fake_mcp_server") {
        return std::path::PathBuf::from(path);
    }
    let exe = std::env::current_exe().expect("test executable path");
    let name = if cfg!(windows) {
        "fake_mcp_server.exe"
    } else {
        "fake_mcp_server"
    };
    for ancestor in exe.ancestors() {
        if matches!(
            ancestor.file_name().and_then(|name| name.to_str()),
            Some("debug" | "release")
        ) {
            let candidate = ancestor.join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    panic!("could not find {name}; run `cargo build -p kl-core --bins` first");
}

#[cfg(test)]
mod tests;
