use super::events::normalize_event;
use super::handles::{SessionHandle, cancel_flag, get_session, insert_session, session_map};
use super::options::{parse_client_options, parse_session_options, snapshot_json};
use super::{
    FfiError, ffi_call, read_c_string, read_optional_c_string, read_optional_json,
    read_required_json,
};
use crate::protocol::{
    ApprovalDecision, PermissionGrantScope, PromptCacheTtl, RequestPermissionProfile,
};
use crate::session::{EventPoll, SessionClient};
use serde_json::{Value, json};
use std::ffi::c_char;
use std::sync::Arc;
use std::time::Duration;
#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_open(
    client_options_ptr: *const c_char,
    session_options_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let client_options = parse_client_options(client_options_ptr)?;
        let session_options = parse_session_options(session_options_ptr)?;
        let verbose = client_options.verbose;
        let session = Arc::new(SessionClient::open(client_options, session_options)?);
        let snapshot = snapshot_json(&session);
        let handle = insert_session(SessionHandle { session, verbose });
        Ok(json!({"handle": handle, "snapshot": snapshot}))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_poll_event(handle: u64, timeout_ms: u64) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        match holder.session.poll_event(Duration::from_millis(timeout_ms)) {
            EventPoll::Event(value) => {
                let normalized = normalize_event(&value, holder.verbose);
                if normalized.get("kind").and_then(Value::as_str) == Some("ignored") {
                    Ok(json!({"status": "ignored"}))
                } else {
                    Ok(json!({"status": "event", "event": normalized}))
                }
            }
            EventPoll::Timeout => Ok(json!({"status": "timeout"})),
            EventPoll::Closed => Ok(json!({"status": "closed"})),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_request(
    handle: u64,
    method_ptr: *const c_char,
    params_ptr: *const c_char,
    cancel_handle: u64,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        let method = read_c_string(method_ptr)?;
        let params = read_optional_json(params_ptr)?;
        let cancel = cancel_flag(cancel_handle);
        Ok(holder
            .session
            .request_cancellable(&method, params, cancel.as_deref())?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_reconnect(handle: u64) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        if !holder.session.is_server_mode() {
            return Err(FfiError::NotSupported(
                "reconnect requires the local server transport".to_owned(),
            ));
        }
        holder.session.reconnect()?;
        Ok(snapshot_json(&holder.session))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_try_take_write_lease(handle: u64) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        let writer = holder.session.try_take_write_lease()?;
        Ok(json!({
            "writer": writer,
            "snapshot": snapshot_json(&holder.session)
        }))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_start_turn(
    handle: u64,
    request_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        let request = read_required_json(request_ptr)?;
        let prompt = request
            .get("prompt")
            .and_then(Value::as_str)
            .ok_or_else(|| FfiError::Invalid("turn request is missing prompt".to_owned()))?;
        let rewind = request.get("rewind_from_seq").and_then(Value::as_u64);
        let output_schema = request.get("output_schema").cloned();
        let prompt_cache_ttl = request
            .get("prompt_cache_ttl")
            .filter(|value| !value.is_null())
            .cloned()
            .map(serde_json::from_value::<PromptCacheTtl>)
            .transpose()
            .map_err(|error| FfiError::Invalid(format!("invalid prompt_cache_ttl: {error}")))?;
        let started = holder.session.start_turn_with_rewind_and_controls(
            prompt,
            Vec::new(),
            rewind,
            output_schema,
            prompt_cache_ttl,
        )?;
        Ok(json!({
            "turn_id": started.turn_id,
            "provider": started.provider,
            "model": started.model,
            "structured_output_mode": started.structured_output_mode,
            "snapshot": snapshot_json(&holder.session)
        }))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_cancel_turn(
    handle: u64,
    turn_id_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        let turn_id = read_c_string(turn_id_ptr)?;
        Ok(holder.session.cancel_turn(&turn_id)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_respond_approval(
    handle: u64,
    approval_id_ptr: *const c_char,
    decision_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        let approval_id = read_c_string(approval_id_ptr)?;
        let decision_text = read_c_string(decision_ptr)?;
        let decision = match decision_text.as_str() {
            "allow" => ApprovalDecision::Allow,
            "allow_session" => ApprovalDecision::AllowSession,
            "allow_prefix" => ApprovalDecision::AllowPrefix,
            "deny" => ApprovalDecision::Deny,
            _ => {
                return Err(FfiError::Invalid(format!(
                    "invalid approval decision: {decision_text}"
                )));
            }
        };
        Ok(holder.session.respond_approval(&approval_id, decision)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_respond_permissions(
    handle: u64,
    request_id_ptr: *const c_char,
    response_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        let request_id = read_c_string(request_id_ptr)?;
        let response = read_required_json(response_ptr)?;
        let permissions = response
            .get("permissions")
            .cloned()
            .map(serde_json::from_value::<RequestPermissionProfile>)
            .transpose()
            .map_err(|error| FfiError::Invalid(format!("invalid permissions: {error}")))?
            .unwrap_or_default();
        let scope = response
            .get("scope")
            .cloned()
            .map(serde_json::from_value::<PermissionGrantScope>)
            .transpose()
            .map_err(|error| FfiError::Invalid(format!("invalid scope: {error}")))?
            .unwrap_or_default();
        let strict_auto_review = response
            .get("strict_auto_review")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok(holder.session.respond_permissions(
            &request_id,
            permissions,
            scope,
            strict_auto_review,
        )?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_fork(handle: u64) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        let session_id = holder.session.fork_session_id()?;
        Ok(json!({"session_id": session_id}))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_snapshot(handle: u64) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        Ok(snapshot_json(&holder.session))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_set_model(
    handle: u64,
    provider_ptr: *const c_char,
    model_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        holder.session.set_model(
            read_optional_c_string(provider_ptr)?,
            read_optional_c_string(model_ptr)?,
        );
        Ok(json!(true))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_set_agent(
    handle: u64,
    agent_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        holder.session.set_agent(read_optional_c_string(agent_ptr)?);
        Ok(json!(true))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_set_quality(
    handle: u64,
    quality_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        holder
            .session
            .set_quality(read_optional_c_string(quality_ptr)?);
        Ok(json!(true))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_set_reasoning_effort(
    handle: u64,
    effort_ptr: *const c_char,
) -> *mut c_char {
    ffi_call(|| {
        let holder = get_session(handle)?;
        holder
            .session
            .set_reasoning_effort(read_optional_c_string(effort_ptr)?);
        Ok(json!(true))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_session_dispose(handle: u64) -> *mut c_char {
    ffi_call(|| {
        session_map()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&handle);
        Ok(json!(true))
    })
}
