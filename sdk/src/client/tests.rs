use super::transport::connect_endpoint;
use super::*;
use crate::protocol::*;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

#[test]
fn parses_endpoints_and_fingerprints() {
    assert_eq!(
        parse_tcp("tls://127.0.0.1:8787"),
        Some(TcpEndpoint {
            host: "127.0.0.1".to_owned(),
            port: 8787,
            tls: true
        })
    );
    assert_eq!(
        parse_tcp("[::1]:9000"),
        Some(TcpEndpoint {
            host: "::1".to_owned(),
            port: 9000,
            tls: false
        })
    );
    assert!(parse_tcp(r"C:\temp\core.sock").is_none());
    assert_eq!(normalize_fingerprint("aa:bb:cc"), "AABBCC");
}

#[test]
fn tls_requires_fingerprint_before_connecting() {
    let (event_tx, _event_rx) = mpsc::channel();
    let error = match connect_endpoint(
        "tls://127.0.0.1:1",
        &ClientOptions::default(),
        Path::new("."),
        event_tx,
    ) {
        Ok(_) => panic!("missing fingerprint must be rejected"),
        Err(error) => error,
    };
    assert!(matches!(error, ClientError::Config(_)));
    assert!(error.to_string().contains("fingerprint"));
}

fn write_response(stream: &mut std::net::TcpStream, value: Value) {
    let mut line = serde_json::to_vec(&value).unwrap();
    line.push(b'\n');
    stream.write_all(&line).unwrap();
    stream.flush().unwrap();
}

#[test]
fn rpc_client_matches_responses_and_forwards_events() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = io::BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let handshake: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(handshake["params"]["client_name"], CLIENT_NAME);
        write_response(
            &mut stream,
            json!({
                "jsonrpc": "2.0",
                "id": handshake["id"],
                "result": {"protocol_version": 1, "min_protocol_version": 1, "features": []}
            }),
        );
        line.clear();
        reader.read_line(&mut line).unwrap();
        let request: Value = serde_json::from_str(line.trim()).unwrap();
        let id = request["id"].clone();
        write_response(
            &mut stream,
            json!({
                "jsonrpc": "2.0",
                "method": "event",
                "params": {"session_id": "s", "seq": 1, "event": {"type": "turn.started", "data": {"turn_id": "t"}}}
            }),
        );
        write_response(
            &mut stream,
            json!({"jsonrpc": "2.0", "id": id, "result": {"pong": true}}),
        );
    });
    let (event_tx, event_rx) = mpsc::channel();
    let options = ClientOptions {
        endpoint: Some(format!("tcp://{address}")),
        ..ClientOptions::default()
    };
    let (client, server_mode) = connect_or_start(&options, event_tx).unwrap();
    assert!(server_mode);
    let info = handshake(&client, &options).unwrap();
    assert_eq!(info.protocol_version, 1);
    let result = client
        .request(methods::PING, Some(json!({"nonce": "x"})))
        .unwrap();
    assert_eq!(result["pong"], true);
    let event = event_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(event["params"]["seq"], 1);
    drop(client);
    server.join().unwrap();
}
