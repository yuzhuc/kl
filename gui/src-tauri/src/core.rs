use kl_sdk::client::{normalize_fingerprint, ClientError, ClientOptions};
use kl_sdk::protocol::{ApprovalDecision, UserInputAction, UserInputAnswer};
use kl_sdk::session::{EventPoll, SessionClient, SessionSnapshot};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub(crate) struct CoreState {
    client: Mutex<Option<(Arc<SessionClient>, Arc<AtomicBool>)>>,
    connection_key: Mutex<String>,
    endpoint: Mutex<Option<String>>,
    token: Mutex<Option<String>>,
    tls_fingerprint: Mutex<Option<String>>,
}

fn normalized_token(token: Option<String>) -> Option<String> {
    token
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

pub(crate) fn client_options(
    endpoint: Option<String>,
    token: Option<String>,
    tls_fingerprint: Option<String>,
) -> ClientOptions {
    ClientOptions {
        client_name: Some("kl-gui-tauri".to_owned()),
        endpoint: endpoint.filter(|value| !value.trim().is_empty()),
        token: normalized_token(token),
        tls_fingerprint: tls_fingerprint
            .map(|value| normalize_fingerprint(&value))
            .filter(|value| !value.is_empty()),
        ..ClientOptions::default()
    }
}

fn connection_key(
    endpoint: &Option<String>,
    token: &Option<String>,
    tls_fingerprint: &Option<String>,
) -> String {
    let endpoint = endpoint.clone().unwrap_or_default();
    let token = normalized_token(token.clone()).unwrap_or_default();
    let fingerprint = tls_fingerprint
        .clone()
        .map(|value| normalize_fingerprint(&value))
        .unwrap_or_default();
    format!("{endpoint}|{token}|{fingerprint}")
}

pub(crate) fn shutdown(state: &CoreState) {
    let taken = state
        .client
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take();
    if let Some((client, stop)) = taken {
        stop.store(true, Ordering::Relaxed);
        let _ = client.request("kl.shutdown", None);
    }
    if let Ok(mut key) = state.connection_key.lock() {
        key.clear();
    }
}

pub(crate) fn detached_options(state: &CoreState) -> ClientOptions {
    let endpoint = state.endpoint.lock().unwrap_or_else(|error| error.into_inner()).clone();
    let token = state.token.lock().unwrap_or_else(|error| error.into_inner()).clone();
    let tls_fingerprint = state.tls_fingerprint.lock().unwrap_or_else(|error| error.into_inner()).clone();
    client_options(endpoint, token, tls_fingerprint)
}

fn error_text(error: ClientError) -> String {
    match error {
        ClientError::Rpc { message, .. } => message,
        other => other.to_string(),
    }
}

fn snapshot_value(client: &SessionClient, snapshot: &SessionSnapshot) -> Value {
    json!({
        "session_id": snapshot.session_id,
        "workspace": snapshot.workspace,
        "provider": snapshot.provider,
        "model": snapshot.model,
        "message_count": snapshot.message_count,
        "turn_state": snapshot.turn_state,
        "name": snapshot.name,
        "is_writer": client.is_writer(),
    })
}

fn connection_value(client: &SessionClient) -> Value {
    let handshake = client.handshake();
    json!({
        "connected": true,
        "server_mode": client.is_server_mode(),
        "session_id": client.session_id(),
        "core_version": handshake.server_version,
        "protocol_version": handshake.protocol_version,
        "is_writer": client.is_writer(),
    })
}

fn current(state: &CoreState) -> Result<Arc<SessionClient>, String> {
    state
        .client
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .map(|(client, _)| Arc::clone(client))
        .ok_or_else(|| "kl-core 未连接".to_owned())
}

/// Keeps the SDK's current session aligned with the one the view is showing,
/// so typed turn/approval calls and lease ownership target the right session.
fn ensure_session(client: &SessionClient, session_id: &Option<String>) -> Result<(), String> {
    if let Some(session_id) = session_id {
        if !session_id.is_empty() && session_id != &client.session_id() {
            client.switch_session(session_id).map_err(error_text)?;
        }
    }
    Ok(())
}

fn spawn_event_pump(app: AppHandle, client: Arc<SessionClient>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            match client.poll_event(Duration::from_millis(200)) {
                EventPoll::Event(value) => {
                    let event = if value.get("method").and_then(Value::as_str) == Some("connection.closed") {
                        "core-disconnected"
                    } else {
                        "core-event"
                    };
                    let _ = app.emit(event, value);
                }
                EventPoll::Timeout => {}
                EventPoll::Closed => break,
            }
        }
    });
}

#[tauri::command]
pub(crate) fn core_connect(
    app: AppHandle,
    state: State<'_, CoreState>,
    endpoint: Option<String>,
    token: Option<String>,
    tls_fingerprint: Option<String>,
) -> Result<Value, String> {
    {
        if let Ok(mut slot) = state.endpoint.lock() {
            *slot = endpoint.clone();
        }
        if let Ok(mut slot) = state.token.lock() {
            *slot = normalized_token(token.clone());
        }
        if let Ok(mut slot) = state.tls_fingerprint.lock() {
            *slot = tls_fingerprint.clone();
        }
    }
    let key = connection_key(&endpoint, &token, &tls_fingerprint);
    {
        let current_key = state
            .connection_key
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let has_client = state
            .client
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .is_some();
        if has_client && current_key == key {
            let guard = state
                .client
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let client = guard.as_ref().expect("client present").0.clone();
            return Ok(connection_value(&client));
        }
        if has_client {
            shutdown(state.inner());
        }
    }
    let mut guard = state
        .client
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let client = Arc::new(
        SessionClient::open_detached(client_options(endpoint, token, tls_fingerprint))
            .map_err(error_text)?,
    );
    *state
        .connection_key
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = key;
    let stop = Arc::new(AtomicBool::new(false));
    spawn_event_pump(app.clone(), Arc::clone(&client), Arc::clone(&stop));
    let info = connection_value(&client);
    *guard = Some((client, stop));
    Ok(info)
}

#[tauri::command]
pub(crate) fn core_reconnect(app: AppHandle, state: State<'_, CoreState>) -> Result<Value, String> {
    if let Ok(client) = current(state.inner()) {
        client.reconnect().map_err(error_text)?;
        return Ok(connection_value(&client));
    }
    let endpoint = state.endpoint.lock().unwrap_or_else(|error| error.into_inner()).clone();
    let token = state.token.lock().unwrap_or_else(|error| error.into_inner()).clone();
    let tls_fingerprint = state.tls_fingerprint.lock().unwrap_or_else(|error| error.into_inner()).clone();
    let key = connection_key(&endpoint, &token, &tls_fingerprint);
    let client = Arc::new(
        SessionClient::open_detached(client_options(endpoint, token, tls_fingerprint))
            .map_err(error_text)?,
    );
    *state.connection_key.lock().unwrap_or_else(|error| error.into_inner()) = key;
    let stop = Arc::new(AtomicBool::new(false));
    spawn_event_pump(app, Arc::clone(&client), Arc::clone(&stop));
    let info = connection_value(&client);
    *state.client.lock().unwrap_or_else(|error| error.into_inner()) = Some((client, stop));
    Ok(info)
}

#[tauri::command]
pub(crate) fn core_request(
    state: State<'_, CoreState>,
    method: String,
    params: Option<Value>,
) -> Result<Value, String> {
    current(state.inner())?
        .request_reconnecting(&method, params)
        .map_err(error_text)
}

#[tauri::command]
pub(crate) fn core_test(
    endpoint: Option<String>,
    token: Option<String>,
    tls_fingerprint: Option<String>,
) -> Result<Value, String> {
    if endpoint.as_deref().is_none_or(|value| value.trim().is_empty()) {
        return Err("endpoint is required".to_owned());
    }
    let client = SessionClient::open_detached(client_options(endpoint, token, tls_fingerprint))
        .map_err(error_text)?;
    client
        .request("kl.ping", Some(json!({ "nonce": "remote-core-test" })))
        .map_err(error_text)
}

#[tauri::command]
pub(crate) fn core_disconnect(state: State<'_, CoreState>) {
    shutdown(state.inner());
}

#[tauri::command]
pub(crate) fn session_create(
    state: State<'_, CoreState>,
    workspace: String,
) -> Result<Value, String> {
    let client = current(state.inner())?;
    let snapshot = client
        .create_session(Path::new(&workspace))
        .map_err(error_text)?;
    Ok(snapshot_value(&client, &snapshot))
}

#[tauri::command]
pub(crate) fn session_switch(
    state: State<'_, CoreState>,
    session_id: String,
) -> Result<Value, String> {
    let client = current(state.inner())?;
    let snapshot = client.switch_session(&session_id).map_err(error_text)?;
    Ok(snapshot_value(&client, &snapshot))
}

#[tauri::command]
pub(crate) fn session_take_write_lease(state: State<'_, CoreState>) -> Result<Value, String> {
    let client = current(state.inner())?;
    let writer = client.try_take_write_lease().map_err(error_text)?;
    Ok(json!({ "writer": writer }))
}

#[tauri::command]
pub(crate) fn session_turn_start(
    state: State<'_, CoreState>,
    prompt: String,
    provider: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    agent: Option<String>,
    quality: Option<String>,
    attachment_ids: Option<Vec<String>>,
    session_id: Option<String>,
    rewind_from_seq: Option<u64>,
) -> Result<Value, String> {
    let client = current(state.inner())?;
    ensure_session(&client, &session_id)?;
    if provider.is_some() || model.is_some() {
        client.set_model(provider, model);
    }
    if let Some(effort) = reasoning_effort {
        client.set_reasoning_effort(Some(effort));
    }
    client.set_agent(agent.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty()));
    client.set_quality(quality.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty()));
    let started = client
        .start_turn_with_rewind(&prompt, attachment_ids.unwrap_or_default(), rewind_from_seq)
        .map_err(error_text)?;
    Ok(json!({
        "turn_id": started.turn_id,
        "provider": started.provider,
        "model": started.model,
    }))
}

#[tauri::command]
pub(crate) fn session_attachment_put(
    state: State<'_, CoreState>,
    name: String,
    media_type: String,
    data_base64: String,
    session_id: Option<String>,
) -> Result<Value, String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let client = current(state.inner())?;
    ensure_session(&client, &session_id)?;
    let bytes = STANDARD
        .decode(data_base64.as_bytes())
        .map_err(|error| error.to_string())?;
    let attachment = client
        .upload_attachment(&name, &media_type, &bytes)
        .map_err(error_text)?;
    Ok(json!({
        "attachment_id": attachment.attachment_id,
        "kind": attachment.kind,
        "name": attachment.name,
        "media_type": attachment.media_type,
        "byte_len": attachment.byte_len,
    }))
}
#[tauri::command]
pub(crate) fn session_turn_cancel(
    state: State<'_, CoreState>,
    turn_id: String,
    session_id: Option<String>,
) -> Result<Value, String> {
    let client = current(state.inner())?;
    ensure_session(&client, &session_id)?;
    client.cancel_turn(&turn_id).map_err(error_text)
}

#[tauri::command]
pub(crate) fn session_respond_approval(
    state: State<'_, CoreState>,
    approval_id: String,
    decision: String,
    session_id: Option<String>,
) -> Result<Value, String> {
    let client = current(state.inner())?;
    ensure_session(&client, &session_id)?;
    let decision: ApprovalDecision =
        serde_json::from_value(json!(decision)).map_err(|error| error.to_string())?;
    client
        .respond_approval(&approval_id, decision)
        .map_err(error_text)
}

#[tauri::command]
pub(crate) fn session_respond_user_input(
    state: State<'_, CoreState>,
    request_id: String,
    action: String,
    answers: Value,
    session_id: Option<String>,
) -> Result<Value, String> {
    let client = current(state.inner())?;
    ensure_session(&client, &session_id)?;
    let action: UserInputAction =
        serde_json::from_value(json!(action)).map_err(|error| error.to_string())?;
    let answers: BTreeMap<String, UserInputAnswer> =
        serde_json::from_value(answers).map_err(|error| error.to_string())?;
    client
        .respond_user_input(&request_id, action, answers)
        .map_err(error_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_identity_is_tauri_gui() {
        assert_eq!(
            client_options(None, None, None).client_name.as_deref(),
            Some("kl-gui-tauri")
        );
    }
}

