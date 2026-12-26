#[cfg(unix)]
use interprocess::local_socket::GenericFilePath;
#[cfg(windows)]
use interprocess::local_socket::GenericNamespaced;
use interprocess::local_socket::prelude::*;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

struct TestServer {
    child: Child,
    temp: TempDir,
    home: PathBuf,
    endpoint: String,
}

impl TestServer {
    fn start() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join(".kl");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(temp.path().join("script.json"), r#"[{"text":"hello"}]"#).unwrap();
        std::fs::write(
            temp.path().join("kl.toml"),
            r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
"#,
        )
        .unwrap();
        let endpoint = format!("kl-test-{}", uuid::Uuid::new_v4());
        let child = Command::new(env!("CARGO_BIN_EXE_kl-core"))
            .arg("--serve")
            .arg("--home")
            .arg(&home)
            .arg("--config")
            .arg(temp.path().join("kl.toml"))
            .arg("--socket")
            .arg(&endpoint)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start kl-core server");
        let server = Self {
            child,
            temp,
            home,
            endpoint,
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if server.home.join("server.json").exists() {
                return server;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("server.json was not created");
    }

    fn workspace(&self) -> String {
        self.temp.path().to_string_lossy().into_owned()
    }

    fn connect(&self) -> RpcClient {
        RpcClient::new(connect_endpoint(&self.home, &self.endpoint))
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct RpcClient {
    reader: BufReader<interprocess::local_socket::RecvHalf>,
    writer: interprocess::local_socket::SendHalf,
    next_id: i64,
}

impl RpcClient {
    fn new(stream: LocalSocketStream) -> Self {
        let (reader, writer) = stream.split();
        Self {
            reader: BufReader::new(reader),
            writer,
            next_id: 0,
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.writer
            .write_all(request.to_string().as_bytes())
            .unwrap();
        self.writer.write_all(b"\n").unwrap();
        self.writer.flush().unwrap();

        loop {
            let mut line = String::new();
            assert_ne!(
                self.reader.read_line(&mut line).unwrap(),
                0,
                "server closed"
            );
            let message: Value = serde_json::from_str(&line).unwrap();
            if message.get("id").and_then(Value::as_i64) == Some(id) {
                return message;
            }
            assert_eq!(message.get("method").and_then(Value::as_str), Some("event"));
        }
    }

    fn handshake(&mut self) -> Value {
        self.request(
            "kl.handshake",
            json!({
                "client_name": "server-transport-test",
                "client_version": "0.1.0",
                "protocol_versions": [1],
                "features": []
            }),
        )
    }
}

#[cfg(windows)]
fn connect_endpoint(_home: &Path, endpoint: &str) -> LocalSocketStream {
    let name = endpoint.to_ns_name::<GenericNamespaced>().unwrap();
    LocalSocketStream::connect(name).unwrap()
}

#[cfg(unix)]
fn connect_endpoint(home: &Path, endpoint: &str) -> LocalSocketStream {
    let path = home.join(format!("{endpoint}.sock"));
    let text = path.to_string_lossy().into_owned();
    let name = text.as_str().to_fs_name::<GenericFilePath>().unwrap();
    LocalSocketStream::connect(name).unwrap()
}

#[test]
fn two_clients_attach_and_lease_one_writer() {
    let server = TestServer::start();
    let mut first = server.connect();
    let mut second = server.connect();
    assert_eq!(first.handshake()["result"]["protocol_version"], 1);
    assert_eq!(second.handshake()["result"]["protocol_version"], 1);

    let info = first.request("server.info", json!({}));
    assert!(matches!(
        info["result"]["transport"].as_str(),
        Some("named-pipe" | "unix-socket")
    ));

    let created = first.request("session.create", json!({"workspace": server.workspace()}));
    let session_id = created["result"]["session_id"].as_str().unwrap().to_owned();

    let attached = second.request(
        "session.attach",
        json!({"session_id": session_id, "after_seq": 0}),
    );
    assert!(attached["result"]["last_seq"].as_u64().unwrap() >= 1);
    assert!(!attached["result"]["replay"].as_array().unwrap().is_empty());

    assert!(
        first
            .request(
                "session.lease",
                json!({"session_id": session_id, "lease_ms": 30000})
            )
            .get("error")
            .is_none()
    );
    let busy = second.request(
        "session.lease",
        json!({"session_id": session_id, "lease_ms": 30000}),
    );
    assert_eq!(busy["error"]["code"], -32008);

    drop(first);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let lease = second.request(
            "session.lease",
            json!({"session_id": session_id, "lease_ms": 30000}),
        );
        if lease.get("error").is_none() {
            break;
        }
        assert_eq!(lease["error"]["code"], -32008);
        assert!(Instant::now() < deadline, "lease was not released");
        thread::sleep(Duration::from_millis(100));
    }

    let detached = second.request("session.detach", json!({"session_id": session_id}));
    assert_eq!(detached["result"]["detached"], true);
}

#[test]
fn workspace_trust_round_trips_over_jsonrpc() {
    let server = TestServer::start();
    let mut client = server.connect();
    client.handshake();
    let repo = server.temp.path().join("trust-repo");
    let nested = repo.join("nested");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(&nested).unwrap();
    let workspace = nested.to_string_lossy().into_owned();

    let before = client.request("workspace.trust.get", json!({"workspace": workspace}));
    assert_eq!(before["result"]["state"], "unset", "{before}");

    let trusted = client.request("workspace.trust", json!({"workspace": workspace}));
    assert_eq!(trusted["result"]["trusted"], true, "{trusted}");

    let after = client.request("workspace.trust.get", json!({"workspace": workspace}));
    assert_eq!(after["result"]["state"], "trusted", "{after}");
    assert_eq!(
        after["result"]["project_root"],
        trusted["result"]["project_root"]
    );
}

#[test]
fn session_mutations_respect_another_clients_lease() {
    let server = TestServer::start();
    let mut first = server.connect();
    let mut second = server.connect();
    first.handshake();
    second.handshake();

    let created = first.request("session.create", json!({"workspace": server.workspace()}));
    let session_id = created["result"]["session_id"].as_str().unwrap().to_owned();
    let other = first.request("session.create", json!({"workspace": server.workspace()}));
    let other_id = other["result"]["session_id"].as_str().unwrap().to_owned();

    // A history-list rename of an unleased session remains available.
    let renamed = second.request(
        "session.rename",
        json!({"session_id": other_id, "name": "from history"}),
    );
    assert!(renamed.get("error").is_none(), "{renamed}");

    assert!(
        first
            .request(
                "session.lease",
                json!({"session_id": session_id, "lease_ms": 30000})
            )
            .get("error")
            .is_none()
    );

    for (method, params) in [
        (
            "session.rename",
            json!({"session_id": session_id, "name": "blocked"}),
        ),
        (
            "session.archive",
            json!({"session_id": session_id, "archived": true}),
        ),
        ("session.delete", json!({"session_id": session_id})),
    ] {
        let blocked = second.request(method, params);
        assert_eq!(blocked["error"]["code"], -32009, "{method}: {blocked}");
    }

    let own = first.request(
        "session.rename",
        json!({"session_id": session_id, "name": "mine"}),
    );
    assert!(own.get("error").is_none(), "{own}");
}

#[test]
fn compact_without_session_id_uses_the_connection_session() {
    let server = TestServer::start();
    let mut first = server.connect();
    let mut second = server.connect();
    first.handshake();
    second.handshake();
    let created = first.request("session.create", json!({"workspace": server.workspace()}));
    let session_id = created["result"]["session_id"].as_str().unwrap().to_owned();

    assert!(
        first
            .request(
                "session.lease",
                json!({"session_id": session_id, "lease_ms": 30000})
            )
            .get("error")
            .is_none()
    );
    let resumed = second.request("session.resume", json!({"session_id": session_id}));
    assert!(resumed.get("error").is_none(), "{resumed}");

    let compacted = second.request("session.compact", json!({}));
    assert_eq!(compacted["error"]["code"], -32009, "{compacted}");
}

#[test]
fn compact_without_a_connection_session_is_rejected() {
    let server = TestServer::start();
    let mut first = server.connect();
    let mut observer = server.connect();
    first.handshake();
    observer.handshake();
    let created = first.request("session.create", json!({"workspace": server.workspace()}));
    let session_id = created["result"]["session_id"].as_str().unwrap().to_owned();
    assert!(
        first
            .request(
                "session.lease",
                json!({"session_id": session_id, "lease_ms": 30000})
            )
            .get("error")
            .is_none()
    );
    let attached = observer.request("session.attach", json!({"session_id": session_id}));
    assert!(attached.get("error").is_none(), "{attached}");

    for params in [
        json!({}),
        json!({"session_id": ""}),
        json!({"session_id": null}),
    ] {
        let compacted = observer.request("session.compact", params.clone());
        assert_eq!(compacted["error"]["code"], -32602, "{params}: {compacted}");
    }

    let status = first.request("session.status", json!({"session_id": session_id}));
    assert!(status.get("error").is_none(), "{status}");
}

#[test]
fn turn_requires_a_lease() {
    let server = TestServer::start();
    let mut client = server.connect();
    client.handshake();
    let created = client.request("session.create", json!({"workspace": server.workspace()}));
    let session_id = created["result"]["session_id"].as_str().unwrap().to_owned();
    let turn = client.request(
        "turn.start",
        json!({"session_id": session_id, "prompt": "hello"}),
    );
    assert_eq!(turn["error"]["code"], -32009);
}

#[test]
fn local_shutdown_replies_then_stops_the_server() {
    let mut server = TestServer::start();
    let mut client = server.connect();
    client.handshake();

    let response = client.request("kl.shutdown", json!({}));
    assert_eq!(response["result"]["stopping"], true, "{response}");

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            assert!(status.success(), "core exited with {status}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "core did not stop after kl.shutdown"
        );
        thread::sleep(Duration::from_millis(50));
    }
    assert!(!server.home.join("server.json").exists());
    #[cfg(unix)]
    assert!(
        !server
            .home
            .join(format!("{}.sock", server.endpoint))
            .exists()
    );
}

#[test]
fn second_local_server_reuses_the_running_instance() {
    let server = TestServer::start();
    let mut client = server.connect();
    client.handshake();

    let second = Command::new(env!("CARGO_BIN_EXE_kl-core"))
        .arg("--serve")
        .arg("--home")
        .arg(&server.home)
        .arg("--config")
        .arg(server.temp.path().join("kl.toml"))
        .arg("--socket")
        .arg(&server.endpoint)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run second core");
    assert!(second.success(), "second core exited with {second}");

    let pong = client.request("kl.ping", json!({"nonce": "still-here"}));
    assert_eq!(pong["result"]["pong"], true, "{pong}");
}

#[test]
fn daemon_starts_a_detached_server_that_can_be_stopped() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join(".kl");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(temp.path().join("script.json"), r#"[{"text":"hello"}]"#).unwrap();
    std::fs::write(
        temp.path().join("kl.toml"),
        r#"
[agent]
provider = "scripted"
model = "scripted"
scripted_path = "script.json"
"#,
    )
    .unwrap();
    let endpoint = format!("kl-daemon-{}", uuid::Uuid::new_v4());
    let status = Command::new(env!("CARGO_BIN_EXE_kl-core"))
        .arg("--daemon")
        .arg("--home")
        .arg(&home)
        .arg("--config")
        .arg(temp.path().join("kl.toml"))
        .arg("--socket")
        .arg(&endpoint)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run kl-core --daemon");
    assert!(status.success());

    let deadline = Instant::now() + Duration::from_secs(5);
    while !home.join("server.json").exists() {
        assert!(
            Instant::now() < deadline,
            "daemon did not publish server.json"
        );
        thread::sleep(Duration::from_millis(50));
    }

    let mut client = RpcClient::new(connect_endpoint(&home, &endpoint));
    client.handshake();
    assert_eq!(
        client.request("kl.shutdown", json!({}))["result"]["stopping"],
        true
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    while home.join("server.json").exists() {
        assert!(Instant::now() < deadline, "daemon kept its discovery file");
        thread::sleep(Duration::from_millis(50));
    }
}
