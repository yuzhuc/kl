use super::*;

#[test]
fn attach_replay_projects_item_lifecycle_for_each_source_event() {
    let event = |seq, event| kl_store::StoredEvent {
        seq,
        at: format!("t{seq}"),
        schema_version: kl_store::EVENT_SCHEMA_VERSION,
        event,
    };
    let events = vec![
        event(
            1,
            CoreEvent::UserMessage {
                turn_id: "turn-1".to_owned(),
                text: "hello".to_owned(),
                attachments: Vec::new(),
            },
        ),
        event(
            2,
            CoreEvent::TurnStarted {
                turn_id: "turn-1".to_owned(),
            },
        ),
        event(
            3,
            CoreEvent::TurnDelta {
                turn_id: "turn-1".to_owned(),
                text: "answer".to_owned(),
            },
        ),
        event(
            4,
            CoreEvent::TurnCompleted {
                turn_id: "turn-1".to_owned(),
                status: "completed".to_owned(),
                text: "answer".to_owned(),
                input_tokens: 1,
                output_tokens: 1,
                cost_usd: None,
            },
        ),
    ];
    let projected = project_replay_items(&events);
    assert!(matches!(
        projected[&1][0],
        kl_protocol::exec::ItemEvent::Completed { .. }
    ));
    assert_eq!(projected[&3].len(), 2);
    assert!(projected[&4].iter().any(|item| {
        matches!(
            item,
            kl_protocol::exec::ItemEvent::Completed { item }
                if matches!(&item.details, kl_protocol::exec::TurnItemDetails::AgentMessage(message) if message.text == "answer")
        )
    }));
}

#[test]
fn slow_subscriber_is_removed_after_backlog() {
    let broadcaster = Broadcaster::new();
    let (id, _sender, _receiver) = broadcaster.subscribe();
    for _ in 0..=MAX_PENDING_LINES {
        broadcaster.broadcast("event\n".to_owned());
    }
    assert!(!broadcaster.subscribers.lock().unwrap().contains_key(&id));
}

#[test]
fn workspace_worktree_lease_gate_only_requires_no_competing_writer_for_mutation() {
    let list = serde_json::json!({"session_id": "session-1", "action": "list"});
    assert_eq!(
        lease_required_session(methods::WORKSPACE_WORKTREE, &list, None),
        None
    );
    for action in ["create", "remove"] {
        let params = serde_json::json!({"session_id": "session-1", "action": action});
        assert_eq!(
            lease_required_session(methods::WORKSPACE_WORKTREE, &params, None),
            Some(("session-1".to_owned(), false))
        );
    }
}

#[test]
fn queue_and_steer_mutations_require_the_writer_lease() {
    let list = serde_json::json!({"session_id": "session-1"});
    assert_eq!(
        lease_required_session(methods::QUEUE_LIST, &list, None),
        None
    );
    for method in [
        methods::QUEUE_ENQUEUE,
        methods::QUEUE_REMOVE,
        methods::QUEUE_RUN_NEXT,
        methods::TURN_STEER,
    ] {
        let params = serde_json::json!({"session_id": "session-1"});
        assert_eq!(
            lease_required_session(method, &params, None),
            Some(("session-1".to_owned(), true)),
            "{method}"
        );
    }
}

#[test]
fn skill_enable_mutation_requires_the_writer_lease() {
    let params = serde_json::json!({
        "session_id": "session-1",
        "name": "alpha",
        "enabled": false
    });
    assert_eq!(
        lease_required_session(methods::SKILL_SET_ENABLED, &params, None),
        Some(("session-1".to_owned(), true))
    );
}

#[test]
fn oversized_messages_are_rejected_without_unbounded_buffering() {
    let mut input = std::io::Cursor::new(vec![b'x'; MAX_MESSAGE_BYTES + 1]);
    let error = read_message(&mut input, None).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn messages_at_the_size_limit_are_accepted() {
    let mut input = std::io::Cursor::new(vec![b'x'; MAX_MESSAGE_BYTES]);
    let message = read_message(&mut input, None).unwrap().unwrap();
    assert_eq!(message.len(), MAX_MESSAGE_BYTES);
}

#[test]
fn expired_pre_auth_deadline_is_reported() {
    let mut input = std::io::Cursor::new(Vec::<u8>::new());
    let deadline = Instant::now() - Duration::from_millis(1);
    let error = read_message(&mut input, Some(deadline)).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
}

#[test]
fn idle_socket_times_out_before_handshake() {
    use std::io::BufReader;
    use std::net::{TcpListener, TcpStream};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let reader = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(10)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        read_message(
            &mut reader,
            Some(Instant::now() + Duration::from_millis(40)),
        )
        .unwrap_err()
        .kind()
    });
    let _client = TcpStream::connect(address).unwrap();
    assert_eq!(reader.join().unwrap(), std::io::ErrorKind::TimedOut);
}

#[cfg(unix)]
#[test]
fn unix_socket_is_user_only() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let (_listener, _, endpoint) = create_listener(temp.path(), "core").unwrap();
    let mode = std::fs::metadata(endpoint).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}
