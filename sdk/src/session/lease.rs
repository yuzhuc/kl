use super::SessionClient;
use crate::client::ClientError;
use crate::protocol::{SESSION_BUSY, methods};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const LEASE_RENEWAL_INTERVAL: Duration = Duration::from_secs(60);

impl SessionClient {
    pub fn try_take_write_lease(&self) -> Result<bool, ClientError> {
        self.try_acquire_lease()
    }

    pub(super) fn ensure_writer(&self) -> Result<(), ClientError> {
        if !self.is_server_mode() {
            return Ok(());
        }
        if self.is_writer() {
            return Ok(());
        }
        if self.try_acquire_lease()? {
            Ok(())
        } else {
            Err(ClientError::Config(
                "session is read-only: another client holds the write lease".to_owned(),
            ))
        }
    }

    pub(super) fn try_acquire_lease(&self) -> Result<bool, ClientError> {
        let (rpc, inner_server_mode, session_id) = {
            let inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
            (
                inner.rpc.clone(),
                inner.server_mode,
                inner.snapshot.session_id.clone(),
            )
        };
        if !inner_server_mode {
            self.inner
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .writer = true;
            return Ok(true);
        }
        match rpc.request(
            methods::SESSION_LEASE,
            Some(json!({"session_id": session_id})),
        ) {
            Ok(_) => {
                self.inner
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .writer = true;
                self.start_lease_renewal(rpc, session_id);
                Ok(true)
            }
            Err(ClientError::Rpc { code, .. }) if code == SESSION_BUSY => {
                self.inner
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .writer = false;
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    fn start_lease_renewal(&self, rpc: Arc<crate::client::RpcClient>, session_id: String) {
        self.stop_lease_renewal();
        let stop = Arc::new(AtomicBool::new(false));
        *self
            .lease_stop
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(stop.clone());
        std::thread::spawn(move || {
            loop {
                for _ in 0..(LEASE_RENEWAL_INTERVAL.as_millis() / 100) as usize {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if rpc
                    .request(
                        methods::SESSION_LEASE,
                        Some(json!({"session_id": session_id})),
                    )
                    .is_err()
                {
                    return;
                }
            }
        });
    }

    pub(super) fn stop_lease_renewal(&self) {
        if let Some(stop) = self
            .lease_stop
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            stop.store(true, Ordering::Relaxed);
        }
    }
}
