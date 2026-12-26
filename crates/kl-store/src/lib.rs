//! Session persistence in a Codex-style home layout:
//! `sessions/YYYY/MM/DD/rollout-<stamp>-<id>.jsonl` files (meta line, event
//! lines, optional state line), plus `session_index.jsonl` and `history.jsonl`
//! at the home root.

use chrono::{SecondsFormat, Utc};
use kl_protocol::{
    AttachmentKind, AttachmentRef, CoreEvent, PromptCacheKeyPolicy, PromptHistoryEntry, QueuedTurn,
    RequestPermissionProfile, SessionGoal, SessionKind,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const EVENT_SCHEMA_VERSION: u32 = 1;
pub const TURN_STATE_IDLE: &str = "idle";
pub const TURN_STATE_WORKING: &str = "working";
pub const TURN_STATE_WAITING_APPROVAL: &str = "waiting_approval";
pub const TURN_STATE_WAITING_INPUT: &str = "waiting_input";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionMeta {
    pub id: String,
    pub workspace: String,
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub message_count: usize,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
    #[serde(default = "default_turn_state")]
    pub turn_state: String,
    #[serde(default, skip_serializing_if = "SessionKind::is_main")]
    pub kind: SessionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "PromptCacheKeyPolicy::is_session_derived"
    )]
    pub prompt_cache_key: PromptCacheKeyPolicy,
}

#[derive(Debug, Clone)]
pub struct SessionData {
    pub meta: SessionMeta,
    pub messages: Vec<Value>,
    /// Index of the first message in the active model context window. The
    /// messages before it remain in the session history and rollout.
    pub context_start: usize,
    pub approval_rules: Vec<String>,
    pub queued_turns: Vec<QueuedTurn>,
    pub goal: Option<SessionGoal>,
    pub discovered_tools: Vec<String>,
    pub permission_grants: Vec<RequestPermissionProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredEvent {
    pub seq: u64,
    pub at: String,
    #[serde(default = "default_event_schema_version")]
    pub schema_version: u32,
    pub event: CoreEvent,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("session not found: {0}")]
    NotFound(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("invalid session name")]
    InvalidName,
    #[error("attachment not found: {0}")]
    AttachmentNotFound(String),
    #[error("invalid attachment id: {0}")]
    InvalidAttachment(String),
}

#[derive(Debug, Clone)]
pub struct SessionStore {
    root: PathBuf,
    paths: std::sync::Arc<Mutex<HashMap<String, PathBuf>>>,
    sequences: std::sync::Arc<Mutex<HashMap<String, u64>>>,
    ephemeral: std::sync::Arc<Mutex<HashMap<String, SessionData>>>,
    ephemeral_events: std::sync::Arc<Mutex<HashMap<String, Vec<StoredEvent>>>>,
    ephemeral_attachments:
        std::sync::Arc<Mutex<HashMap<(String, String), (AttachmentRef, Vec<u8>)>>>,
    // Serializes every rollout write and the read half of read-modify-write.
    // While held, nested lock order is sequences -> paths.
    lock: std::sync::Arc<Mutex<()>>,
}

#[derive(Debug, Default)]
struct RolloutContent {
    meta: Option<SessionMeta>,
    events: Vec<StoredEvent>,
    state: Option<RolloutState>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RolloutState {
    /// Highest event seq the persisted projection covers.
    #[serde(default)]
    through_seq: u64,
    #[serde(default)]
    messages: Vec<Value>,
    #[serde(default)]
    context_start: usize,
    #[serde(default)]
    approval_rules: Vec<String>,
    #[serde(default)]
    queued_turns: Vec<QueuedTurn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    goal: Option<SessionGoal>,
    #[serde(default)]
    discovered_tools: Vec<String>,
    #[serde(default)]
    permission_grants: Vec<RequestPermissionProfile>,
}

impl SessionStore {
    pub fn new(root: impl AsRef<Path>) -> Result<Self, StoreError> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root)?;
        let store = Self {
            root,
            paths: std::sync::Arc::new(Mutex::new(HashMap::new())),
            sequences: std::sync::Arc::new(Mutex::new(HashMap::new())),
            ephemeral: std::sync::Arc::new(Mutex::new(HashMap::new())),
            ephemeral_events: std::sync::Arc::new(Mutex::new(HashMap::new())),
            ephemeral_attachments: std::sync::Arc::new(Mutex::new(HashMap::new())),
            lock: std::sync::Arc::new(Mutex::new(())),
        };
        fs::create_dir_all(store.sessions_root())?;
        fs::create_dir_all(store.archived_root())?;
        store.migrate_legacy()?;
        Ok(store)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn write_guard(&self) -> std::sync::MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn sessions_root(&self) -> PathBuf {
        self.root.join("sessions")
    }

    fn archived_root(&self) -> PathBuf {
        self.root.join("archived_sessions")
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("session_index.jsonl")
    }

    fn history_path(&self) -> PathBuf {
        self.root.join("history.jsonl")
    }

    pub fn create(
        &self,
        workspace: &str,
        provider: &str,
        model: &str,
        reasoning_effort: &str,
    ) -> Result<SessionData, StoreError> {
        self.create_with_prompt_cache_key(
            workspace,
            provider,
            model,
            reasoning_effort,
            PromptCacheKeyPolicy::SessionDerived,
        )
    }

    pub fn create_with_prompt_cache_key(
        &self,
        workspace: &str,
        provider: &str,
        model: &str,
        reasoning_effort: &str,
        prompt_cache_key: PromptCacheKeyPolicy,
    ) -> Result<SessionData, StoreError> {
        self.create_record(
            workspace,
            provider,
            model,
            reasoning_effort,
            SessionKind::Main,
            None,
            None,
            false,
            prompt_cache_key,
        )
    }

    pub fn create_ephemeral(
        &self,
        workspace: &str,
        provider: &str,
        model: &str,
        reasoning_effort: &str,
    ) -> Result<SessionData, StoreError> {
        self.create_ephemeral_with_prompt_cache_key(
            workspace,
            provider,
            model,
            reasoning_effort,
            PromptCacheKeyPolicy::SessionDerived,
        )
    }

    pub fn create_ephemeral_with_prompt_cache_key(
        &self,
        workspace: &str,
        provider: &str,
        model: &str,
        reasoning_effort: &str,
        prompt_cache_key: PromptCacheKeyPolicy,
    ) -> Result<SessionData, StoreError> {
        self.create_record(
            workspace,
            provider,
            model,
            reasoning_effort,
            SessionKind::Main,
            None,
            None,
            true,
            prompt_cache_key,
        )
    }

    pub fn create_subagent(
        &self,
        parent_session_id: &str,
        workspace: &str,
        provider: &str,
        model: &str,
        reasoning_effort: &str,
        name: Option<&str>,
    ) -> Result<SessionData, StoreError> {
        let name = name.map(str::trim);
        if name.is_some_and(|name| name.is_empty() || name.chars().count() > 160) {
            return Err(StoreError::InvalidName);
        }
        self.create_record(
            workspace,
            provider,
            model,
            reasoning_effort,
            SessionKind::Subagent,
            Some(parent_session_id.to_owned()),
            name,
            false,
            PromptCacheKeyPolicy::SessionDerived,
        )
    }

    pub fn create_side(
        &self,
        parent_session_id: &str,
        workspace: &str,
        provider: &str,
        model: &str,
        reasoning_effort: &str,
    ) -> Result<SessionData, StoreError> {
        self.create_record(
            workspace,
            provider,
            model,
            reasoning_effort,
            SessionKind::Side,
            Some(parent_session_id.to_owned()),
            None,
            false,
            PromptCacheKeyPolicy::SessionDerived,
        )
    }

    fn create_record(
        &self,
        workspace: &str,
        provider: &str,
        model: &str,
        reasoning_effort: &str,
        kind: SessionKind,
        parent_session_id: Option<String>,
        name: Option<&str>,
        ephemeral: bool,
        prompt_cache_key: PromptCacheKeyPolicy,
    ) -> Result<SessionData, StoreError> {
        let _guard = self.write_guard();
        let now = now();
        let data = SessionData {
            meta: SessionMeta {
                id: uuid::Uuid::new_v4().to_string(),
                workspace: workspace.to_owned(),
                provider: provider.to_owned(),
                model: model.to_owned(),
                reasoning_effort: Some(reasoning_effort.to_owned()),
                name: name.map(str::to_owned),
                created_at: now.clone(),
                updated_at: now,
                message_count: 0,
                pinned: false,
                hidden: false,
                status: Some("ready".to_owned()),
                task: None,
                prompt: None,
                last_message: None,
                turn_state: default_turn_state(),
                kind,
                parent_session_id,
                prompt_cache_key,
            },
            messages: Vec::new(),
            context_start: 0,
            approval_rules: Vec::new(),
            queued_turns: Vec::new(),
            goal: None,
            discovered_tools: Vec::new(),
            permission_grants: Vec::new(),
        };
        if ephemeral {
            self.ephemeral
                .lock()
                .unwrap()
                .insert(data.meta.id.clone(), data.clone());
            self.remember_seq(&data.meta.id, 0);
            return Ok(data);
        }
        let path = self.rollout_path(&data.meta);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut bytes = serde_json::to_vec(&serde_json::json!({
            "type": "meta",
            "meta": &data.meta,
        }))?;
        bytes.push(b'\n');
        fs::write(&path, bytes)?;
        self.paths
            .lock()
            .unwrap()
            .insert(data.meta.id.clone(), path);
        self.remember_seq(&data.meta.id, 0);
        self.append_index(&data.meta)?;
        Ok(data)
    }

    pub fn stored_path(&self, id: &str) -> Result<PathBuf, StoreError> {
        if self.ephemeral.lock().unwrap().contains_key(id) {
            return Err(StoreError::NotFound(id.to_owned()));
        }
        self.resolve_path(id)
            .ok_or_else(|| StoreError::NotFound(id.to_owned()))
    }

    pub fn is_ephemeral(&self, id: &str) -> bool {
        self.ephemeral.lock().unwrap().contains_key(id)
    }

    pub fn load(&self, id: &str) -> Result<SessionData, StoreError> {
        let _guard = self.write_guard();
        self.load_unlocked(id)
    }

    fn load_unlocked(&self, id: &str) -> Result<SessionData, StoreError> {
        if let Some(data) = self.ephemeral.lock().unwrap().get(id).cloned() {
            return Ok(data);
        }
        let path = self
            .resolve_path(id)
            .ok_or_else(|| StoreError::NotFound(id.to_owned()))?;
        let content = read_rollout(&path)?;
        let last_seq = content
            .events
            .iter()
            .map(|event| event.seq)
            .chain(content.state.as_ref().map(|state| state.through_seq))
            .max()
            .unwrap_or(0);
        self.remember_seq(id, last_seq);
        let meta = content
            .meta
            .ok_or_else(|| StoreError::NotFound(id.to_owned()))?;
        // The snapshot is authoritative; only replay the events it does not cover.
        let (
            messages,
            context_start,
            approval_rules,
            queued_turns,
            goal,
            discovered_tools,
            permission_grants,
        ) = match content.state {
            Some(state) => {
                let newer: Vec<StoredEvent> = content
                    .events
                    .iter()
                    .filter(|event| event.seq > state.through_seq)
                    .cloned()
                    .collect();
                let mut messages = state.messages;
                // Compaction saves its state before emitting the event, so the
                // summary may already be in the snapshot.
                for message in project_messages(&newer) {
                    // The snapshot already holds the compaction summary; equal
                    // assistant/tool text is legitimate and must be kept.
                    if message.get("role").and_then(Value::as_str) == Some("system")
                        && messages.contains(&message)
                    {
                        continue;
                    }
                    messages.push(message);
                }
                (
                    messages,
                    state.context_start,
                    state.approval_rules,
                    state.queued_turns,
                    state.goal,
                    state.discovered_tools,
                    state.permission_grants,
                )
            }
            None => (
                project_messages(&content.events),
                0,
                Vec::new(),
                Vec::new(),
                None,
                Vec::new(),
                Vec::new(),
            ),
        };
        let context_start = context_start.min(messages.len());
        Ok(SessionData {
            meta,
            messages,
            context_start,
            approval_rules,
            queued_turns,
            goal,
            discovered_tools,
            permission_grants,
        })
    }

    pub fn list(&self) -> Result<Vec<SessionMeta>, StoreError> {
        let mut sessions = Vec::new();
        collect_meta(&self.sessions_root(), &mut sessions)?;
        sessions.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
        Ok(sessions)
    }

    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        let _guard = self.write_guard();
        if self.ephemeral.lock().unwrap().remove(id).is_some() {
            self.ephemeral_events.lock().unwrap().remove(id);
            self.ephemeral_attachments
                .lock()
                .unwrap()
                .retain(|(session_id, _), _| session_id != id);
            self.sequences.lock().unwrap().remove(id);
            return Ok(());
        }
        let id = uuid::Uuid::parse_str(id).map_err(|_| StoreError::NotFound(id.to_owned()))?;
        let id = id.to_string();
        let path = self
            .resolve_path(&id)
            .ok_or_else(|| StoreError::NotFound(id.clone()))?;
        fs::remove_file(path)?;
        self.paths.lock().unwrap().remove(&id);
        self.sequences.lock().unwrap().remove(&id);
        // Attachments belong to their session, so they go with it.
        let _ = fs::remove_dir_all(self.root.join("attachments").join(&id));
        Ok(())
    }

    pub fn put_attachment(
        &self,
        session_id: &str,
        name: &str,
        media_type: &str,
        kind: AttachmentKind,
        bytes: &[u8],
    ) -> Result<AttachmentRef, StoreError> {
        let _guard = self.write_guard();
        let ephemeral = self.ephemeral.lock().unwrap().contains_key(session_id);
        if !ephemeral && self.resolve_path(session_id).is_none() {
            return Err(StoreError::NotFound(session_id.to_owned()));
        }
        let attachment_id = uuid::Uuid::new_v4().to_string();
        let attachment = AttachmentRef {
            attachment_id: attachment_id.clone(),
            kind,
            name: name.to_owned(),
            media_type: media_type.to_owned(),
            byte_len: bytes.len() as u64,
        };
        if ephemeral {
            self.ephemeral_attachments.lock().unwrap().insert(
                (session_id.to_owned(), attachment_id),
                (attachment.clone(), bytes.to_vec()),
            );
            return Ok(attachment);
        }
        let directory = self.root.join("attachments").join(session_id);
        fs::create_dir_all(&directory)?;
        fs::write(
            directory.join(format!("{attachment_id}.json")),
            serde_json::to_vec(&attachment)?,
        )?;
        fs::write(directory.join(format!("{attachment_id}.bin")), bytes)?;
        Ok(attachment)
    }

    pub fn read_attachment(
        &self,
        session_id: &str,
        attachment_id: &str,
    ) -> Result<(AttachmentRef, Vec<u8>), StoreError> {
        let id = uuid::Uuid::parse_str(attachment_id)
            .map_err(|_| StoreError::InvalidAttachment(attachment_id.to_owned()))?
            .to_string();
        if self.ephemeral.lock().unwrap().contains_key(session_id) {
            return self
                .ephemeral_attachments
                .lock()
                .unwrap()
                .get(&(session_id.to_owned(), id))
                .map(|(reference, bytes)| (reference.clone(), bytes.clone()))
                .ok_or_else(|| StoreError::AttachmentNotFound(attachment_id.to_owned()));
        }
        if self.resolve_path(session_id).is_none() {
            return Err(StoreError::NotFound(session_id.to_owned()));
        }
        let directory = self.root.join("attachments").join(session_id);
        let metadata_path = directory.join(format!("{id}.json"));
        let bytes_path = directory.join(format!("{id}.bin"));
        let metadata = fs::read(&metadata_path)
            .map_err(|_| StoreError::AttachmentNotFound(attachment_id.to_owned()))?;
        let attachment: AttachmentRef = serde_json::from_slice(&metadata)?;
        let bytes = fs::read(&bytes_path)
            .map_err(|_| StoreError::AttachmentNotFound(attachment_id.to_owned()))?;
        Ok((attachment, bytes))
    }

    pub fn copy_attachments(
        &self,
        source_session: &str,
        target_session: &str,
    ) -> Result<(), StoreError> {
        let target_ephemeral = self.ephemeral.lock().unwrap().contains_key(target_session);
        let memory = self
            .ephemeral_attachments
            .lock()
            .unwrap()
            .iter()
            .filter(|((session_id, _), _)| session_id == source_session)
            .map(|((_, attachment_id), (reference, bytes))| {
                (attachment_id.clone(), reference.clone(), bytes.clone())
            })
            .collect::<Vec<_>>();
        if !memory.is_empty() && target_ephemeral {
            let mut target = self.ephemeral_attachments.lock().unwrap();
            for (attachment_id, reference, bytes) in memory.iter().cloned() {
                target.insert(
                    (target_session.to_owned(), attachment_id),
                    (reference, bytes),
                );
            }
        } else if !memory.is_empty() {
            let target = self.root.join("attachments").join(target_session);
            fs::create_dir_all(&target)?;
            for (attachment_id, reference, bytes) in memory {
                fs::write(
                    target.join(format!("{attachment_id}.json")),
                    serde_json::to_vec(&reference)?,
                )?;
                fs::write(target.join(format!("{attachment_id}.bin")), bytes)?;
            }
        }
        let source = self.root.join("attachments").join(source_session);
        if source.is_dir() {
            let target = self.root.join("attachments").join(target_session);
            if !target_ephemeral {
                fs::create_dir_all(&target)?;
            }
            for entry in fs::read_dir(&source)? {
                let entry = entry?;
                if entry.path().extension().and_then(|value| value.to_str()) != Some("json") {
                    continue;
                }
                let reference: AttachmentRef = serde_json::from_slice(&fs::read(entry.path())?)?;
                let bytes = fs::read(source.join(format!("{}.bin", reference.attachment_id)))?;
                if target_ephemeral {
                    self.ephemeral_attachments.lock().unwrap().insert(
                        (target_session.to_owned(), reference.attachment_id.clone()),
                        (reference, bytes),
                    );
                } else {
                    fs::write(
                        target.join(format!("{}.json", reference.attachment_id)),
                        serde_json::to_vec(&reference)?,
                    )?;
                    fs::write(
                        target.join(format!("{}.bin", reference.attachment_id)),
                        bytes,
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<SessionMeta, StoreError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 160 {
            return Err(StoreError::InvalidName);
        }
        let _guard = self.write_guard();
        let mut data = self.load_unlocked(id)?;
        data.meta.name = Some(name.to_owned());
        self.save_unlocked(&data)?;
        Ok(self.load_unlocked(id)?.meta)
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<SessionMeta, StoreError> {
        let _guard = self.write_guard();
        let mut data = self.load_unlocked(id)?;
        data.meta.pinned = pinned;
        self.save_unlocked(&data)?;
        Ok(self.load_unlocked(id)?.meta)
    }

    pub fn set_hidden(&self, id: &str, hidden: bool) -> Result<SessionMeta, StoreError> {
        let _guard = self.write_guard();
        let mut data = self.load_unlocked(id)?;
        data.meta.hidden = hidden;
        self.save_unlocked(&data)?;
        Ok(self.load_unlocked(id)?.meta)
    }

    pub fn set_workspace(&self, id: &str, workspace: &str) -> Result<SessionMeta, StoreError> {
        let _guard = self.write_guard();
        let mut data = self.load_unlocked(id)?;
        data.meta.workspace = workspace.to_owned();
        self.save_unlocked(&data)?;
        Ok(self.load_unlocked(id)?.meta)
    }

    /// Moves a session between `sessions/` and `archived_sessions/`.
    pub fn set_archived(&self, id: &str, archived: bool) -> Result<(), StoreError> {
        let _guard = self.write_guard();
        if self.ephemeral.lock().unwrap().contains_key(id) {
            return Ok(());
        }
        let path = self
            .resolve_path(id)
            .ok_or_else(|| StoreError::NotFound(id.to_owned()))?;
        let target = if archived {
            self.archived_root()
                .join(path.file_name().unwrap_or_default())
        } else {
            let meta =
                read_rollout_meta(&path).ok_or_else(|| StoreError::NotFound(id.to_owned()))?;
            self.rollout_path(&meta)
        };
        if path != target {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::rename(&path, &target)?;
            self.paths.lock().unwrap().insert(id.to_owned(), target);
        }
        Ok(())
    }

    pub fn list_archived(&self) -> Result<Vec<SessionMeta>, StoreError> {
        let mut sessions = Vec::new();
        collect_meta(&self.archived_root(), &mut sessions)?;
        sessions.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
        Ok(sessions)
    }

    pub fn save(&self, data: &SessionData) -> Result<(), StoreError> {
        let _guard = self.write_guard();
        self.save_unlocked(data)
    }

    fn save_unlocked(&self, data: &SessionData) -> Result<(), StoreError> {
        {
            let mut ephemeral = self.ephemeral.lock().unwrap();
            if let Some(stored) = ephemeral.get_mut(&data.meta.id) {
                let mut updated = data.clone();
                updated.meta.message_count = updated.messages.len();
                updated.meta.updated_at = now();
                let (task, prompt, last_message) = summarize_messages(&updated.messages);
                updated.meta.task = updated.meta.name.clone().or(task);
                updated.meta.prompt = prompt;
                updated.meta.last_message = last_message;
                *stored = updated;
                return Ok(());
            }
        }
        let path = self
            .resolve_path(&data.meta.id)
            .unwrap_or_else(|| self.rollout_path(&data.meta));
        let existed = path.exists();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let through_seq = if existed {
            self.remembered_seq(&data.meta.id)
                .unwrap_or(read_rollout_last_seq(&path)?)
        } else {
            0
        };
        let mut meta = data.meta.clone();
        meta.message_count = data.messages.len();
        meta.updated_at = now();
        let (task, prompt, last_message) = summarize_messages(&data.messages);
        meta.task = meta.name.clone().or(task);
        meta.prompt = prompt;
        meta.last_message = last_message;
        let mut bytes = serde_json::to_vec(&serde_json::json!({
            "type": "state",
            "through_seq": through_seq,
            "messages": &data.messages,
            "context_start": data.context_start,
            "approval_rules": &data.approval_rules,
            "queued_turns": &data.queued_turns,
            "goal": &data.goal,
            "discovered_tools": &data.discovered_tools,
            "permission_grants": &data.permission_grants,
        }))?;
        bytes.push(b'\n');
        bytes.extend(serde_json::to_vec(&serde_json::json!({
            "type": "meta",
            "meta": &meta,
        }))?);
        bytes.push(b'\n');
        if existed {
            append_rollout(&path, &bytes)?;
        } else {
            write_atomic(&path, &bytes)?;
            self.append_index(&meta)?;
        }
        self.paths
            .lock()
            .unwrap()
            .insert(data.meta.id.clone(), path);
        self.remember_seq(&data.meta.id, through_seq);
        Ok(())
    }

    pub fn set_turn_state(
        &self,
        session_id: &str,
        turn_state: &str,
    ) -> Result<SessionMeta, StoreError> {
        let _guard = self.write_guard();
        let mut data = self.load_unlocked(session_id)?;
        data.meta.turn_state = turn_state.to_owned();
        self.save_unlocked(&data)?;
        Ok(self.load_unlocked(session_id)?.meta)
    }

    pub fn set_status(&self, session_id: &str, status: &str) -> Result<SessionMeta, StoreError> {
        let _guard = self.write_guard();
        let mut data = self.load_unlocked(session_id)?;
        data.meta.status = Some(status.to_owned());
        self.save_unlocked(&data)?;
        Ok(self.load_unlocked(session_id)?.meta)
    }

    pub fn append_event(
        &self,
        session_id: &str,
        seq: u64,
        event: &CoreEvent,
    ) -> Result<(), StoreError> {
        let _guard = self.write_guard();
        if self.ephemeral.lock().unwrap().contains_key(session_id) {
            self.ephemeral_events
                .lock()
                .unwrap()
                .entry(session_id.to_owned())
                .or_default()
                .push(StoredEvent {
                    seq,
                    at: now(),
                    schema_version: EVENT_SCHEMA_VERSION,
                    event: event.clone(),
                });
            self.remember_seq(session_id, seq);
            return Ok(());
        }
        let path = self
            .resolve_path(session_id)
            .ok_or_else(|| StoreError::NotFound(session_id.to_owned()))?;
        let record = EventRecord {
            seq,
            at: now(),
            schema_version: EVENT_SCHEMA_VERSION,
            event,
        };
        let mut line = serde_json::to_vec(&record)?;
        line.push(b'\n');
        // Not `append(true)`: Windows then opens the file without the write
        // access that healing a torn tail needs. The store lock serializes us.
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;
        heal_torn_tail(&mut file, &path)?;
        file.seek(SeekFrom::End(0))?;
        file.write_all(&line)?;
        file.flush()?;
        if let CoreEvent::UserMessage { text, .. } = event {
            self.append_history(session_id, text)?;
        }
        self.remember_seq(session_id, seq);
        Ok(())
    }

    pub fn read_events(&self, session_id: &str) -> Result<Vec<StoredEvent>, StoreError> {
        let _guard = self.write_guard();
        if let Some(events) = self
            .ephemeral_events
            .lock()
            .unwrap()
            .get(session_id)
            .cloned()
        {
            return Ok(events);
        }
        match self.resolve_path(session_id) {
            Some(path) => Ok(read_rollout(&path)?.events),
            None => Ok(Vec::new()),
        }
    }

    pub fn search_history(
        &self,
        query: &str,
        cursor: usize,
        limit: usize,
    ) -> Result<(Vec<PromptHistoryEntry>, Option<usize>), StoreError> {
        let _guard = self.write_guard();
        let bytes = match fs::read(self.history_path()) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok((Vec::new(), None));
            }
            Err(error) => return Err(error.into()),
        };
        let query = query.trim().to_lowercase();
        let mut entries = Vec::new();
        for line in bytes.split(|byte| *byte == b'\n') {
            if line.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_slice::<Value>(line) else {
                continue;
            };
            let Some(text) = value.get("text").and_then(Value::as_str) else {
                continue;
            };
            if !query.is_empty() && !text.to_lowercase().contains(&query) {
                continue;
            }
            let timestamp = value
                .get("ts")
                .and_then(Value::as_i64)
                .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
                .map(|value| value.to_rfc3339_opts(SecondsFormat::Secs, true));
            entries.push(PromptHistoryEntry {
                session_id: value
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                text: text.to_owned(),
                timestamp,
            });
        }
        entries.reverse();
        let start = cursor.min(entries.len());
        let page_len = limit.max(1);
        let end = start.saturating_add(page_len).min(entries.len());
        let page = entries[start..end].to_vec();
        let next_cursor = (end < entries.len()).then_some(end);
        Ok((page, next_cursor))
    }

    pub fn project_messages(&self, session_id: &str) -> Result<Vec<Value>, StoreError> {
        let events = self.read_events(session_id)?;
        Ok(project_messages(&events))
    }

    pub fn last_seq(&self, session_id: &str) -> Result<u64, StoreError> {
        let _guard = self.write_guard();
        if let Some(seq) = self.remembered_seq(session_id) {
            return Ok(seq);
        }
        match self.resolve_path(session_id) {
            Some(path) => {
                let seq = read_rollout(&path)?
                    .events
                    .iter()
                    .map(|event| event.seq)
                    .max()
                    .unwrap_or(0);
                self.remember_seq(session_id, seq);
                Ok(seq)
            }
            None => Ok(0),
        }
    }

    fn remembered_seq(&self, id: &str) -> Option<u64> {
        self.sequences.lock().unwrap().get(id).copied()
    }

    fn remember_seq(&self, id: &str, seq: u64) {
        let mut sequences = self.sequences.lock().unwrap();
        let current = sequences.entry(id.to_owned()).or_insert(0);
        *current = (*current).max(seq);
    }

    fn rollout_path(&self, meta: &SessionMeta) -> PathBuf {
        let created = meta.created_at.as_str();
        let date = created.get(0..10).unwrap_or("1970-01-01");
        let stamp = created
            .get(0..19)
            .unwrap_or("1970-01-01T00-00-00")
            .replace(':', "-");
        let mut directory = self.sessions_root();
        for part in date.split('-') {
            directory = directory.join(part);
        }
        directory.join(format!("rollout-{stamp}-{}.jsonl", meta.id))
    }

    fn resolve_path(&self, id: &str) -> Option<PathBuf> {
        if let Some(path) = self.paths.lock().unwrap().get(id) {
            if path.exists() {
                return Some(path.clone());
            }
        }
        let found = find_rollout(&self.sessions_root(), id)
            .or_else(|| find_rollout(&self.archived_root(), id))?;
        self.paths
            .lock()
            .unwrap()
            .insert(id.to_owned(), found.clone());
        Some(found)
    }

    fn append_index(&self, meta: &SessionMeta) -> Result<(), StoreError> {
        let line = serde_json::json!({
            "id": meta.id,
            "thread_name": meta.name.clone().or_else(|| meta.task.clone()).unwrap_or_default(),
            "updated_at": meta.updated_at,
        });
        append_line(&self.index_path(), &line)
    }

    fn append_history(&self, session_id: &str, text: &str) -> Result<(), StoreError> {
        let line = serde_json::json!({
            "session_id": session_id,
            "ts": Utc::now().timestamp(),
            "text": text,
        });
        append_line(&self.history_path(), &line)
    }

    /// Moves sessions written by the earlier `<id>/{session,state}.json` layout
    /// into the dated rollout layout.
    fn migrate_legacy(&self) -> Result<(), StoreError> {
        for base in [self.root.clone(), self.sessions_root()] {
            let Ok(entries) = fs::read_dir(&base) else {
                continue;
            };
            let mut legacy: Vec<PathBuf> = Vec::new();
            for entry in entries.flatten() {
                let directory = entry.path();
                if directory.is_dir() && directory.join("session.json").exists() {
                    legacy.push(directory);
                }
            }
            for directory in legacy {
                let Ok(bytes) = fs::read(directory.join("session.json")) else {
                    continue;
                };
                let Ok(meta) = serde_json::from_slice::<SessionMeta>(&bytes) else {
                    continue;
                };
                let events = read_legacy_events(&directory.join("events.jsonl"));
                let state = fs::read(directory.join("state.json"))
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<StateFile>(&bytes).ok());
                let path = self.rollout_path(&meta);
                if path.exists() {
                    continue;
                }
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let through_seq = events.iter().map(|event| event.seq).max().unwrap_or(0);
                let mut bytes = serde_json::to_vec(&serde_json::json!({
                    "type": "meta",
                    "meta": &meta,
                }))?;
                bytes.push(b'\n');
                for event in &events {
                    bytes.extend(serde_json::to_vec(event)?);
                    bytes.push(b'\n');
                }
                let (messages, approval_rules, discovered_tools, permission_grants) = match &state {
                    Some(state) if !state.messages.is_empty() => (
                        state.messages.clone(),
                        state.approval_rules.clone(),
                        state.discovered_tools.clone(),
                        state.permission_grants.clone(),
                    ),
                    _ => (
                        project_messages(&events),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    ),
                };
                bytes.extend(serde_json::to_vec(&serde_json::json!({
                    "type": "state",
                    "through_seq": through_seq,
                    "messages": messages,
                    "approval_rules": approval_rules,
                    "discovered_tools": discovered_tools,
                    "permission_grants": permission_grants,
                }))?);
                bytes.push(b'\n');
                write_atomic(&path, &bytes)?;
                self.paths.lock().unwrap().insert(meta.id.clone(), path);
                self.append_index(&meta)?;
                let _ = fs::remove_dir_all(&directory);
            }
        }
        Ok(())
    }
}

fn is_rollout(path: &Path) -> bool {
    path.extension().and_then(|value| value.to_str()) == Some("jsonl")
        && path
            .file_name()
            .and_then(|value| value.to_str())
            .is_some_and(|name| name.starts_with("rollout-"))
}

fn find_rollout(root: &Path, id: &str) -> Option<PathBuf> {
    let suffix = format!("-{id}.jsonl");
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_rollout(&path, id) {
                return Some(found);
            }
        } else if is_rollout(&path)
            && path
                .file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|name| name.ends_with(&suffix))
        {
            return Some(path);
        }
    }
    None
}

fn collect_meta(root: &Path, sessions: &mut Vec<SessionMeta>) -> Result<(), StoreError> {
    if !root.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_meta(&path, sessions)?;
        } else if is_rollout(&path) {
            if let Some(meta) = read_rollout_meta(&path) {
                sessions.push(meta);
            }
        }
    }
    Ok(())
}

fn read_rollout(path: &Path) -> Result<RolloutContent, StoreError> {
    let file = fs::File::open(path)?;
    let mut content = RolloutContent::default();
    let mut lines = BufReader::new(file).lines();
    while let Some(line) = lines.next() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error) => {
                // A crash can leave one torn final line; anything earlier is
                // real corruption.
                if lines
                    .by_ref()
                    .all(|rest| rest.is_ok_and(|line| line.trim().is_empty()))
                {
                    break;
                }
                return Err(error.into());
            }
        };
        match value.get("type").and_then(Value::as_str) {
            Some("meta") => {
                if let Some(meta) = value.get("meta") {
                    content.meta = Some(serde_json::from_value(meta.clone())?);
                }
            }
            Some("state") => content.state = Some(serde_json::from_value(value)?),
            _ => content.events.push(serde_json::from_value(value)?),
        }
    }
    Ok(content)
}

fn read_rollout_meta(path: &Path) -> Option<SessionMeta> {
    let mut file = fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(64 * 1024);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let tail = if start == 0 {
        tail.as_slice()
    } else {
        tail.iter()
            .position(|byte| *byte == b'\n')
            .map_or(&[][..], |index| &tail[index + 1..])
    };
    for line in tail.split(|byte| *byte == b'\n').rev() {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(value) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if value.get("type").and_then(Value::as_str) == Some("meta") {
            return value
                .get("meta")
                .and_then(|meta| serde_json::from_value(meta.clone()).ok());
        }
    }
    read_rollout(path).ok()?.meta
}
fn read_rollout_last_seq(path: &Path) -> Result<u64, StoreError> {
    let file = fs::File::open(path)?;
    let mut last_seq = 0;
    let mut lines = BufReader::new(file).lines();
    while let Some(line) = lines.next() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error)
                if lines
                    .by_ref()
                    .all(|rest| rest.is_ok_and(|line| line.trim().is_empty())) =>
            {
                eprintln!("ignoring torn rollout tail at {}: {error}", path.display());
                break;
            }
            Err(error) => return Err(error.into()),
        };
        if let Some(seq) = value.get("seq").and_then(Value::as_u64) {
            last_seq = last_seq.max(seq);
        }
    }
    Ok(last_seq)
}

fn append_rollout(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    heal_torn_tail(&mut file, path)?;
    file.seek(SeekFrom::End(0))?;
    file.write_all(bytes)?;
    file.flush()?;
    Ok(())
}

fn read_legacy_events(path: &Path) -> Vec<StoredEvent> {
    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<StoredEvent>(&line).ok())
        .collect()
}

fn append_line(path: &Path, line: &Value) -> Result<(), StoreError> {
    let mut bytes = serde_json::to_vec(line)?;
    bytes.push(b'\n');
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&bytes)?;
    file.flush()?;
    Ok(())
}

pub fn project_messages(events: &[StoredEvent]) -> Vec<Value> {
    let mut messages = Vec::new();
    let mut turn = None;
    for stored in events {
        match &stored.event {
            CoreEvent::UserMessage {
                text, attachments, ..
            } => {
                flush_projected_turn(&mut turn, &mut messages);
                messages.push(user_message(text, attachments));
                turn = Some(ProjectedTurn::default());
            }
            CoreEvent::TurnStarted { .. } => {
                turn.get_or_insert_with(ProjectedTurn::default);
            }
            CoreEvent::ToolStarted {
                call_id,
                name,
                args,
                ..
            } => {
                turn.get_or_insert_with(ProjectedTurn::default)
                    .calls
                    .push(ProjectedCall {
                        id: call_id.clone(),
                        name: name.clone(),
                        arguments: serde_json::to_string(args).unwrap_or_else(|_| "{}".to_owned()),
                    });
            }
            CoreEvent::ToolCompleted {
                call_id,
                name,
                summary,
                output,
                ..
            } => {
                turn.get_or_insert_with(ProjectedTurn::default)
                    .results
                    .push(ProjectedResult {
                        call_id: call_id.clone(),
                        name: name.clone(),
                        text: output
                            .as_deref()
                            .filter(|value| !value.is_empty())
                            .unwrap_or(summary)
                            .to_owned(),
                    });
            }
            CoreEvent::TurnCompleted { text, .. } if !text.trim().is_empty() => {
                turn.get_or_insert_with(ProjectedTurn::default).final_text = text.clone();
            }
            CoreEvent::ContextCompacted {
                summary: Some(summary),
                ..
            } if !summary.trim().is_empty() => {
                flush_projected_turn(&mut turn, &mut messages);
                messages.push(text_message(
                    "system",
                    &format!("[KL conversation summary]\n{summary}"),
                ));
            }
            _ => {}
        }
    }
    flush_projected_turn(&mut turn, &mut messages);
    messages
}

#[derive(Debug, Default)]
struct ProjectedTurn {
    calls: Vec<ProjectedCall>,
    results: Vec<ProjectedResult>,
    final_text: String,
}

#[derive(Debug)]
struct ProjectedCall {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Debug)]
struct ProjectedResult {
    call_id: String,
    name: String,
    text: String,
}

fn flush_projected_turn(turn: &mut Option<ProjectedTurn>, messages: &mut Vec<Value>) {
    let Some(mut turn) = turn.take() else {
        return;
    };
    for result in &turn.results {
        if !turn.calls.iter().any(|call| call.id == result.call_id) {
            turn.calls.push(ProjectedCall {
                id: result.call_id.clone(),
                name: result.name.clone(),
                arguments: "{}".to_owned(),
            });
        }
    }
    turn.calls
        .retain(|call| turn.results.iter().any(|result| result.call_id == call.id));
    if !turn.calls.is_empty() {
        messages.push(serde_json::json!({
            "role": "assistant",
            "content": [],
            "tool_calls": turn.calls.iter().map(|call| serde_json::json!({
                "id": call.id,
                "name": call.name,
                "arguments": call.arguments,
            })).collect::<Vec<_>>(),
        }));
        for result in &turn.results {
            messages.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": result.call_id,
                "content": [{"type": "text", "data": result.text}],
            }));
        }
    }
    if !turn.final_text.trim().is_empty() {
        messages.push(text_message("assistant", &turn.final_text));
    }
}

fn text_message(role: &str, text: &str) -> Value {
    serde_json::json!({
        "role": role,
        "content": [{"type": "text", "data": text}],
    })
}

fn user_message(text: &str, attachments: &[AttachmentRef]) -> Value {
    let mut content = vec![serde_json::json!({"type": "text", "data": text})];
    for attachment in attachments {
        if attachment.kind == AttachmentKind::Image {
            content.push(serde_json::json!({"type": "image", "data": attachment}));
        }
    }
    serde_json::json!({
        "role": "user",
        "content": content,
    })
}

#[derive(Debug, Serialize, Deserialize)]
struct StateFile {
    #[serde(default)]
    messages: Vec<Value>,
    #[serde(default)]
    approval_rules: Vec<String>,
    #[serde(default)]
    discovered_tools: Vec<String>,
    #[serde(default)]
    permission_grants: Vec<RequestPermissionProfile>,
}

#[derive(Debug, Serialize)]
struct EventRecord<'a> {
    seq: u64,
    at: String,
    #[serde(default = "default_event_schema_version")]
    schema_version: u32,
    event: &'a CoreEvent,
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn default_event_schema_version() -> u32 {
    EVENT_SCHEMA_VERSION
}

fn default_turn_state() -> String {
    TURN_STATE_IDLE.to_owned()
}

fn summarize_messages(messages: &[Value]) -> (Option<String>, Option<String>, Option<String>) {
    let mut task = None;
    let mut prompt = None;
    let mut last_message = None;
    for message in messages {
        if message.get("internal").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let text = message_text(message);
        if text.trim().is_empty() {
            continue;
        }
        match message.get("role").and_then(Value::as_str) {
            Some("user") => {
                if task.is_none() {
                    task = Some(summarize(&text));
                }
                prompt = Some(summarize(&text));
            }
            Some("assistant") => last_message = Some(summarize(&text)),
            _ => {}
        }
    }
    (task, prompt, last_message)
}

fn message_text(value: &Value) -> String {
    if let Some(text) = value.get("content").and_then(Value::as_str) {
        return text.to_owned();
    }
    value
        .get("content")
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .filter_map(|part| part.get("data").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageSearchMatch {
    pub message_index: usize,
    pub role: String,
    pub snippet: String,
    /// UTF-8 byte range of the matched text inside `snippet`.
    pub match_start: usize,
    pub match_end: usize,
}

/// Searches visible user/assistant message text with case-insensitive literal
/// matching. Internal messages and tool/system rows are excluded.
pub fn search_messages(messages: &[Value], query: &str) -> Vec<MessageSearchMatch> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    messages
        .iter()
        .enumerate()
        .filter_map(|(message_index, message)| {
            if message.get("internal").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            let role = message.get("role").and_then(Value::as_str)?;
            if !matches!(role, "user" | "assistant") {
                return None;
            }
            let text = message_text(message);
            let (start, end) = find_case_insensitive(&text, query)?;
            let (snippet, match_start, match_end) = snippet_around(&text, start, end);
            Some(MessageSearchMatch {
                message_index,
                role: role.to_owned(),
                snippet,
                match_start,
                match_end,
            })
        })
        .collect()
}

fn find_case_insensitive(text: &str, query: &str) -> Option<(usize, usize)> {
    let query = fold_lowercase(query);
    if query.is_empty() {
        return None;
    }
    let (folded, boundaries) = fold_lowercase_with_boundaries(text);
    let folded_start = folded.find(&query)?;
    let folded_end = folded_start.saturating_add(query.len());
    let start_index = boundaries
        .iter()
        .rposition(|(offset, _)| *offset <= folded_start)?;
    let end_index = boundaries
        .iter()
        .position(|(offset, _)| *offset >= folded_end)?;
    Some((boundaries[start_index].1, boundaries[end_index].1))
}

fn fold_lowercase(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

fn fold_lowercase_with_boundaries(text: &str) -> (String, Vec<(usize, usize)>) {
    let mut folded = String::with_capacity(text.len());
    let mut boundaries = Vec::with_capacity(text.len().saturating_add(1));
    for (byte_index, character) in text.char_indices() {
        boundaries.push((folded.len(), byte_index));
        folded.extend(character.to_lowercase());
    }
    boundaries.push((folded.len(), text.len()));
    (folded, boundaries)
}

fn snippet_around(text: &str, start: usize, end: usize) -> (String, usize, usize) {
    const CONTEXT_CHARS: usize = 60;
    let snippet_start = char_start_before(text, start, CONTEXT_CHARS);
    let snippet_end = char_end_after(text, end, CONTEXT_CHARS);
    let prefix = if snippet_start > 0 { "... " } else { "" };
    let suffix = if snippet_end < text.len() { " ..." } else { "" };
    let normalized = text[snippet_start..snippet_end]
        .chars()
        .map(|character| match character {
            '\r' | '\n' | '\t' => ' ',
            other => other,
        })
        .collect::<String>();
    let match_start = prefix
        .len()
        .saturating_add(start.saturating_sub(snippet_start));
    let match_end = match_start.saturating_add(end.saturating_sub(start));
    (
        format!("{prefix}{normalized}{suffix}"),
        match_start,
        match_end,
    )
}

fn char_start_before(text: &str, byte_index: usize, count: usize) -> usize {
    let mut current = byte_index.min(text.len());
    for _ in 0..count {
        if current == 0 {
            break;
        }
        current = text[..current]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index);
    }
    current
}

fn char_end_after(text: &str, byte_index: usize, count: usize) -> usize {
    let mut current = byte_index.min(text.len());
    for _ in 0..count {
        if current >= text.len() {
            break;
        }
        current += text[current..].chars().next().map_or(0, char::len_utf8);
    }
    current
}

fn summarize(text: &str) -> String {
    let mut summary = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if summary.chars().count() > 160 {
        summary = summary.chars().take(157).collect::<String>() + "...";
    }
    summary
}

/// Repairs a rollout whose last append was torn so the next event cannot be
/// concatenated onto an unterminated record.
fn heal_torn_tail(file: &mut fs::File, path: &Path) -> std::io::Result<()> {
    if file.metadata()?.len() == 0 {
        return Ok(());
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0u8; 1];
    file.read_exact(&mut last)?;
    if last[0] == b'\n' {
        return Ok(());
    }
    // Only reached after a crash, so reading the file once is acceptable.
    let bytes = fs::read(path)?;
    let cut = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |index| index + 1);
    if serde_json::from_slice::<Value>(&bytes[cut..]).is_ok() {
        file.write_all(b"\n")?;
    } else {
        file.set_len(cut as u64)?;
    }
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // The fixed temp name is safe because saves of one session are serialized;
    // concurrent processes on the same home are not supported.
    let temporary = path.with_extension("tmp");
    let mut file = fs::File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    // rename replaces the destination atomically on Unix and Windows.
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests;
