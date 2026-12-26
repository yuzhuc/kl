//! Startup phase tracking for the initial session handshake.

use std::cell::Cell;
use std::time::Duration;

/// Keep the loading mark visible long enough to read after the local RPCs finish.
pub const MIN_VISIBLE: Duration = Duration::from_millis(800);

#[derive(Clone, Debug)]
pub struct StartupState {
    status_loaded: Cell<bool>,
    history_loaded: Cell<bool>,
    loading: Cell<bool>,
    visible_since: Cell<Option<Duration>>,
}

impl StartupState {
    pub fn new() -> Self {
        Self {
            status_loaded: Cell::new(false),
            history_loaded: Cell::new(false),
            loading: Cell::new(true),
            visible_since: Cell::new(None),
        }
    }

    pub fn begin(&self) {
        self.status_loaded.set(false);
        self.history_loaded.set(false);
        self.loading.set(true);
        self.visible_since.set(None);
    }

    pub fn mark_status_loaded(&self) {
        self.status_loaded.set(true);
    }

    pub fn mark_history_loaded(&self) {
        self.history_loaded.set(true);
    }

    pub fn finish(&self) {
        self.loading.set(false);
        self.visible_since.set(None);
    }

    pub fn is_loading(&self, now: Duration) -> bool {
        if !self.loading.get() {
            return false;
        }
        let since = self.visible_since.get().unwrap_or_else(|| {
            self.visible_since.set(Some(now));
            now
        });
        if self.status_loaded.get()
            && self.history_loaded.get()
            && now.saturating_sub(since) >= MIN_VISIBLE
        {
            self.loading.set(false);
            return false;
        }
        true
    }

    pub fn wake_deadline(&self, now: Duration) -> Option<Duration> {
        if !self.loading.get() || !self.status_loaded.get() || !self.history_loaded.get() {
            return None;
        }
        let deadline = self.visible_since.get()? + MIN_VISIBLE;
        (deadline > now).then_some(deadline)
    }
}

impl Default for StartupState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_waits_for_both_initial_requests() {
        let startup = StartupState::new();
        assert!(startup.is_loading(Duration::ZERO));
        startup.mark_status_loaded();
        assert!(startup.is_loading(Duration::from_secs(2)));
        startup.mark_history_loaded();
        assert!(!startup.is_loading(Duration::from_secs(2)));
    }

    #[test]
    fn loading_keeps_a_short_visible_window_when_rpcs_finish_early() {
        let startup = StartupState::new();
        startup.mark_status_loaded();
        startup.mark_history_loaded();
        assert!(startup.is_loading(Duration::from_millis(100)));
        assert_eq!(
            startup.wake_deadline(Duration::from_millis(100)),
            Some(Duration::from_millis(900))
        );
        assert!(startup.is_loading(Duration::from_millis(899)));
        assert!(!startup.is_loading(Duration::from_millis(900)));
    }
}
