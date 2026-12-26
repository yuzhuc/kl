use super::{FfiError, read_required_json};
use crate::client::ClientOptions;
use crate::protocol::PromptCacheKeyPolicy;
use crate::session::{SessionClient, SessionOptions};
use serde_json::{Value, json};
use std::ffi::c_char;
use std::path::PathBuf;
fn option_string(value: &Value, name: &str) -> Option<String> {
    value
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

pub(super) fn parse_client_options(ptr: *const c_char) -> Result<ClientOptions, FfiError> {
    let value = read_required_json(ptr)?;
    Ok(ClientOptions {
        client_name: option_string(&value, "client_name"),
        core_path: option_string(&value, "core_path").map(PathBuf::from),
        config_path: option_string(&value, "config_path").map(PathBuf::from),
        home_path: option_string(&value, "home_path").map(PathBuf::from),
        endpoint: option_string(&value, "endpoint"),
        token: option_string(&value, "token"),
        tls_fingerprint: option_string(&value, "tls_fingerprint"),
        verbose: value
            .get("verbose")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        background_core: value
            .get("background_core")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

pub(super) fn parse_session_options(ptr: *const c_char) -> Result<SessionOptions, FfiError> {
    let value = read_required_json(ptr)?;
    let prompt_cache_key = value
        .get("prompt_cache_key")
        .filter(|value| !value.is_null())
        .cloned()
        .map(serde_json::from_value::<PromptCacheKeyPolicy>)
        .transpose()
        .map_err(|error| FfiError::Invalid(format!("invalid prompt_cache_key: {error}")))?;
    Ok(SessionOptions {
        session_id: option_string(&value, "session_id"),
        workspace: option_string(&value, "workspace").map(PathBuf::from),
        provider: option_string(&value, "provider"),
        model: option_string(&value, "model"),
        quality: option_string(&value, "quality"),
        agent: option_string(&value, "agent"),
        reasoning_effort: option_string(&value, "reasoning_effort"),
        prompt_cache_key,
        ephemeral: value
            .get("ephemeral")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        skip_initial_replay: value
            .get("skip_initial_replay")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

pub(super) fn snapshot_json(session: &SessionClient) -> Value {
    let snapshot = session.snapshot();
    json!({
        "session_id": snapshot.session_id,
        "workspace": snapshot.workspace,
        "provider": snapshot.provider,
        "model": snapshot.model,
        "message_count": snapshot.message_count,
        "turn_state": snapshot.turn_state,
        "name": snapshot.name,
        "kind": snapshot.kind.as_str(),
        "parent_session_id": snapshot.parent_session_id,
        "last_seq": session.last_seq(),
        "is_writer": session.is_writer(),
        "server_mode": session.is_server_mode(),
    })
}
