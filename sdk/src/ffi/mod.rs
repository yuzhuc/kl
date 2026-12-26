mod core;
mod events;
mod handles;
mod options;
mod session;

#[cfg(test)]
mod tests;

pub use core::*;
pub use handles::{
    kl_sdk_ffi_cancel_free, kl_sdk_ffi_cancel_new, kl_sdk_ffi_cancel_set, kl_sdk_ffi_free_string,
};
pub use session::*;

use crate::client::ClientError;
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
enum FfiError {
    Client(ClientError),
    Invalid(String),
    NotSupported(String),
}

impl From<ClientError> for FfiError {
    fn from(error: ClientError) -> Self {
        Self::Client(error)
    }
}

fn to_c_string(text: String) -> *mut c_char {
    let text = text.replace('\0', "");
    CString::new(text)
        .unwrap_or_else(|_| CString::new("{}").expect("static JSON is valid"))
        .into_raw()
}

fn ffi_call<F>(operation: F) -> *mut c_char
where
    F: FnOnce() -> Result<Value, FfiError>,
{
    let value = match catch_unwind(AssertUnwindSafe(operation)) {
        Ok(Ok(value)) => json!({"ok": true, "result": value}),
        Ok(Err(error)) => ffi_error(error),
        Err(_) => {
            json!({"ok": false, "error": {"kind": "internal", "message": "Rust SDK panicked"}})
        }
    };
    to_c_string(value.to_string())
}

fn ffi_error(error: FfiError) -> Value {
    match error {
        FfiError::Invalid(message) => {
            json!({"ok": false, "error": {"kind": "invalid", "message": message}})
        }
        FfiError::NotSupported(message) => {
            json!({"ok": false, "error": {"kind": "not_supported", "message": message}})
        }
        FfiError::Client(error) => match error {
            ClientError::Io(message) => {
                let kind = if message.starts_with("could not find ") {
                    "file_not_found"
                } else {
                    "io"
                };
                json!({"ok": false, "error": {"kind": kind, "message": message}})
            }
            ClientError::Rpc {
                code,
                message,
                data,
            } => json!({
                "ok": false,
                "error": {"kind": "rpc", "code": code, "message": message, "data": data}
            }),
            ClientError::Config(message) => {
                json!({"ok": false, "error": {"kind": "config", "message": message}})
            }
            ClientError::Json(error) => {
                json!({"ok": false, "error": {"kind": "json", "message": error.to_string()}})
            }
            ClientError::Cancelled => {
                json!({"ok": false, "error": {"kind": "cancelled", "message": "request cancelled"}})
            }
        },
    }
}

fn read_c_string(ptr: *const c_char) -> Result<String, FfiError> {
    if ptr.is_null() {
        return Err(FfiError::Invalid("null string pointer".to_owned()));
    }
    let value = unsafe { CStr::from_ptr(ptr) };
    value
        .to_str()
        .map(str::to_owned)
        .map_err(|error| FfiError::Invalid(format!("invalid UTF-8: {error}")))
}

fn read_optional_c_string(ptr: *const c_char) -> Result<Option<String>, FfiError> {
    if ptr.is_null() {
        return Ok(None);
    }
    let value = read_c_string(ptr)?;
    let value = value.trim();
    Ok((!value.is_empty()).then(|| value.to_owned()))
}

fn read_required_json(ptr: *const c_char) -> Result<Value, FfiError> {
    let text = read_c_string(ptr)?;
    serde_json::from_str(&text).map_err(|error| FfiError::Invalid(format!("invalid JSON: {error}")))
}

fn read_optional_json(ptr: *const c_char) -> Result<Option<Value>, FfiError> {
    if ptr.is_null() {
        return Ok(None);
    }
    let text = read_c_string(ptr)?;
    let text = text.trim();
    if text.is_empty() || text == "null" {
        return Ok(None);
    }
    serde_json::from_str(text)
        .map(Some)
        .map_err(|error| FfiError::Invalid(format!("invalid JSON: {error}")))
}
