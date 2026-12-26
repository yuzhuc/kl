use super::ffi_call;
use super::handles::{CoreHandle, cancel_flag, core_map, get_core, insert_core};
use super::options::parse_client_options;
use super::{read_c_string, read_optional_c_string, read_optional_json};
use crate::client::{
    connect, connect_or_start, handshake, locate_core, normalize_fingerprint, parse_tcp,
    resolve_endpoint, start_stdio,
};
use serde_json::json;
use std::ffi::c_char;
use std::path::Path;
use std::sync::mpsc;
#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_core_start(options_ptr: *const c_char) -> *mut c_char {
    ffi_call(|| {
        let options = parse_client_options(options_ptr)?;
        let (event_tx, _event_rx) = mpsc::channel();
        let rpc = start_stdio(&options, event_tx)?;
        let handle = insert_core(CoreHandle { rpc, options });
        Ok(json!({"handle": handle}))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_core_connect(options_ptr: *const c_char) -> *mut c_char {
    ffi_call(|| {
        let options = parse_client_options(options_ptr)?;
        let (event_tx, _event_rx) = mpsc::channel();
        let rpc = connect(&options, event_tx)?;
        handshake(&rpc, &options)?;
        let handle = insert_core(CoreHandle { rpc, options });
        Ok(json!({"handle": handle}))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_core_connect_or_start(options_ptr: *const c_char) -> *mut c_char {
    ffi_call(|| {
        let options = parse_client_options(options_ptr)?;
        let (event_tx, _event_rx) = mpsc::channel();
        let (rpc, server_mode) = connect_or_start(&options, event_tx)?;
        handshake(&rpc, &options)?;
        let handle = insert_core(CoreHandle { rpc, options });
        Ok(json!({"handle": handle, "server_mode": server_mode}))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_core_request(
    handle: u64,
    method_ptr: *const c_char,
    params_ptr: *const c_char,
    cancel_handle: u64,
) -> *mut c_char {
    ffi_call(|| {
        let core = get_core(handle)?;
        let method = read_c_string(method_ptr)?;
        let params = read_optional_json(params_ptr)?;
        let cancel = cancel_flag(cancel_handle);
        let result = core
            .rpc
            .request_cancellable(&method, params, cancel.as_deref())?;
        Ok(result)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_core_handshake(handle: u64) -> *mut c_char {
    ffi_call(|| {
        let core = get_core(handle)?;
        let info = handshake(&core.rpc, &core.options)?;
        Ok(json!({
            "server_name": info.server_name,
            "server_version": info.server_version,
            "protocol_version": info.protocol_version,
            "features": info.features
        }))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_core_resolve_endpoint(options_ptr: *const c_char) -> *mut c_char {
    ffi_call(|| {
        let options = parse_client_options(options_ptr)?;
        Ok(json!(resolve_endpoint(&options)))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_core_locate(explicit_ptr: *const c_char) -> *mut c_char {
    ffi_call(|| {
        let explicit = read_optional_c_string(explicit_ptr)?;
        let path = locate_core(explicit.as_deref().map(Path::new))?;
        Ok(json!(path.to_string_lossy()))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_endpoint_parse(endpoint_ptr: *const c_char) -> *mut c_char {
    ffi_call(|| {
        let endpoint = read_c_string(endpoint_ptr)?;
        Ok(match parse_tcp(&endpoint) {
            Some(parsed) => json!({
                "tcp": true,
                "host": parsed.host,
                "port": parsed.port,
                "tls": parsed.tls
            }),
            None => json!({"tcp": false}),
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_normalize_fingerprint(fingerprint_ptr: *const c_char) -> *mut c_char {
    ffi_call(|| {
        let fingerprint = read_c_string(fingerprint_ptr)?;
        Ok(json!(normalize_fingerprint(&fingerprint)))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_core_dispose(handle: u64) -> *mut c_char {
    ffi_call(|| {
        core_map()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&handle);
        Ok(json!(true))
    })
}
