use super::*;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

fn fake_server_config() -> McpServerConfig {
    McpServerConfig {
        command: fake_server_binary().to_string_lossy().into_owned(),
        args: Vec::new(),
        transport: None,
        url: None,
        headers: BTreeMap::new(),
        enabled: true,
        context_resources: Vec::new(),
    }
}

fn http_server_config(url: String) -> McpServerConfig {
    McpServerConfig {
        command: String::new(),
        args: Vec::new(),
        transport: None,
        url: Some(url),
        headers: BTreeMap::new(),
        enabled: true,
        context_resources: Vec::new(),
    }
}

#[derive(Clone, Debug)]
struct RecordedHttpRequest {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Value,
}

struct HttpTestServer {
    url: String,
    requests: Arc<Mutex<Vec<RecordedHttpRequest>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl HttpTestServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let server_requests = requests.clone();
        let server_stop = stop.clone();
        let handle = std::thread::spawn(move || {
            while !server_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let Some(record) = read_recorded_http_request(&mut stream) else {
                            continue;
                        };
                        let (status, content_type, body) = http_test_response(&record);
                        server_requests.lock().unwrap().push(record);
                        let _ = write_http_response(&mut stream, status, content_type, &body);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://{address}/mcp"),
            requests,
            stop,
            handle: Some(handle),
        }
    }

    fn records(&self) -> Vec<RecordedHttpRequest> {
        self.requests.lock().unwrap().clone()
    }

    fn wait_for_requests(&self, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while self.requests.lock().unwrap().len() < count && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            self.requests.lock().unwrap().len() >= count,
            "expected {count} HTTP requests, got {}",
            self.requests.lock().unwrap().len()
        );
    }
}

impl Drop for HttpTestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn read_recorded_http_request(stream: &mut std::net::TcpStream) -> Option<RecordedHttpRequest> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();
    let mut headers = BTreeMap::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':')?;
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
    }
    let length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if length > 2 * 1024 * 1024 {
        return None;
    }
    let mut bytes = vec![0u8; length];
    reader.read_exact(&mut bytes).ok()?;
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).ok()?
    };
    Some(RecordedHttpRequest {
        method,
        path,
        headers,
        body,
    })
}

fn write_http_response(
    stream: &mut std::net::TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        302 => "Found",
        500 => "Internal Server Error",
        _ => "Response",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nMcp-Session-Id: session-http-1\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

fn http_test_response(record: &RecordedHttpRequest) -> (u16, &'static str, String) {
    if record.path.ends_with("/reject") {
        return (500, "text/plain", "server exploded".to_owned());
    }
    if record.path.ends_with("/redirect") {
        return (302, "text/plain", String::new());
    }
    if record.method == "GET" {
        let notification = json!({
            "jsonrpc": "2.0",
            "method": "notifications/resources/updated",
            "params": {"uri": "kl://http-note"}
        });
        return (
            200,
            "text/event-stream",
            format!("event: message\ndata: {notification}\n\n"),
        );
    }
    if record.method == "DELETE" {
        return (200, "application/json", String::new());
    }
    let Some(id) = record.body.get("id").cloned() else {
        return (202, "application/json", String::new());
    };
    let method = record
        .body
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match method {
        "initialize" => (
            200,
            "application/json",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {"tools": {}, "resources": {}, "prompts": {}}
                }
            })
            .to_string(),
        ),
        "tools/list" => {
            let notification = json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed"
            });
            let response = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {"tools": [{
                    "name": "echo",
                    "description": "Echo text",
                    "inputSchema": {"type": "object"}
                }]}
            });
            (
                200,
                "text/event-stream",
                format!(
                    "event: message\ndata: {notification}\n\n: keepalive\nevent: message\ndata: {response}\n\n"
                ),
            )
        }
        "tools/call" => (
            200,
            "application/json",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {"content": [{"type": "text", "text": "http hello"}]}
            })
            .to_string(),
        ),
        "resources/list" => (
            200,
            "application/json",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {"resources": [{
                    "uri": "kl://http-note",
                    "name": "HTTP note",
                    "description": "Remote note",
                    "mimeType": "text/plain"
                }]}
            })
            .to_string(),
        ),
        "resources/templates/list" => (
            200,
            "application/json",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {"resourceTemplates": [{
                    "uriTemplate": "kl://http-note/{id}",
                    "name": "HTTP note template"
                }]}
            })
            .to_string(),
        ),
        "prompts/list" => (
            200,
            "application/json",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {"prompts": [{"name": "review", "description": "Review"}]}
            })
            .to_string(),
        ),
        "resources/read" => (
            200,
            "application/json",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {"contents": [{"uri": "kl://http-note", "text": "remote body"}]}
            })
            .to_string(),
        ),
        _ => (
            200,
            "application/json",
            json!({"jsonrpc": "2.0", "id": id, "result": {}}).to_string(),
        ),
    }
}

struct LineWriter {
    sender: Sender<String>,
    buffer: Vec<u8>,
}

impl LineWriter {
    fn new(sender: Sender<String>) -> Self {
        Self {
            sender,
            buffer: Vec::new(),
        }
    }
}

impl Write for LineWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buffer.extend_from_slice(bytes);
        while let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            let line = String::from_utf8(line).expect("utf8 request");
            let _ = self.sender.send(line);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn spawn_fake_server() -> (McpClient, JoinHandle<()>) {
    let (request_sender, requests): (Sender<String>, Receiver<String>) = mpsc::channel();
    let (responses, response_receiver): (Sender<String>, Receiver<String>) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        for line in requests {
            let Ok(message) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            let Some(id) = message.get("id").cloned() else {
                continue;
            };
            let result = match message.get("method").and_then(Value::as_str) {
                Some("initialize") => {
                    json!({
                        "protocolVersion": "2024-11-05",
                        "capabilities": {"prompts": {}, "resources": {}, "tools": {}}
                    })
                }
                Some("tools/list") => json!({"tools": [{
                    "name": "echo",
                    "description": "Echo text",
                    "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}
                }]}),
                Some("tools/call") => {
                    if message
                        .pointer("/params/arguments/text")
                        .and_then(Value::as_str)
                        == Some("fail")
                    {
                        json!({"isError": true, "content": [{"type": "text", "text": "boom"}]})
                    } else {
                        json!({"content": [{"type": "text", "text": "hello"}]})
                    }
                }
                Some("resources/list") => json!({"resources": [{
                    "uri": "kl://notes",
                    "name": "Notes",
                    "description": "Project notes",
                    "mimeType": "text/plain"
                }]}),
                Some("resources/templates/list") => json!({"resourceTemplates": [{
                    "uriTemplate": "kl://notes/{id}",
                    "name": "Note",
                    "description": "Open a note",
                    "mimeType": "text/plain"
                }]}),
                Some("resources/read") => {
                    let uri = message
                        .pointer("/params/uri")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if uri == "kl://long" {
                        json!({"contents": [{
                            "uri": uri,
                            "text": "x".repeat(RESOURCE_TEXT_LIMIT + 8)
                        }]})
                    } else if uri == "kl://blob" {
                        json!({"contents": [{
                            "uri": uri,
                            "mimeType": "application/octet-stream",
                            "blob": "AAECAw=="
                        }]})
                    } else {
                        json!({"contents": [{"uri": uri, "text": "Project note body"}]})
                    }
                }
                Some("prompts/list") => json!({"prompts": [{
                    "name": "review",
                    "description": "Review a target",
                    "arguments": [{
                        "name": "target",
                        "description": "File to review",
                        "required": true
                    }]
                }]}),
                Some("prompts/get") => json!({
                    "description": "Review prompt",
                    "messages": [
                        {
                            "role": "user",
                            "content": {"type": "text", "text": "Review main.rs"}
                        },
                        {
                            "role": "assistant",
                            "content": [{"type": "text", "text": "Ready to review"}]
                        }
                    ]
                }),
                _ => json!({}),
            };
            let _ =
                responses.send(json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string());
        }
    });
    let client = McpClient::from_stdio(
        Io {
            stdin: Box::new(LineWriter::new(request_sender)),
            lines: response_receiver,
            next_id: 1,
        },
        Duration::from_secs(2),
    );
    (client, handle)
}

fn spawn_subscribing_server() -> (McpClient, JoinHandle<()>) {
    let (request_sender, requests): (Sender<String>, Receiver<String>) = mpsc::channel();
    let (responses, response_receiver): (Sender<String>, Receiver<String>) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        for line in requests {
            let Ok(message) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            let Some(id) = message.get("id").cloned() else {
                continue;
            };
            let method = message
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let result = match method {
                "initialize" => json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {"resources": {"subscribe": true}}
                }),
                _ => json!({}),
            };
            let response = json!({"jsonrpc": "2.0", "id": id, "result": result});
            if responses.send(response.to_string()).is_err() {
                break;
            }
            if method == "resources/subscribe" {
                let notification = json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/resources/updated",
                    "params": {"uri": "kl://notes"}
                });
                if responses.send(notification.to_string()).is_err() {
                    break;
                }
            }
        }
    });
    let client = McpClient::from_stdio(
        Io {
            stdin: Box::new(LineWriter::new(request_sender)),
            lines: response_receiver,
            next_id: 1,
        },
        Duration::from_secs(2),
    );
    (client, handle)
}

#[test]
fn missing_config_is_empty() {
    let home = tempfile::tempdir().unwrap();
    assert!(load_config(home.path()).unwrap().servers.is_empty());
}

#[test]
fn parses_servers_and_defaults_enabled_to_true() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(CONFIG_FILE),
        r#"
[servers.alpha]
command = "alpha-server"
args = ["--verbose"]

[servers.beta]
command = "beta-server"
enabled = false
"#,
    )
    .unwrap();
    let config = load_config(home.path()).unwrap();
    let alpha = &config.servers["alpha"];
    assert_eq!(alpha.command, "alpha-server");
    assert_eq!(alpha.args, vec!["--verbose"]);
    assert!(alpha.enabled);
    assert!(!config.servers["beta"].enabled);
}

#[test]
fn parses_http_transport_headers_and_infers_url_transport() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(CONFIG_FILE),
        r#"
[servers.remote]
url = "https://mcp.example.test/rpc"
transport = "streamable_http"

[servers.remote.headers]
Authorization = "Bearer test-token"

[servers.inferred]
url = "http://127.0.0.1:9876/mcp"
"#,
    )
    .unwrap();
    let config = load_config(home.path()).unwrap();
    let remote = &config.servers["remote"];
    assert_eq!(remote.transport(), McpTransport::StreamableHttp);
    assert_eq!(remote.url.as_deref(), Some("https://mcp.example.test/rpc"));
    assert_eq!(
        remote.headers.get("Authorization").map(String::as_str),
        Some("Bearer test-token")
    );
    assert!(remote.command.is_empty());
    assert_eq!(
        config.servers["inferred"].transport(),
        McpTransport::StreamableHttp
    );
}

#[test]
fn http_client_uses_streamable_http_session_sse_and_headers() {
    let server = HttpTestServer::start();
    let workspace = tempfile::tempdir().unwrap();
    let policy = SandboxPolicy::workspace(workspace.path());
    let sandbox = SandboxManager::policy_only();
    let mut config = http_server_config(server.url.clone());
    config
        .headers
        .insert("Authorization".to_owned(), "Bearer test".to_owned());

    let client = McpClient::connect(&config, Duration::from_secs(2), &sandbox, &policy).unwrap();
    assert_eq!(client.capabilities(), vec!["prompts", "resources", "tools"]);
    let tools = client.list_tools().unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "echo");
    let called = client
        .call_tool("echo", &json!({"text": "hi"}), Duration::from_secs(2))
        .unwrap();
    assert_eq!(called["content"][0]["text"], "http hello");
    drop(client);
    server.wait_for_requests(5);

    let requests = server.records();
    let initialize = &requests[0];
    assert_eq!(initialize.method, "POST");
    assert_eq!(initialize.body["method"], "initialize");
    assert_eq!(initialize.headers["authorization"], "Bearer test");
    assert!(
        initialize.headers["accept"].contains("application/json")
            && initialize.headers["accept"].contains("text/event-stream")
    );
    assert!(!initialize.headers.contains_key("mcp-session-id"));
    assert!(!initialize.headers.contains_key("mcp-protocol-version"));

    let initialized = &requests[1];
    assert_eq!(initialized.body["method"], "notifications/initialized");
    assert_eq!(initialized.headers["mcp-session-id"], "session-http-1");
    assert_eq!(initialized.headers["mcp-protocol-version"], "2025-03-26");

    let list = &requests[2];
    assert_eq!(list.body["method"], "tools/list");
    assert_eq!(list.headers["authorization"], "Bearer test");
    assert_eq!(list.headers["mcp-session-id"], "session-http-1");
    assert_eq!(list.headers["mcp-protocol-version"], "2025-03-26");
    assert!(requests.iter().any(|request| request.method == "DELETE"));
}

#[test]
fn http_client_streams_subscription_notifications() {
    let server = HttpTestServer::start();
    let workspace = tempfile::tempdir().unwrap();
    let policy = SandboxPolicy::workspace(workspace.path());
    let client = McpClient::connect(
        &http_server_config(server.url.clone()),
        Duration::from_secs(2),
        &SandboxManager::policy_only(),
        &policy,
    )
    .unwrap();
    let (sender, receiver) = mpsc::channel();
    client.set_notification_handler(move |method, params| {
        let _ = sender.send((method.to_owned(), params.clone()));
    });
    client.subscribe_resource("kl://http-note").unwrap();
    let (method, params) = receiver
        .recv_timeout(Duration::from_secs(3))
        .expect("HTTP resource notification");
    assert_eq!(method, "notifications/resources/updated");
    assert_eq!(params["uri"], "kl://http-note");
    drop(client);
    let requests = server.records();
    assert!(requests.iter().any(|request| {
        request.method == "GET"
            && request.headers.get("accept").map(String::as_str) == Some("text/event-stream")
            && request.headers.get("mcp-session-id").map(String::as_str) == Some("session-http-1")
    }));
}

#[test]
fn http_client_rejects_invalid_config_and_http_errors() {
    let mut invalid_url = http_server_config("ftp://example.test/mcp".to_owned());
    assert!(matches!(
        HttpTransport::new(&invalid_url),
        Err(McpError::Protocol(_))
    ));
    invalid_url.url = None;
    assert!(matches!(
        HttpTransport::new(&invalid_url),
        Err(McpError::Protocol(_))
    ));
    let mut reserved_header = http_server_config("http://127.0.0.1:1/mcp".to_owned());
    reserved_header
        .headers
        .insert("Content-Type".to_owned(), "text/plain".to_owned());
    assert!(matches!(
        HttpTransport::new(&reserved_header),
        Err(McpError::Protocol(_))
    ));

    let server = HttpTestServer::start();
    let workspace = tempfile::tempdir().unwrap();
    let policy = SandboxPolicy::workspace(workspace.path());
    let sandbox = SandboxManager::policy_only();
    let rejected = McpClient::connect(
        &http_server_config(format!("{}/reject", server.url)),
        Duration::from_secs(2),
        &sandbox,
        &policy,
    )
    .err()
    .unwrap();
    assert!(matches!(rejected, McpError::Server(message) if message.contains("HTTP 500")));

    let redirect = McpClient::connect(
        &http_server_config(format!("{}/redirect", server.url)),
        Duration::from_secs(2),
        &sandbox,
        &policy,
    )
    .err()
    .unwrap();
    assert!(matches!(redirect, McpError::Server(message) if message.contains("HTTP 302")));
}

#[test]
fn http_client_answers_server_requests_through_post() {
    let server = HttpTestServer::start();
    let transport = HttpTransport::new(&http_server_config(server.url.clone())).unwrap();
    let mut state = transport.state.lock().unwrap();
    let gate = FixedGate {
        response: kl_tools::UserInputResponse {
            action: UserInputAction::Submit,
            answers: BTreeMap::from([("confirm".to_owned(), UserInputAnswer::Boolean(true))]),
        },
    };
    let payload = json!({
        "jsonrpc": "2.0",
        "id": 99,
        "method": "elicitation/create",
        "params": {
            "message": "Confirm",
            "requestedSchema": {
                "type": "object",
                "required": ["confirm"],
                "properties": {"confirm": {"type": "boolean", "title": "Confirm"}}
            }
        }
    });
    let mut result = None;
    process_http_payload(
        &payload,
        1,
        &transport,
        &mut state,
        Duration::from_secs(2),
        Some(McpInput {
            gate: &gate,
            turn_id: "turn-1",
            call_id: "call-1",
        }),
        &mut result,
    )
    .unwrap();
    assert!(result.is_none());
    server.wait_for_requests(1);
    let posted = server.records()[0].body.clone();
    assert_eq!(posted["id"], 99);
    assert_eq!(posted["result"]["action"], "accept");
    assert_eq!(posted["result"]["content"]["confirm"], true);
}

#[test]
fn filters_disabled_servers() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(CONFIG_FILE),
        r#"
[servers.alpha]
command = "alpha-server"

[servers.beta]
command = "beta-server"
enabled = false
"#,
    )
    .unwrap();
    let config = load_config(home.path()).unwrap();
    let enabled: Vec<&str> = config.enabled_servers().map(|(name, _)| name).collect();
    assert_eq!(enabled, vec!["alpha"]);
}

#[test]
fn runtime_loads_servers_resources_prompts_and_context() {
    let home = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let command = fake_server_binary()
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    std::fs::write(
        home.path().join(CONFIG_FILE),
        format!(
            r#"
[servers.alpha]
command = "{command}"
context_resources = ["kl://notes"]

[servers.disabled]
command = "unused-server"
enabled = false

[servers.broken]
command = "kl-definitely-missing-mcp-server"
"#
        ),
    )
    .unwrap();
    let tools = Arc::new(ToolRegistry::empty());
    let runtime = load_runtime(
        home.path(),
        tools.clone(),
        Duration::from_secs(5),
        &SandboxManager::policy_only(),
        workspace.path(),
        &Emitter::new(Box::new(std::io::sink())),
    );

    assert_eq!(runtime.clients.len(), 1);
    assert!(runtime.clients.contains_key("alpha"));
    assert_eq!(runtime.inspect.servers.len(), 3);
    let alpha = runtime
        .inspect
        .servers
        .iter()
        .find(|server| server.name == "alpha")
        .unwrap();
    assert!(alpha.connected);
    assert_eq!(alpha.capabilities, vec!["prompts", "resources", "tools"]);
    assert_eq!(alpha.tool_count, 1);
    assert_eq!(alpha.resource_count, 2);
    assert_eq!(alpha.template_count, 1);
    assert_eq!(alpha.prompt_count, 1);
    assert!(alpha.error.is_none());

    let disabled = runtime
        .inspect
        .servers
        .iter()
        .find(|server| server.name == "disabled")
        .unwrap();
    assert!(!disabled.enabled);
    assert!(!disabled.connected);
    let broken = runtime
        .inspect
        .servers
        .iter()
        .find(|server| server.name == "broken")
        .unwrap();
    assert!(broken.enabled);
    assert!(!broken.connected);
    assert!(broken.error.is_some());

    assert_eq!(runtime.inspect.tools.len(), 1);
    assert_eq!(runtime.inspect.tools[0].name, "mcp__alpha__echo");
    assert_eq!(runtime.inspect.resources.len(), 2);
    assert_eq!(runtime.inspect.templates.len(), 1);
    assert_eq!(runtime.inspect.prompts.len(), 1);
    assert_eq!(
        runtime.inspect.subscriptions,
        vec![McpResourceSubscriptionInfo {
            server: "alpha".to_owned(),
            uri: "kl://notes".to_owned(),
        }]
    );
    assert_eq!(runtime.context_resources.len(), 1);
    assert_eq!(runtime.context_resources[0].server, "alpha");
    assert_eq!(runtime.context_resources[0].uri, "kl://notes");
    assert_eq!(runtime.context_resources[0].text, "Project note body");
    assert!(!runtime.context_resources[0].truncated);
    assert_eq!(tools.names(), vec!["mcp__alpha__echo"]);
}

#[test]
fn runtime_loads_streamable_http_server_from_config() {
    let home = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let server = HttpTestServer::start();
    std::fs::write(
        home.path().join(CONFIG_FILE),
        format!(
            r#"
[servers.remote]
url = "{}"

[servers.remote.headers]
Authorization = "Bearer runtime"
"#,
            server.url
        ),
    )
    .unwrap();
    let tools = Arc::new(ToolRegistry::empty());
    let runtime = load_runtime(
        home.path(),
        tools.clone(),
        Duration::from_secs(2),
        &SandboxManager::policy_only(),
        workspace.path(),
        &Emitter::new(Box::new(std::io::sink())),
    );

    assert_eq!(runtime.clients.len(), 1);
    let remote = runtime
        .inspect
        .servers
        .iter()
        .find(|server| server.name == "remote")
        .unwrap();
    assert!(remote.connected);
    assert_eq!(remote.tool_count, 1);
    assert_eq!(remote.resource_count, 1);
    assert_eq!(remote.template_count, 1);
    assert_eq!(remote.prompt_count, 1);
    assert_eq!(tools.names(), vec!["mcp__remote__echo"]);
    assert_eq!(runtime.inspect.resources[0].uri, "kl://http-note");
}

#[test]
fn normalizes_tool_names() {
    assert_eq!(
        tool_name("rust-analyzer", "find.symbols"),
        "mcp__rust_analyzer__find_symbols"
    );
}

#[test]
fn client_initializes_lists_and_calls_tools() {
    let (client, handle) = spawn_fake_server();
    client.request("initialize", json!({})).unwrap();
    client
        .notify("notifications/initialized", json!({}))
        .unwrap();
    let specs = client.list_tools().unwrap();
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].name, "echo");
    let result = client
        .call_tool("echo", &json!({"text": "hi"}), Duration::from_secs(2))
        .unwrap();
    assert_eq!(result["content"][0]["text"], "hello");
    drop(client);
    handle.join().unwrap();
}

#[test]
fn client_lists_reads_resources_and_gets_prompts() {
    let (client, handle) = spawn_fake_server();
    let resources = client.list_resources("fake-server").unwrap();
    assert_eq!(resources.len(), 1);
    assert_eq!(resources[0].server, "fake-server");
    assert_eq!(resources[0].uri, "kl://notes");
    assert_eq!(resources[0].name, "Notes");
    assert_eq!(resources[0].mime_type.as_deref(), Some("text/plain"));

    let templates = client.list_resource_templates("fake-server").unwrap();
    assert_eq!(templates.len(), 1);
    assert_eq!(templates[0].uri_template, "kl://notes/{id}");
    assert_eq!(templates[0].name, "Note");

    let prompts = client.list_prompts("fake-server").unwrap();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0].name, "review");
    assert_eq!(prompts[0].arguments.len(), 1);
    assert!(prompts[0].arguments[0].required);

    let read = client.read_resource("fake-server", "kl://notes").unwrap();
    assert_eq!(read.contents.len(), 1);
    assert_eq!(read.contents[0].text.as_deref(), Some("Project note body"));
    assert!(!read.contents[0].truncated);

    let blob = client.read_resource("fake-server", "kl://blob").unwrap();
    assert_eq!(blob.contents[0].blob.as_deref(), Some("AAECAw=="));
    assert!(blob.contents[0].text.is_none());

    let long = client.read_resource("fake-server", "kl://long").unwrap();
    assert!(long.contents[0].truncated);
    assert_eq!(
        long.contents[0].text.as_deref().unwrap().len(),
        RESOURCE_TEXT_LIMIT
    );

    let arguments = BTreeMap::from([("target".to_owned(), "main.rs".to_owned())]);
    let prompt = client
        .get_prompt("fake-server", "review", &arguments)
        .unwrap();
    assert_eq!(prompt.description.as_deref(), Some("Review prompt"));
    assert_eq!(prompt.messages.len(), 2);
    assert_eq!(prompt.messages[0].role, "user");
    assert_eq!(prompt.messages[0].text, "Review main.rs");
    assert_eq!(prompt.messages[1].text, "Ready to review");

    assert!(matches!(
        client.read_resource("fake-server", "  "),
        Err(McpError::Protocol(_))
    ));
    assert!(matches!(
        client.get_prompt("fake-server", " ", &arguments),
        Err(McpError::Protocol(_))
    ));
    drop(client);
    handle.join().unwrap();
}

#[test]
fn stdio_client_streams_subscription_notifications() {
    let (client, handle) = spawn_subscribing_server();
    client.request("initialize", json!({})).unwrap();
    let (sender, receiver) = mpsc::channel();
    client.set_notification_handler(move |method, params| {
        let _ = sender.send((method.to_owned(), params.clone()));
    });
    client.subscribe_resource("kl://notes").unwrap();
    let (method, params) = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("resource notification");
    assert_eq!(method, "notifications/resources/updated");
    assert_eq!(params["uri"], "kl://notes");
    assert!(matches!(
        client.subscribe_resource("  "),
        Err(McpError::Protocol(_))
    ));
    drop(client);
    handle.join().unwrap();
}

#[test]
fn client_connects_through_the_policy_backend() {
    let workspace = tempfile::tempdir().unwrap();
    let manager = kl_sandbox::SandboxManager::policy_only();
    let policy = kl_sandbox::SandboxPolicy::workspace(workspace.path());
    let client = McpClient::connect(
        &fake_server_config(),
        Duration::from_secs(10),
        &manager,
        &policy,
    )
    .unwrap();
    assert_eq!(client.capabilities(), vec!["prompts", "resources", "tools"]);
    let specs = client.list_tools().unwrap();
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].name, "echo");
    let result = client
        .call_tool("echo", &json!({"text": "hi"}), Duration::from_secs(10))
        .unwrap();
    assert_eq!(result["content"][0]["text"], "hello");
    assert_eq!(client.list_resources("fake").unwrap()[0].uri, "kl://notes");
    assert_eq!(client.list_prompts("fake").unwrap()[0].name, "review");
}

#[cfg(windows)]
#[test]
fn client_connects_through_the_strict_backend() {
    let workspace = tempfile::tempdir().unwrap();
    let manager = kl_sandbox::SandboxManager::probe(&kl_sandbox::SandboxConfig {
        mode: kl_sandbox::SandboxMode::Strict,
        backend: kl_sandbox::SandboxBackendKind::AppContainer,
        ..kl_sandbox::SandboxConfig::default()
    });
    if !manager.status().available {
        eprintln!("AppContainer unavailable: {}", manager.status().detail);
        return;
    }
    let policy = kl_sandbox::SandboxPolicy::workspace(workspace.path());
    let client = McpClient::connect(
        &fake_server_config(),
        Duration::from_secs(10),
        &manager,
        &policy,
    )
    .unwrap();
    let specs = client.list_tools().unwrap();
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].name, "echo");
}

#[test]
fn mcp_tool_uses_plugin_policy_and_mcp_source() {
    let (client, handle) = spawn_fake_server();
    let client = Arc::new(client);
    let spec = McpToolSpec {
        name: "echo".to_owned(),
        description: "Echo text".to_owned(),
        parameters: json!({"type": "object"}),
    };
    let tool = McpTool::new("fake-server", spec, client);
    assert_eq!(tool.name(), "mcp__fake_server__echo");
    assert_eq!(tool.source(), ToolSource::Mcp);
    assert!(!tool.read_only(&json!({})));
    assert_eq!(tool.max_result_chars(), 30_000);
    let request = tool.policy_request(&json!({})).unwrap();
    assert_eq!(request.action, Action::Plugin);
    assert_eq!(request.resource, "mcp:fake-server:echo");
    drop(tool);
    handle.join().unwrap();
}

#[test]
fn mcp_tool_maps_is_error_to_execution_error() {
    let (client, handle) = spawn_fake_server();
    let spec = McpToolSpec {
        name: "echo".to_owned(),
        description: "Echo text".to_owned(),
        parameters: json!({"type": "object"}),
    };
    let tool = McpTool::new("fake-server", spec, Arc::new(client));
    let workspace = tempfile::tempdir().unwrap();
    let policy =
        kl_policy::PolicyEngine::new(workspace.path(), kl_policy::PolicyConfig::default()).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let context = ToolContext {
        policy: &policy,
        cancel: &cancel,
        sandbox: Arc::new(kl_sandbox::SandboxManager::policy_only()),
        timeout: Duration::from_secs(2),
        max_output_bytes: 64 * 1024,
        turn_id: "turn-1",
        call_id: "call-1",
        session_id: "session-1",
        prompt_cache_key: None,
        input: None,
        permissions: None,
    };

    let error = tool
        .execute(&context, &json!({"text": "fail"}))
        .unwrap_err();
    assert!(matches!(error, ToolError::Execution(message) if message.contains("boom")));

    drop(tool);
    handle.join().unwrap();
}

struct FixedGate {
    response: kl_tools::UserInputResponse,
}

impl UserInputGate for FixedGate {
    fn request(&self, _request: UserInputRequest) -> kl_tools::UserInputResponse {
        self.response.clone()
    }
}

fn spawn_elicitation_server() -> (McpClient, JoinHandle<()>) {
    let (request_sender, requests): (Sender<String>, Receiver<String>) = mpsc::channel();
    let (responses, response_receiver): (Sender<String>, Receiver<String>) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let call = requests
            .recv_timeout(Duration::from_secs(2))
            .expect("tool request");
        let call: Value = serde_json::from_str(call.trim()).expect("tool request json");
        let call_id = call["id"].clone();
        let request = json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "elicitation/create",
            "params": {
                "message": "Configure the run",
                "requestedSchema": {
                    "type": "object",
                    "required": ["name", "notify"],
                    "properties": {
                        "name": {"type": "string", "title": "Name", "description": "Your name"},
                        "notify": {"type": "boolean", "title": "Notify"},
                        "color": {"type": "string", "enum": ["red", "blue"]},
                        "tags": {"type": "array", "items": {"type": "string"}}
                    }
                }
            }
        });
        responses.send(request.to_string()).unwrap();
        let reply = requests
            .recv_timeout(Duration::from_secs(2))
            .expect("elicitation reply");
        let reply: Value = serde_json::from_str(reply.trim()).expect("reply json");
        assert_eq!(reply["id"], 99);
        responses
            .send(
                json!({
                    "jsonrpc": "2.0",
                    "id": call_id,
                    "result": {"content": [{"type": "text", "text": reply.to_string()}]}
                })
                .to_string(),
            )
            .unwrap();
    });
    let client = McpClient::from_stdio(
        Io {
            stdin: Box::new(LineWriter::new(request_sender)),
            lines: response_receiver,
            next_id: 1,
        },
        Duration::from_secs(2),
    );
    (client, handle)
}

#[test]
fn mcp_elicitation_maps_schema_and_returns_typed_content() {
    let (client, handle) = spawn_elicitation_server();
    let gate = FixedGate {
        response: kl_tools::UserInputResponse {
            action: UserInputAction::Submit,
            answers: BTreeMap::from([
                ("name".to_owned(), UserInputAnswer::Text("Ada".to_owned())),
                ("notify".to_owned(), UserInputAnswer::Boolean(true)),
                (
                    "color".to_owned(),
                    UserInputAnswer::Selected(vec!["blue".to_owned()]),
                ),
                (
                    "tags".to_owned(),
                    UserInputAnswer::Selected(vec!["one".to_owned(), "two".to_owned()]),
                ),
            ]),
        },
    };
    let result = client
        .call_tool_with_input(
            "echo",
            &json!({}),
            Duration::from_secs(2),
            Some(&gate),
            "turn-1",
            "call-1",
        )
        .unwrap();
    let reply: Value =
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(reply["result"]["action"], "accept");
    assert_eq!(reply["result"]["content"]["name"], "Ada");
    assert_eq!(reply["result"]["content"]["notify"], true);
    assert_eq!(reply["result"]["content"]["color"], "blue");
    assert_eq!(reply["result"]["content"]["tags"], json!(["one", "two"]));
    drop(client);
    handle.join().unwrap();
}

#[test]
fn mcp_elicitation_declines_unsupported_required_schemas_and_cancellations() {
    let unsupported = json!({
        "message": "Unsupported",
        "requestedSchema": {
            "type": "object",
            "required": ["nested"],
            "properties": {"nested": {"type": "object"}}
        }
    });
    assert!(map_elicitation(&unsupported).is_none());
    let response = server_request_response("elicitation/create", &unsupported, json!(1), None);
    assert_eq!(response["result"]["action"], "decline");

    let supported = json!({
        "message": "Confirm",
        "requestedSchema": {
            "type": "object",
            "properties": {"confirm": {"type": "boolean"}}
        }
    });
    let gate = FixedGate {
        response: kl_tools::UserInputResponse {
            action: UserInputAction::Cancel,
            answers: BTreeMap::new(),
        },
    };
    let result = elicit(
        &supported,
        Some(McpInput {
            gate: &gate,
            turn_id: "turn-1",
            call_id: "call-1",
        }),
        &json!(2),
    )
    .unwrap();
    assert_eq!(result["action"], "cancel");
}
