use super::FfiError;
use crate::client::{ClientOptions, RpcClient};
use crate::session::SessionClient;
use std::collections::HashMap;
use std::ffi::{CString, c_char};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
pub(super) struct CoreHandle {
    pub(super) rpc: Arc<RpcClient>,
    pub(super) options: ClientOptions,
}

pub(super) struct SessionHandle {
    pub(super) session: Arc<SessionClient>,
    pub(super) verbose: bool,
}

static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);
static CORE_HANDLES: OnceLock<Mutex<HashMap<u64, Arc<CoreHandle>>>> = OnceLock::new();
static SESSION_HANDLES: OnceLock<Mutex<HashMap<u64, Arc<SessionHandle>>>> = OnceLock::new();
static CANCEL_FLAGS: OnceLock<Mutex<HashMap<u64, Arc<AtomicBool>>>> = OnceLock::new();

fn next_handle() -> u64 {
    NEXT_HANDLE.fetch_add(1, Ordering::Relaxed)
}

pub(super) fn core_map() -> &'static Mutex<HashMap<u64, Arc<CoreHandle>>> {
    CORE_HANDLES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn session_map() -> &'static Mutex<HashMap<u64, Arc<SessionHandle>>> {
    SESSION_HANDLES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cancel_map() -> &'static Mutex<HashMap<u64, Arc<AtomicBool>>> {
    CANCEL_FLAGS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn get_core(handle: u64) -> Result<Arc<CoreHandle>, FfiError> {
    core_map()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&handle)
        .cloned()
        .ok_or_else(|| FfiError::Invalid(format!("unknown core handle {handle}")))
}

pub(super) fn get_session(handle: u64) -> Result<Arc<SessionHandle>, FfiError> {
    session_map()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&handle)
        .cloned()
        .ok_or_else(|| FfiError::Invalid(format!("unknown session handle {handle}")))
}

pub(super) fn cancel_flag(handle: u64) -> Option<Arc<AtomicBool>> {
    if handle == 0 {
        return None;
    }
    cancel_map()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&handle)
        .cloned()
}

pub(super) fn insert_core(handle: CoreHandle) -> u64 {
    let id = next_handle();
    core_map()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(id, Arc::new(handle));
    id
}

pub(super) fn insert_session(handle: SessionHandle) -> u64 {
    let id = next_handle();
    session_map()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(id, Arc::new(handle));
    id
}

/// # Safety
///
/// `ptr` must be a live string returned by this SDK, or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kl_sdk_ffi_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_cancel_new() -> u64 {
    let id = next_handle();
    cancel_map()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(id, Arc::new(AtomicBool::new(false)));
    id
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_cancel_set(handle: u64) {
    if let Some(flag) = cancel_flag(handle) {
        flag.store(true, Ordering::Relaxed);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kl_sdk_ffi_cancel_free(handle: u64) {
    cancel_map()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(&handle);
}
