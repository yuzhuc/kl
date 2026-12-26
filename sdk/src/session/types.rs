use crate::protocol::{PromptCacheKeyPolicy, SessionKind, StructuredOutputMode};
use serde_json::Value;
use std::path::PathBuf;
#[derive(Debug, Clone, Default)]
pub struct SessionOptions {
    pub session_id: Option<String>,
    pub workspace: Option<PathBuf>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub quality: Option<String>,
    pub agent: Option<String>,
    pub reasoning_effort: Option<String>,
    pub prompt_cache_key: Option<PromptCacheKeyPolicy>,
    pub ephemeral: bool,
    pub skip_initial_replay: bool,
}

#[derive(Debug, Clone)]
pub struct SessionSnapshot {
    pub session_id: String,
    pub workspace: String,
    pub provider: String,
    pub model: String,
    pub message_count: usize,
    pub turn_state: String,
    pub name: Option<String>,
    pub kind: SessionKind,
    pub parent_session_id: Option<String>,
}

#[derive(Debug)]
pub enum EventPoll {
    Event(Value),
    Timeout,
    Closed,
}

#[derive(Debug, Clone)]
pub struct TurnStarted {
    pub turn_id: String,
    pub provider: String,
    pub model: String,
    pub structured_output_mode: Option<StructuredOutputMode>,
}
