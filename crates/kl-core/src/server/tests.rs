use super::*;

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
