//! Persistent, session-tree-scoped agent message boards.
//!
//! The board is a Core-owned coordination surface rather than a file tool:
//! read and write calls always use `Action::Read` so read-only child agents can
//! collaborate, while membership is resolved from the session tree.

use super::*;
use kl_policy::Action;
use kl_tools::{PolicyRequest, ToolOutcome};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const TOOL_NAMES: &[&str] = &[
    "create_channel",
    "upsert_channel",
    "get_channels",
    "list_threads",
    "search_posts",
    "read_thread",
    "read_post",
    "subscribe",
    "unsubscribe",
    "post",
    "append",
];

const BOARD_FILE_VERSION: u32 = 1;
const MAX_CHANNEL_BYTES: usize = 512;
const MAX_DESCRIPTION_BYTES: usize = 1600;
const MAX_POST_BYTES: usize = 64 * 1024;
const MAX_REQUEST_ID_BYTES: usize = 512;
const MAX_RECIPIENTS: usize = 256;
const MAX_PAGE_LIMIT: usize = 50;
const DEFAULT_PAGE_LIMIT: usize = 20;
const DEFAULT_PREVIEW_CHARS: usize = 1000;
const MAX_PREVIEW_CHARS: usize = 20_000;
const PREVIEW_OUTPUT_BUDGET: usize = 4_000;
const JSON_OUTPUT_BUDGET: usize = 10_800;

#[derive(Debug, thiserror::Error)]
enum BoardError {
    #[error("{0}")]
    Invalid(String),
    #[error("message-board storage error: {0}")]
    Storage(String),
}

impl From<BoardError> for ToolError {
    fn from(error: BoardError) -> Self {
        match error {
            BoardError::Invalid(message) => ToolError::InvalidArgs(message),
            BoardError::Storage(message) => ToolError::Io(message),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolKind {
    CreateChannel,
    UpsertChannel,
    GetChannels,
    ListThreads,
    SearchPosts,
    ReadThread,
    ReadPost,
    Subscribe,
    Unsubscribe,
    Post,
    Append,
}

impl ToolKind {
    const ALL: [Self; 11] = [
        Self::CreateChannel,
        Self::UpsertChannel,
        Self::GetChannels,
        Self::ListThreads,
        Self::SearchPosts,
        Self::ReadThread,
        Self::ReadPost,
        Self::Subscribe,
        Self::Unsubscribe,
        Self::Post,
        Self::Append,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::CreateChannel => "create_channel",
            Self::UpsertChannel => "upsert_channel",
            Self::GetChannels => "get_channels",
            Self::ListThreads => "list_threads",
            Self::SearchPosts => "search_posts",
            Self::ReadThread => "read_thread",
            Self::ReadPost => "read_post",
            Self::Subscribe => "subscribe",
            Self::Unsubscribe => "unsubscribe",
            Self::Post => "post",
            Self::Append => "append",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::CreateChannel => {
                "Message board: create a discussion channel in this session tree. New channels subscribe the creator by default."
            }
            Self::UpsertChannel => {
                "Message board: create a channel or replace only its description without changing posts or subscriptions."
            }
            Self::GetChannels => {
                "Message board: list or search channels on this session tree with bounded cursor pagination."
            }
            Self::ListThreads => {
                "Message board: list discussion threads in a channel, sorted by creation time or last activity."
            }
            Self::SearchPosts => {
                "Message board: search posts across one channel or the whole board and return bounded previews."
            }
            Self::ReadThread => {
                "Message board: read one top-level post and its bounded reply page."
            }
            Self::ReadPost => "Message board: read a bounded Unicode character range of one post.",
            Self::Subscribe | Self::Unsubscribe => {
                "Message board: subscribe or unsubscribe an agent from a channel or discussion thread. Supply exactly one of channel_name or thread_id."
            }
            Self::Post => {
                "Message board: post a new thread or reply, subscribe the author to its thread, and notify channel/thread subscribers plus requested agents. Supply exactly one destination."
            }
            Self::Append => {
                "Message board: store evidence in an existing or new channel or reply in a thread without subscribing anyone or sending notifications. Supply exactly one destination."
            }
        }
    }

    fn parameters(self) -> Value {
        match self {
            Self::CreateChannel => json!({
                "type": "object",
                "properties": {
                    "channel_name": {"type": "string", "description": "Channel name, 1-512 UTF-8 bytes without edge whitespace or control characters."},
                    "description": {"type": "string", "description": "Optional channel purpose, at most 1600 UTF-8 bytes."},
                    "subscribe": {"type": "boolean", "description": "Subscribe the creator to new roots in this channel. Defaults to true."}
                },
                "required": ["channel_name"],
                "additionalProperties": false
            }),
            Self::UpsertChannel => json!({
                "type": "object",
                "properties": {
                    "channel_name": {"type": "string"},
                    "description": {"type": "string", "description": "Channel purpose, at most 1600 UTF-8 bytes."}
                },
                "required": ["channel_name", "description"],
                "additionalProperties": false
            }),
            Self::GetChannels => json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "recent_first": {"type": "boolean"},
                    "limit": {"type": "integer", "minimum": 1},
                    "cursor": {"type": "string"}
                },
                "additionalProperties": false
            }),
            Self::ListThreads => json!({
                "type": "object",
                "properties": {
                    "channel_name": {"type": "string"},
                    "sort": {"type": "string", "enum": ["created", "activity"]},
                    "recent_first": {"type": "boolean"},
                    "limit": {"type": "integer", "minimum": 1},
                    "cursor": {"type": "string"},
                    "max_chars_per_post": {"type": "integer", "minimum": 1}
                },
                "required": ["channel_name"],
                "additionalProperties": false
            }),
            Self::SearchPosts => json!({
                "type": "object",
                "properties": {
                    "channel_name": {"type": "string"},
                    "query": {"type": "string"},
                    "after_message_id": {"type": "string", "format": "uuid"},
                    "author": {"type": "string"},
                    "limit": {"type": "integer", "minimum": 1},
                    "cursor": {"type": "string"},
                    "max_chars_per_post": {"type": "integer", "minimum": 1}
                },
                "additionalProperties": false
            }),
            Self::ReadThread => json!({
                "type": "object",
                "properties": {
                    "thread_id": {"type": "string", "format": "uuid"},
                    "limit": {"type": "integer", "minimum": 1},
                    "cursor": {"type": "string"},
                    "max_chars_per_post": {"type": "integer", "minimum": 1}
                },
                "required": ["thread_id"],
                "additionalProperties": false
            }),
            Self::ReadPost => json!({
                "type": "object",
                "properties": {
                    "message_id": {"type": "string", "format": "uuid"},
                    "offset_chars": {"type": "integer", "minimum": 0},
                    "limit_chars": {"type": "integer", "minimum": 1}
                },
                "required": ["message_id"],
                "additionalProperties": false
            }),
            Self::Subscribe | Self::Unsubscribe => json!({
                "type": "object",
                "properties": {
                    "channel_name": {"type": "string"},
                    "thread_id": {"type": "string", "format": "uuid"},
                    "target_agent": {"type": "string", "description": "Optional agent ID, name, root, or tree path; defaults to the caller."}
                },
                "additionalProperties": false
            }),
            Self::Post => json!({
                "type": "object",
                "properties": {
                    "text": {"type": "string"},
                    "channel_name": {"type": "string"},
                    "new_channel_name": {"type": "string"},
                    "thread_id": {"type": "string", "format": "uuid"},
                    "agents_to_notify": {
                        "type": "array",
                        "items": {"type": "string"},
                        "maxItems": MAX_RECIPIENTS,
                        "description": "Agent IDs, names, root, or paths relative to the tree."
                    }
                },
                "required": ["text"],
                "additionalProperties": false
            }),
            Self::Append => json!({
                "type": "object",
                "properties": {
                    "text": {"type": "string"},
                    "channel_name": {"type": "string"},
                    "new_channel_name": {"type": "string"},
                    "thread_id": {"type": "string", "format": "uuid"}
                },
                "required": ["text"],
                "additionalProperties": false
            }),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateChannelArgs {
    channel_name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    subscribe: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertChannelArgs {
    channel_name: String,
    description: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GetChannelsArgs {
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    recent_first: Option<bool>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListThreadsArgs {
    channel_name: String,
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    recent_first: Option<bool>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    max_chars_per_post: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchPostsArgs {
    #[serde(default)]
    channel_name: Option<String>,
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    after_message_id: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    max_chars_per_post: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadThreadArgs {
    thread_id: String,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    max_chars_per_post: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadPostArgs {
    message_id: String,
    #[serde(default)]
    offset_chars: Option<u32>,
    #[serde(default)]
    limit_chars: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SubscriptionArgs {
    #[serde(default)]
    channel_name: Option<String>,
    #[serde(default)]
    thread_id: Option<String>,
    #[serde(default)]
    target_agent: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PostArgs {
    text: String,
    #[serde(default)]
    channel_name: Option<String>,
    #[serde(default)]
    new_channel_name: Option<String>,
    #[serde(default)]
    thread_id: Option<String>,
    #[serde(default)]
    agents_to_notify: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AppendArgs {
    text: String,
    #[serde(default)]
    channel_name: Option<String>,
    #[serde(default)]
    new_channel_name: Option<String>,
    #[serde(default)]
    thread_id: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Destination {
    Channel(String),
    NewChannel(String),
    Thread(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RequestBehavior {
    Discussion,
    SilentAppend,
}

#[derive(Clone, Serialize, Deserialize)]
struct Channel {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    created_at_ms: i64,
    created_by: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct StoredPost {
    message_id: String,
    channel_name: String,
    author: String,
    thread_id: String,
    created_at_ms: i64,
    text: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct StoredRequest {
    message_id: String,
    destination: Destination,
    text: String,
    agents_to_notify: Vec<String>,
    behavior: RequestBehavior,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Board {
    channels: BTreeMap<String, Channel>,
    posts: Vec<StoredPost>,
    requests: BTreeMap<String, StoredRequest>,
    channel_subscriptions: BTreeMap<String, BTreeMap<String, bool>>,
    thread_subscriptions: BTreeMap<String, BTreeMap<String, bool>>,
}

impl Board {
    fn subscribe_channel(&mut self, channel: &str, agent: &str, enabled: bool) {
        self.channel_subscriptions
            .entry(channel.to_owned())
            .or_default()
            .insert(agent.to_owned(), enabled);
    }

    fn subscribe_thread(&mut self, thread: &str, agent: &str, enabled: bool) {
        self.thread_subscriptions
            .entry(thread.to_owned())
            .or_default()
            .insert(agent.to_owned(), enabled);
    }

    fn subscribe_once(&mut self, destination: &Destination, thread: &str, agent: &str) {
        if let Destination::NewChannel(channel) = destination {
            self.channel_subscriptions
                .entry(channel.clone())
                .or_default()
                .entry(agent.to_owned())
                .or_insert(true);
        }
        self.thread_subscriptions
            .entry(thread.to_owned())
            .or_default()
            .entry(agent.to_owned())
            .or_insert(true);
    }

    fn channel_posts(&self, channel: &str) -> Vec<usize> {
        self.posts
            .iter()
            .enumerate()
            .filter(|(_, post)| post.channel_name == channel)
            .map(|(index, _)| index)
            .collect()
    }

    fn roots(&self, channel: &str) -> Vec<usize> {
        self.posts
            .iter()
            .enumerate()
            .filter(|(_, post)| post.channel_name == channel && post.thread_id == post.message_id)
            .map(|(index, _)| index)
            .collect()
    }

    fn replies(&self, thread: &str) -> Vec<usize> {
        self.posts
            .iter()
            .enumerate()
            .filter(|(_, post)| post.thread_id == thread && post.message_id != thread)
            .map(|(index, _)| index)
            .collect()
    }

    fn last_post(&self, indices: impl IntoIterator<Item = usize>) -> Option<&StoredPost> {
        indices
            .into_iter()
            .max_by_key(|index| (self.posts[*index].created_at_ms, *index))
            .map(|index| &self.posts[index])
    }

    fn find_post(&self, message_id: &str) -> BoardResult<(usize, &StoredPost)> {
        self.posts
            .iter()
            .enumerate()
            .find(|(_, post)| post.message_id == message_id)
            .ok_or_else(|| BoardError::Invalid("post not found in this board".to_owned()))
    }

    fn find_thread(&self, thread_id: &str) -> BoardResult<(usize, &StoredPost)> {
        let (index, post) = self.find_post(thread_id)?;
        if post.thread_id != post.message_id {
            return Err(BoardError::Invalid(
                "thread_id must identify a top-level post".to_owned(),
            ));
        }
        Ok((index, post))
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct BoardFile {
    #[serde(default = "board_file_version")]
    version: u32,
    #[serde(default)]
    boards: BTreeMap<String, Board>,
    #[serde(skip)]
    ephemeral: BTreeMap<String, Board>,
}

impl Default for BoardFile {
    fn default() -> Self {
        Self {
            version: BOARD_FILE_VERSION,
            boards: BTreeMap::new(),
            ephemeral: BTreeMap::new(),
        }
    }
}

fn board_file_version() -> u32 {
    BOARD_FILE_VERSION
}

type BoardResult<T> = Result<T, BoardError>;

#[derive(Clone)]
pub(super) struct MessageBoardService {
    path: PathBuf,
    data: Arc<Mutex<BoardFile>>,
    sessions: Arc<Mutex<HashMap<String, SessionState>>>,
    store: Arc<SessionStore>,
    steers: Arc<Mutex<HashMap<String, Arc<SteerMailbox>>>>,
}

struct PostCommit {
    metadata: Value,
    recipients: Vec<String>,
    notice: Option<String>,
}

impl MessageBoardService {
    pub(super) fn open(
        path: PathBuf,
        sessions: Arc<Mutex<HashMap<String, SessionState>>>,
        store: Arc<SessionStore>,
        steers: Arc<Mutex<HashMap<String, Arc<SteerMailbox>>>>,
    ) -> Result<Self, CoreError> {
        let data = if path.exists() {
            let bytes = std::fs::read(&path)?;
            serde_json::from_slice::<BoardFile>(&bytes).map_err(|error| {
                CoreError::MessageBoard(format!("cannot load {}: {error}", path.display()))
            })?
        } else {
            BoardFile::default()
        };
        Ok(Self {
            path,
            data: Arc::new(Mutex::new(data)),
            sessions,
            store,
            steers,
        })
    }

    pub(super) fn tools(&self) -> Vec<Arc<dyn Tool>> {
        ToolKind::ALL
            .into_iter()
            .map(|kind| {
                Arc::new(BoardTool {
                    service: self.clone(),
                    kind,
                }) as Arc<dyn Tool>
            })
            .collect()
    }

    pub(super) fn root_id_for(&self, session_id: &str) -> Option<String> {
        self.root_for_session(session_id).ok().map(|meta| meta.id)
    }

    pub(super) fn session_deleted(&self, root_id: Option<&str>, session_id: &str) {
        let Some(root_id) = root_id else {
            return;
        };
        let mut guard = self.data.lock().unwrap_or_else(|error| error.into_inner());
        let mut next = guard.clone();
        let mut changed = false;
        if root_id == session_id {
            changed |= next.boards.remove(root_id).is_some();
            changed |= next.ephemeral.remove(root_id).is_some();
        } else {
            for board in next.boards.values_mut().chain(next.ephemeral.values_mut()) {
                changed |= remove_subscriber(&mut board.channel_subscriptions, session_id);
                changed |= remove_subscriber(&mut board.thread_subscriptions, session_id);
            }
        }
        if changed && let Err(error) = self.persist(&next) {
            eprintln!("message-board cleanup failed for {session_id}: {error}");
        }
        *guard = next;
    }

    fn persist(&self, file: &BoardFile) -> BoardResult<()> {
        let bytes = serde_json::to_vec_pretty(file)
            .map_err(|error| BoardError::Storage(error.to_string()))?;
        let temporary = self.path.with_extension("tmp");
        let mut output = std::fs::File::create(&temporary).map_err(|error| {
            BoardError::Storage(format!("create {}: {error}", temporary.display()))
        })?;
        output.write_all(&bytes).map_err(|error| {
            BoardError::Storage(format!("write {}: {error}", temporary.display()))
        })?;
        output.sync_all().map_err(|error| {
            BoardError::Storage(format!("sync {}: {error}", temporary.display()))
        })?;
        drop(output);
        if std::fs::rename(&temporary, &self.path).is_ok() {
            return Ok(());
        }
        // shortcut: Windows sandbox filesystems can reject rename; fall back to a non-atomic copy.
        std::fs::copy(&temporary, &self.path).map_err(|error| {
            BoardError::Storage(format!(
                "copy {} -> {}: {error}",
                temporary.display(),
                self.path.display()
            ))
        })?;
        let _ = std::fs::remove_file(&temporary);
        Ok(())
    }

    fn session_meta(&self, session_id: &str) -> BoardResult<SessionMeta> {
        if let Some(state) = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(session_id)
        {
            return Ok(state.meta.clone());
        }
        self.store
            .load(session_id)
            .map(|data| data.meta)
            .map_err(|_| {
                BoardError::Invalid(format!(
                    "agent `{session_id}` is not present in this session tree"
                ))
            })
    }

    fn root_for_session(&self, session_id: &str) -> BoardResult<SessionMeta> {
        let mut current = session_id.to_owned();
        let mut visited = HashSet::new();
        loop {
            if !visited.insert(current.clone()) {
                return Err(BoardError::Invalid(
                    "session parent cycle detected".to_owned(),
                ));
            }
            let meta = self.session_meta(&current)?;
            if meta.kind == kl_protocol::SessionKind::Side {
                return Err(BoardError::Invalid(
                    "message board is unavailable in side conversations".to_owned(),
                ));
            }
            if let Some(parent) = meta.parent_session_id.clone() {
                current = parent;
            } else {
                return Ok(meta);
            }
        }
    }

    fn tree_members(&self, caller: &str) -> BoardResult<(SessionMeta, Vec<SessionMeta>)> {
        let root = self.root_for_session(caller)?;
        let mut by_id = BTreeMap::new();
        if let Ok(metas) = self.store.list() {
            for meta in metas {
                by_id.insert(meta.id.clone(), meta);
            }
        }
        for state in self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
        {
            by_id.insert(state.meta.id.clone(), state.meta.clone());
        }
        let mut members = Vec::new();
        for meta in by_id.into_values() {
            if meta.kind == kl_protocol::SessionKind::Side {
                continue;
            }
            if self
                .root_for_session(&meta.id)
                .is_ok_and(|meta_root| meta_root.id == root.id)
            {
                members.push(meta);
            }
        }
        members.sort_by(|left, right| {
            (left.id != root.id, left.id.as_str()).cmp(&(right.id != root.id, right.id.as_str()))
        });
        Ok((root, members))
    }

    fn resolve_agent(&self, caller: &str, reference: Option<&str>) -> BoardResult<String> {
        let Some(reference) = reference.map(str::trim).filter(|value| !value.is_empty()) else {
            return Ok(caller.to_owned());
        };
        if reference.len() > 512 || reference.chars().any(char::is_control) {
            return Err(BoardError::Invalid(
                "agent reference is invalid or exceeds 512 bytes".to_owned(),
            ));
        }
        let (root, members) = self.tree_members(caller)?;
        let leaf = reference
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(reference)
            .trim_start_matches('@');
        if matches!(reference, "root" | "main") || leaf == "root" {
            return Ok(root.id);
        }
        let matches = members
            .into_iter()
            .filter(|meta| {
                meta.id == reference || meta.id == leaf || meta.name.as_deref() == Some(leaf)
            })
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [] => Err(BoardError::Invalid(format!(
                "agent `{reference}` is not present in this session tree"
            ))),
            [meta] => Ok(meta.id.clone()),
            _ => Err(BoardError::Invalid(format!(
                "agent reference `{reference}` is ambiguous"
            ))),
        }
    }

    fn board_snapshot(&self, root: &str, ephemeral: bool) -> Board {
        let file = self.data.lock().unwrap_or_else(|error| error.into_inner());
        if ephemeral {
            file.ephemeral.get(root).cloned().unwrap_or_default()
        } else {
            file.boards.get(root).cloned().unwrap_or_default()
        }
    }

    fn mutate_board<R>(
        &self,
        root: &str,
        ephemeral: bool,
        operation: impl FnOnce(&mut Board) -> BoardResult<R>,
    ) -> BoardResult<R> {
        let mut guard = self.data.lock().unwrap_or_else(|error| error.into_inner());
        let mut next = guard.clone();
        let result = {
            let boards = if ephemeral {
                &mut next.ephemeral
            } else {
                &mut next.boards
            };
            operation(boards.entry(root.to_owned()).or_default())?
        };
        if !ephemeral {
            self.persist(&next)?;
        }
        *guard = next;
        Ok(result)
    }
    fn create_channel(&self, caller: &str, args: CreateChannelArgs) -> BoardResult<Value> {
        validate_channel(&args.channel_name)?;
        if let Some(description) = &args.description {
            validate_description(description)?;
        }
        let root = self.root_for_session(caller)?;
        let ephemeral = self.store.is_ephemeral(&root.id);
        let now = unix_ms();
        self.mutate_board(&root.id, ephemeral, |board| {
            if board.channels.contains_key(&args.channel_name) {
                return Err(BoardError::Invalid("channel already exists".to_owned()));
            }
            board.channels.insert(
                args.channel_name.clone(),
                Channel {
                    name: args.channel_name.clone(),
                    description: args.description.clone(),
                    created_at_ms: now,
                    created_by: caller.to_owned(),
                },
            );
            if args.subscribe.unwrap_or(true) {
                board.subscribe_channel(&args.channel_name, caller, true);
            }
            Ok(channel_summary_json(board, &args.channel_name))
        })
    }

    fn upsert_channel(&self, caller: &str, args: UpsertChannelArgs) -> BoardResult<Value> {
        validate_channel(&args.channel_name)?;
        validate_description(&args.description)?;
        let root = self.root_for_session(caller)?;
        let ephemeral = self.store.is_ephemeral(&root.id);
        self.mutate_board(&root.id, ephemeral, |board| {
            if let Some(channel) = board.channels.get_mut(&args.channel_name) {
                channel.description = Some(args.description);
            } else {
                board.channels.insert(
                    args.channel_name.clone(),
                    Channel {
                        name: args.channel_name,
                        description: Some(args.description),
                        created_at_ms: unix_ms(),
                        created_by: caller.to_owned(),
                    },
                );
            }
            Ok(Value::Null)
        })
    }

    fn get_channels(&self, caller: &str, args: GetChannelsArgs) -> BoardResult<Value> {
        let root = self.root_for_session(caller)?;
        let limit = page_limit(args.limit)?;
        let offset = page_offset(args.cursor.as_deref())?;
        let board = self.board_snapshot(&root.id, self.store.is_ephemeral(&root.id));
        let needle = args.query.unwrap_or_default().to_lowercase();
        let mut channels = board
            .channels
            .values()
            .filter(|channel| channel.name.to_lowercase().contains(&needle))
            .collect::<Vec<_>>();
        channels.sort_by_key(|channel| {
            let last = board
                .last_post(board.channel_posts(&channel.name))
                .map(|post| post.created_at_ms)
                .unwrap_or(channel.created_at_ms);
            (last, channel.name.as_str())
        });
        if args.recent_first.unwrap_or(true) {
            channels.reverse();
        }
        let items = channels
            .into_iter()
            .map(|channel| channel_summary_json(&board, &channel.name))
            .collect();
        Ok(page_json(items, offset, limit))
    }

    fn list_threads(&self, caller: &str, args: ListThreadsArgs) -> BoardResult<Value> {
        validate_channel(&args.channel_name)?;
        let root = self.root_for_session(caller)?;
        let limit = page_limit(args.limit)?;
        let offset = page_offset(args.cursor.as_deref())?;
        let max_chars = char_limit(args.max_chars_per_post, DEFAULT_PREVIEW_CHARS)?;
        let sort = match args.sort.as_deref().unwrap_or("created") {
            "created" => "created",
            "activity" => "activity",
            other => {
                return Err(BoardError::Invalid(format!(
                    "unsupported thread sort `{other}`"
                )));
            }
        };
        let board = self.board_snapshot(&root.id, self.store.is_ephemeral(&root.id));
        if !board.channels.contains_key(&args.channel_name) {
            return Err(BoardError::Invalid(
                "channel not found in this board".to_owned(),
            ));
        }
        let mut roots = board.roots(&args.channel_name);
        roots.sort_by_key(|index| {
            let post = &board.posts[*index];
            let activity = if sort == "activity" {
                board
                    .last_post(board.replies(&post.message_id))
                    .map_or(post.created_at_ms, |reply| {
                        post.created_at_ms.max(reply.created_at_ms)
                    })
            } else {
                post.created_at_ms
            };
            (activity, *index)
        });
        if args.recent_first.unwrap_or(true) {
            roots.reverse();
        }
        let count = roots.len().saturating_sub(offset).min(limit).max(1);
        let preview_chars = max_chars.min((PREVIEW_OUTPUT_BUDGET / (2 * count)).max(1));
        let items = roots
            .into_iter()
            .map(|index| thread_summary_json(&board, index, preview_chars))
            .collect();
        Ok(page_json(items, offset, limit))
    }

    fn search_posts(&self, caller: &str, args: SearchPostsArgs) -> BoardResult<Value> {
        if let Some(channel) = &args.channel_name {
            validate_channel(channel)?;
        }
        let root = self.root_for_session(caller)?;
        let limit = page_limit(args.limit)?;
        let offset = page_offset(args.cursor.as_deref())?;
        let max_chars = char_limit(args.max_chars_per_post, DEFAULT_PREVIEW_CHARS)?;
        let author = args
            .author
            .as_deref()
            .map(|reference| self.resolve_agent(caller, Some(reference)))
            .transpose()?;
        let after_id = args
            .after_message_id
            .as_deref()
            .map(|value| parse_uuid(value, "after_message_id"))
            .transpose()?;
        let board = self.board_snapshot(&root.id, self.store.is_ephemeral(&root.id));
        let after = after_id
            .as_deref()
            .map(|id| {
                board
                    .find_post(id)
                    .map(|(index, post)| (post.created_at_ms, index))
            })
            .transpose()?;
        let query = args.query.map(|query| query.to_lowercase());
        let candidates = args
            .channel_name
            .as_deref()
            .map(|channel| board.channel_posts(channel))
            .unwrap_or_else(|| (0..board.posts.len()).collect());
        let mut posts = candidates;
        posts.retain(|index| {
            let post = &board.posts[*index];
            author.as_deref().is_none_or(|author| author == post.author)
                && query
                    .as_deref()
                    .is_none_or(|query| post.text.to_lowercase().contains(query))
                && after.is_none_or(|after| (post.created_at_ms, *index) > after)
        });
        posts.sort_by_key(|index| std::cmp::Reverse((board.posts[*index].created_at_ms, *index)));
        let count = posts.len().saturating_sub(offset).min(limit).max(1);
        let preview_chars = max_chars.min((PREVIEW_OUTPUT_BUDGET / count).max(1));
        let items = posts
            .into_iter()
            .map(|index| post_preview_json(&board.posts[index], preview_chars))
            .collect();
        Ok(page_json(items, offset, limit))
    }

    fn read_thread(&self, caller: &str, args: ReadThreadArgs) -> BoardResult<Value> {
        let thread_id = parse_uuid(&args.thread_id, "thread_id")?;
        let root = self.root_for_session(caller)?;
        let limit = page_limit(args.limit)?;
        let offset = page_offset(args.cursor.as_deref())?;
        let max_chars = char_limit(args.max_chars_per_post, DEFAULT_PREVIEW_CHARS)?;
        let board = self.board_snapshot(&root.id, self.store.is_ephemeral(&root.id));
        let (root_index, _) = board.find_thread(&thread_id)?;
        let mut replies = board.replies(&thread_id);
        replies.sort_by_key(|index| std::cmp::Reverse((board.posts[*index].created_at_ms, *index)));
        let count = replies.len().saturating_sub(offset).min(limit) + 1;
        let preview_chars = max_chars.min((PREVIEW_OUTPUT_BUDGET / count.max(1)).max(1));
        let root_post = post_preview_json(&board.posts[root_index], preview_chars);
        let items = replies
            .into_iter()
            .map(|index| post_preview_json(&board.posts[index], preview_chars))
            .collect();
        let mut page = page_json(items, offset, limit);
        page["root_post"] = root_post;
        Ok(page)
    }

    fn read_post(&self, caller: &str, args: ReadPostArgs) -> BoardResult<Value> {
        let message_id = parse_uuid(&args.message_id, "message_id")?;
        let root = self.root_for_session(caller)?;
        let board = self.board_snapshot(&root.id, self.store.is_ephemeral(&root.id));
        let (_, post) = board.find_post(&message_id)?;
        let offset = args.offset_chars.unwrap_or(0) as usize;
        let total = post.text.chars().count();
        let offset = offset.min(total);
        let requested = args
            .limit_chars
            .map(|value| {
                if value == 0 {
                    Err(BoardError::Invalid(
                        "limit_chars must be greater than zero".to_owned(),
                    ))
                } else {
                    Ok((value as usize).min(MAX_PREVIEW_CHARS))
                }
            })
            .transpose()?
            .unwrap_or(MAX_PREVIEW_CHARS);
        let mut allowed = requested;
        loop {
            let text = post
                .text
                .chars()
                .skip(offset)
                .take(allowed)
                .collect::<String>();
            let next_offset = offset + text.chars().count();
            let value = json!({
                "message_id": post.message_id,
                "channel_name": post.channel_name,
                "author": post.author,
                "thread_id": post.thread_id,
                "created_at": iso_time(post.created_at_ms),
                "text": text,
                "n_chars": total,
                "next_offset_chars": next_offset
            });
            if serde_json::to_vec(&value)
                .map(|bytes| bytes.len())
                .unwrap_or(usize::MAX)
                <= JSON_OUTPUT_BUDGET
                || allowed <= 1
            {
                return Ok(value);
            }
            allowed = (allowed / 2).max(1);
        }
    }
    fn set_subscription(
        &self,
        caller: &str,
        args: SubscriptionArgs,
        subscribe: bool,
    ) -> BoardResult<Value> {
        match (&args.channel_name, &args.thread_id) {
            (Some(channel), None) => validate_channel(channel)?,
            (None, Some(thread)) => {
                parse_uuid(thread, "thread_id")?;
            }
            _ => {
                return Err(BoardError::Invalid(
                    "supply exactly one of channel_name or thread_id".to_owned(),
                ));
            }
        }
        let target_agent = self.resolve_agent(caller, args.target_agent.as_deref())?;
        let root = self.root_for_session(caller)?;
        let ephemeral = self.store.is_ephemeral(&root.id);
        self.mutate_board(&root.id, ephemeral, |board| {
            let (channel_name, thread_id, last_message_id) =
                if let Some(channel) = &args.channel_name {
                    if !board.channels.contains_key(channel) {
                        return Err(BoardError::Invalid(
                            "channel not found in this board".to_owned(),
                        ));
                    }
                    let last = board
                        .last_post(board.channel_posts(channel))
                        .map(|post| post.message_id.clone());
                    (channel.clone(), None, last)
                } else {
                    let thread =
                        parse_uuid(args.thread_id.as_deref().unwrap_or_default(), "thread_id")?;
                    let (root_index, post) = board.find_thread(&thread)?;
                    let mut indices = vec![root_index];
                    indices.extend(board.replies(&thread));
                    let last = board.last_post(indices).map(|post| post.message_id.clone());
                    (post.channel_name.clone(), Some(thread), last)
                };
            if let Some(thread) = &thread_id {
                board.subscribe_thread(thread, &target_agent, subscribe);
            } else {
                board.subscribe_channel(&channel_name, &target_agent, subscribe);
            }
            Ok(json!({
                "channel_name": channel_name,
                "thread_id": thread_id,
                "target_agent": target_agent,
                "enabled": subscribe,
                "last_message_id": last_message_id
            }))
        })
    }

    fn write_post(
        &self,
        caller: &str,
        request_id: &str,
        args: PostArgs,
        behavior: RequestBehavior,
    ) -> BoardResult<Value> {
        validate_post_text(&args.text)?;
        if request_id.is_empty() || request_id.len() > MAX_REQUEST_ID_BYTES {
            return Err(BoardError::Invalid(format!(
                "request ID must be 1-{MAX_REQUEST_ID_BYTES} bytes"
            )));
        }
        let destination = parse_destination(
            args.channel_name.clone(),
            args.new_channel_name.clone(),
            args.thread_id.clone(),
        )?;
        if args
            .agents_to_notify
            .as_ref()
            .is_some_and(|agents| agents.len() > MAX_RECIPIENTS)
        {
            return Err(BoardError::Invalid(
                "recipient count exceeds the board limit".to_owned(),
            ));
        }
        if behavior == RequestBehavior::SilentAppend && args.agents_to_notify.is_some() {
            return Err(BoardError::Invalid(
                "append does not accept agents_to_notify".to_owned(),
            ));
        }
        let root = self.root_for_session(caller)?;
        let ephemeral = self.store.is_ephemeral(&root.id);
        let mut explicit = BTreeSet::new();
        for reference in args.agents_to_notify.unwrap_or_default() {
            explicit.insert(self.resolve_agent(caller, Some(&reference))?);
        }
        let explicit = explicit.into_iter().collect::<Vec<_>>();
        let commit = self.mutate_board(&root.id, ephemeral, |board| {
            let request_key = format!("{caller}\u{1f}{request_id}");
            if let Some(existing) = board.requests.get(&request_key) {
                if existing.destination == destination
                    && existing.text == args.text
                    && existing.agents_to_notify == explicit
                    && existing.behavior == behavior
                {
                    let (_, post) = board.find_post(&existing.message_id)?;
                    return Ok(PostCommit {
                        metadata: post_metadata_json(post),
                        recipients: Vec::new(),
                        notice: None,
                    });
                }
                return Err(BoardError::Invalid(
                    "request ID was already used for a different board write".to_owned(),
                ));
            }

            let now = unix_ms();
            let message_id = uuid::Uuid::new_v4().to_string();
            let (channel_name, thread_id) = match &destination {
                Destination::Channel(channel) => {
                    if !board.channels.contains_key(channel) {
                        return Err(BoardError::Invalid(
                            "channel not found in this board".to_owned(),
                        ));
                    }
                    (channel.clone(), message_id.clone())
                }
                Destination::NewChannel(channel) => {
                    if board.channels.contains_key(channel) {
                        return Err(BoardError::Invalid("channel already exists".to_owned()));
                    }
                    board.channels.insert(
                        channel.clone(),
                        Channel {
                            name: channel.clone(),
                            description: None,
                            created_at_ms: now,
                            created_by: caller.to_owned(),
                        },
                    );
                    (channel.clone(), message_id.clone())
                }
                Destination::Thread(thread) => {
                    let (_, root_post) = board.find_thread(thread)?;
                    (root_post.channel_name.clone(), thread.clone())
                }
            };
            let mut recipients = BTreeSet::new();
            if behavior == RequestBehavior::Discussion {
                recipients.extend(explicit.iter().cloned());
                let subscribers = match &destination {
                    Destination::Thread(thread) => board.thread_subscriptions.get(thread),
                    Destination::Channel(channel) | Destination::NewChannel(channel) => {
                        board.channel_subscriptions.get(channel)
                    }
                };
                if let Some(subscribers) = subscribers {
                    recipients.extend(
                        subscribers
                            .iter()
                            .filter_map(|(agent, enabled)| enabled.then_some(agent.clone())),
                    );
                }
                recipients.remove(caller);
            }
            let post = StoredPost {
                message_id: message_id.clone(),
                channel_name: channel_name.clone(),
                author: caller.to_owned(),
                thread_id: thread_id.clone(),
                created_at_ms: now,
                text: args.text.clone(),
            };
            let metadata = post_metadata_json(&post);
            let notice = (!recipients.is_empty()).then(|| notification_text(&post));
            board.posts.push(post);
            if behavior == RequestBehavior::Discussion {
                board.subscribe_once(&destination, &thread_id, caller);
            }
            board.requests.insert(
                request_key,
                StoredRequest {
                    message_id,
                    destination,
                    text: args.text,
                    agents_to_notify: explicit,
                    behavior,
                },
            );
            Ok(PostCommit {
                metadata,
                recipients: recipients.into_iter().collect(),
                notice,
            })
        })?;
        if let Some(notice) = commit.notice {
            for recipient in commit.recipients {
                self.enqueue_notification(&recipient, &notice);
            }
        }
        Ok(commit.metadata)
    }

    fn enqueue_notification(&self, recipient: &str, notice: &str) {
        let Ok(meta) = self.session_meta(recipient) else {
            return;
        };
        if meta.status.as_deref() == Some("closed") {
            return;
        }
        let prompt = format!("<message_board>\n{notice}\n</message_board>");
        let steer = SteerMessage {
            text: prompt.clone(),
            attachments: Vec::new(),
            attachment_ids: Vec::new(),
            message: ChatMessage::user_with_content(vec![ContentPart::Text(prompt.clone())]),
        };
        let queued = QueuedTurn {
            id: uuid::Uuid::new_v4().to_string(),
            prompt,
            attachment_ids: Vec::new(),
        };
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(state) = sessions.get_mut(recipient) {
            if state.active_turn.is_some()
                && let Some(mailbox) = self
                    .steers
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .get(recipient)
                    .cloned()
                && mailbox.push(steer)
            {
                return;
            }
            state.queue.push_back(queued);
            let data = session_data(state);
            drop(sessions);
            if let Err(error) = self.store.save(&data) {
                eprintln!("message-board notification queue save failed for {recipient}: {error}");
            }
            return;
        }
        drop(sessions);
        let Ok(mut data) = self.store.load(recipient) else {
            return;
        };
        data.queued_turns.push(queued);
        if let Err(error) = self.store.save(&data) {
            eprintln!("message-board notification queue save failed for {recipient}: {error}");
        }
    }

    fn execute_tool(
        &self,
        session_id: &str,
        turn_id: &str,
        call_id: &str,
        kind: ToolKind,
        args: &Value,
    ) -> BoardResult<Value> {
        let request_id = format!("{turn_id}:{call_id}");
        match kind {
            ToolKind::CreateChannel => {
                self.create_channel(session_id, parse_args::<CreateChannelArgs>(args)?)
            }
            ToolKind::UpsertChannel => {
                self.upsert_channel(session_id, parse_args::<UpsertChannelArgs>(args)?)
            }
            ToolKind::GetChannels => {
                self.get_channels(session_id, parse_args::<GetChannelsArgs>(args)?)
            }
            ToolKind::ListThreads => {
                self.list_threads(session_id, parse_args::<ListThreadsArgs>(args)?)
            }
            ToolKind::SearchPosts => {
                self.search_posts(session_id, parse_args::<SearchPostsArgs>(args)?)
            }
            ToolKind::ReadThread => {
                self.read_thread(session_id, parse_args::<ReadThreadArgs>(args)?)
            }
            ToolKind::ReadPost => self.read_post(session_id, parse_args::<ReadPostArgs>(args)?),
            ToolKind::Subscribe => {
                self.set_subscription(session_id, parse_args::<SubscriptionArgs>(args)?, true)
            }
            ToolKind::Unsubscribe => {
                self.set_subscription(session_id, parse_args::<SubscriptionArgs>(args)?, false)
            }
            ToolKind::Post => self.write_post(
                session_id,
                &request_id,
                parse_args::<PostArgs>(args)?,
                RequestBehavior::Discussion,
            ),
            ToolKind::Append => {
                let args = parse_args::<AppendArgs>(args)?;
                self.write_post(
                    session_id,
                    &request_id,
                    PostArgs {
                        text: args.text,
                        channel_name: args.channel_name,
                        new_channel_name: args.new_channel_name,
                        thread_id: args.thread_id,
                        agents_to_notify: None,
                    },
                    RequestBehavior::SilentAppend,
                )
            }
        }
    }
    fn validate_tool(&self, kind: ToolKind, args: &Value) -> BoardResult<()> {
        match kind {
            ToolKind::CreateChannel => {
                let args = parse_args::<CreateChannelArgs>(args)?;
                validate_channel(&args.channel_name)?;
                if let Some(description) = &args.description {
                    validate_description(description)?;
                }
            }
            ToolKind::UpsertChannel => {
                let args = parse_args::<UpsertChannelArgs>(args)?;
                validate_channel(&args.channel_name)?;
                validate_description(&args.description)?;
            }
            ToolKind::GetChannels => {
                let args = parse_args::<GetChannelsArgs>(args)?;
                page_limit(args.limit)?;
                page_offset(args.cursor.as_deref())?;
            }
            ToolKind::ListThreads => {
                let args = parse_args::<ListThreadsArgs>(args)?;
                validate_channel(&args.channel_name)?;
                page_limit(args.limit)?;
                page_offset(args.cursor.as_deref())?;
                char_limit(args.max_chars_per_post, DEFAULT_PREVIEW_CHARS)?;
                match args.sort.as_deref().unwrap_or("created") {
                    "created" | "activity" => {}
                    other => {
                        return Err(BoardError::Invalid(format!(
                            "unsupported thread sort `{other}`"
                        )));
                    }
                }
            }
            ToolKind::SearchPosts => {
                let args = parse_args::<SearchPostsArgs>(args)?;
                if let Some(channel) = &args.channel_name {
                    validate_channel(channel)?;
                }
                page_limit(args.limit)?;
                page_offset(args.cursor.as_deref())?;
                char_limit(args.max_chars_per_post, DEFAULT_PREVIEW_CHARS)?;
                if let Some(after) = &args.after_message_id {
                    parse_uuid(after, "after_message_id")?;
                }
            }
            ToolKind::ReadThread => {
                let args = parse_args::<ReadThreadArgs>(args)?;
                parse_uuid(&args.thread_id, "thread_id")?;
                page_limit(args.limit)?;
                page_offset(args.cursor.as_deref())?;
                char_limit(args.max_chars_per_post, DEFAULT_PREVIEW_CHARS)?;
            }
            ToolKind::ReadPost => {
                let args = parse_args::<ReadPostArgs>(args)?;
                parse_uuid(&args.message_id, "message_id")?;
                if args.limit_chars == Some(0) {
                    return Err(BoardError::Invalid(
                        "limit_chars must be greater than zero".to_owned(),
                    ));
                }
            }
            ToolKind::Subscribe | ToolKind::Unsubscribe => {
                let args = parse_args::<SubscriptionArgs>(args)?;
                match (&args.channel_name, &args.thread_id) {
                    (Some(channel), None) => validate_channel(channel)?,
                    (None, Some(thread)) => {
                        parse_uuid(thread, "thread_id")?;
                    }
                    _ => {
                        return Err(BoardError::Invalid(
                            "supply exactly one of channel_name or thread_id".to_owned(),
                        ));
                    }
                }
            }
            ToolKind::Post => {
                let args = parse_args::<PostArgs>(args)?;
                validate_post_text(&args.text)?;
                parse_destination(args.channel_name, args.new_channel_name, args.thread_id)?;
                if args.agents_to_notify.as_ref().is_some_and(|agents| {
                    agents.len() > MAX_RECIPIENTS || agents.iter().any(|agent| agent.len() > 512)
                }) {
                    return Err(BoardError::Invalid(
                        "recipient count or agent reference exceeds the board limit".to_owned(),
                    ));
                }
            }
            ToolKind::Append => {
                let args = parse_args::<AppendArgs>(args)?;
                validate_post_text(&args.text)?;
                parse_destination(args.channel_name, args.new_channel_name, args.thread_id)?;
            }
        }
        Ok(())
    }
}

struct BoardTool {
    service: MessageBoardService,
    kind: ToolKind,
}

impl Tool for BoardTool {
    fn name(&self) -> &str {
        self.kind.name()
    }

    fn description(&self) -> &str {
        self.kind.description()
    }

    fn parameters(&self) -> Value {
        self.kind.parameters()
    }

    fn policy_request(&self, _args: &Value) -> Result<PolicyRequest, ToolError> {
        Ok(PolicyRequest {
            action: Action::Read,
            resource: ".kl/message-board".to_owned(),
        })
    }

    fn validate(&self, args: &Value) -> Result<(), ToolError> {
        self.service
            .validate_tool(self.kind, args)
            .map_err(ToolError::from)
    }

    fn execute(&self, context: &ToolContext<'_>, args: &Value) -> Result<ToolOutcome, ToolError> {
        let value = self.service.execute_tool(
            context.session_id,
            context.turn_id,
            context.call_id,
            self.kind,
            args,
        )?;
        let output = serde_json::to_string(&value)
            .map_err(|error| ToolError::Execution(error.to_string()))?;
        Ok(ToolOutcome::ok(
            format!("message board {}", self.kind.name()),
            output,
        ))
    }

    fn read_only(&self, _args: &Value) -> bool {
        matches!(
            self.kind,
            ToolKind::GetChannels
                | ToolKind::ListThreads
                | ToolKind::SearchPosts
                | ToolKind::ReadThread
                | ToolKind::ReadPost
        )
    }

    fn concurrency_safe(&self, args: &Value) -> bool {
        self.read_only(args)
    }

    fn defer_loading(&self) -> bool {
        true
    }

    fn max_result_chars(&self) -> usize {
        11_900
    }
}

fn remove_subscriber(
    subscriptions: &mut BTreeMap<String, BTreeMap<String, bool>>,
    session_id: &str,
) -> bool {
    let mut changed = false;
    for subscribers in subscriptions.values_mut() {
        changed |= subscribers.remove(session_id).is_some();
    }
    subscriptions.retain(|_, subscribers| !subscribers.is_empty());
    changed
}

fn parse_args<T: DeserializeOwned>(args: &Value) -> BoardResult<T> {
    serde_json::from_value(args.clone())
        .map_err(|error| BoardError::Invalid(format!("invalid arguments: {error}")))
}

fn parse_uuid(value: &str, field: &str) -> BoardResult<String> {
    uuid::Uuid::parse_str(value)
        .map(|id| id.to_string())
        .map_err(|_| BoardError::Invalid(format!("{field} must be a UUID")))
}

fn parse_destination(
    channel_name: Option<String>,
    new_channel_name: Option<String>,
    thread_id: Option<String>,
) -> BoardResult<Destination> {
    match (channel_name, new_channel_name, thread_id) {
        (Some(channel), None, None) => {
            validate_channel(&channel)?;
            Ok(Destination::Channel(channel))
        }
        (None, Some(channel), None) => {
            validate_channel(&channel)?;
            Ok(Destination::NewChannel(channel))
        }
        (None, None, Some(thread)) => Ok(Destination::Thread(parse_uuid(&thread, "thread_id")?)),
        _ => Err(BoardError::Invalid(
            "supply exactly one of channel_name, new_channel_name or thread_id".to_owned(),
        )),
    }
}

fn validate_channel(name: &str) -> BoardResult<()> {
    if name.is_empty()
        || name.len() > MAX_CHANNEL_BYTES
        || name.trim() != name
        || name.chars().any(char::is_control)
    {
        return Err(BoardError::Invalid(format!(
            "channel names must contain 1-{MAX_CHANNEL_BYTES} bytes without edge whitespace or control characters"
        )));
    }
    Ok(())
}

fn validate_description(description: &str) -> BoardResult<()> {
    if description.len() > MAX_DESCRIPTION_BYTES {
        return Err(BoardError::Invalid(format!(
            "channel descriptions must contain at most {MAX_DESCRIPTION_BYTES} UTF-8 bytes"
        )));
    }
    Ok(())
}

fn validate_post_text(text: &str) -> BoardResult<()> {
    if text.is_empty() || text.len() > MAX_POST_BYTES {
        return Err(BoardError::Invalid(format!(
            "post text must be non-empty and at most {MAX_POST_BYTES} bytes"
        )));
    }
    Ok(())
}

fn page_limit(limit: Option<u32>) -> BoardResult<usize> {
    match limit {
        Some(0) => Err(BoardError::Invalid(
            "limit must be greater than zero".to_owned(),
        )),
        Some(limit) => Ok((limit as usize).min(MAX_PAGE_LIMIT)),
        None => Ok(DEFAULT_PAGE_LIMIT),
    }
}

fn char_limit(value: Option<u32>, default: usize) -> BoardResult<usize> {
    match value {
        Some(0) => Err(BoardError::Invalid(
            "character limit must be greater than zero".to_owned(),
        )),
        Some(value) => Ok((value as usize).min(MAX_PREVIEW_CHARS)),
        None => Ok(default),
    }
}

fn page_offset(cursor: Option<&str>) -> BoardResult<usize> {
    match cursor {
        None => Ok(0),
        Some(cursor) => cursor
            .parse::<usize>()
            .map_err(|_| BoardError::Invalid("invalid cursor".to_owned())),
    }
}

fn page_json(items: Vec<Value>, offset: usize, limit: usize) -> Value {
    let total = items.len();
    let start = offset.min(total);
    let mut results = Vec::new();
    let mut bytes = 128usize;
    for item in items.into_iter().skip(start).take(limit) {
        let size = serde_json::to_vec(&item)
            .map(|value| value.len())
            .unwrap_or(usize::MAX)
            + 1;
        if !results.is_empty() && bytes.saturating_add(size) > JSON_OUTPUT_BUDGET {
            break;
        }
        bytes = bytes.saturating_add(size);
        results.push(item);
    }
    let next = start + results.len();
    let has_more = next < total;
    json!({
        "results": results,
        "n_returned": results.len(),
        "has_more": has_more,
        "next_cursor": has_more.then(|| next.to_string())
    })
}

fn channel_summary_json(board: &Board, channel_name: &str) -> Value {
    let channel = &board.channels[channel_name];
    let posts = board.channel_posts(channel_name);
    let last = board
        .last_post(posts.iter().copied())
        .map(|post| post.message_id.clone());
    let mut value = json!({
        "channel_name": channel.name,
        "created_at": iso_time(channel.created_at_ms),
        "created_by": channel.created_by,
        "message_count": posts.len(),
        "last_message_id": last
    });
    if let Some(description) = &channel.description {
        value["description"] = json!(description);
    }
    value
}

fn thread_summary_json(board: &Board, index: usize, max_chars: usize) -> Value {
    let root = &board.posts[index];
    let replies = board.replies(&root.message_id);
    let latest = board.last_post(replies.iter().copied());
    let last_activity_ms = latest.map_or(root.created_at_ms, |reply| {
        root.created_at_ms.max(reply.created_at_ms)
    });
    json!({
        "thread_id": root.message_id,
        "root_post": post_preview_json(root, max_chars),
        "reply_count": replies.len(),
        "last_activity_at": iso_time(last_activity_ms),
        "latest_reply": latest.map(|post| post_preview_json(post, max_chars))
    })
}

fn post_metadata_json(post: &StoredPost) -> Value {
    json!({
        "message_id": post.message_id,
        "channel_name": post.channel_name,
        "author": post.author,
        "thread_id": post.thread_id,
        "created_at": iso_time(post.created_at_ms)
    })
}

fn post_preview_json(post: &StoredPost, max_chars: usize) -> Value {
    let n_chars = post.text.chars().count();
    let text_preview = post.text.chars().take(max_chars).collect::<String>();
    json!({
        "message_id": post.message_id,
        "channel_name": post.channel_name,
        "author": post.author,
        "thread_id": post.thread_id,
        "created_at": iso_time(post.created_at_ms),
        "text_preview": text_preview,
        "n_chars": n_chars,
        "truncated": n_chars > max_chars
    })
}

fn notification_text(post: &StoredPost) -> String {
    let n_chars = post.text.chars().count();
    let preview = post.text.chars().take(150).collect::<String>();
    let suffix = if n_chars > 150 {
        "\n[Use read_post for the rest.]"
    } else {
        ""
    };
    format!(
        "Message Type: CHANNEL_POST\nSender: {}\nChannel: {}\nMessage ID: {}\nThread ID: {}\nPayload:\n{preview}{suffix}",
        post.author, post.channel_name, post.message_id, post.thread_id
    )
}

fn iso_time(milliseconds: i64) -> String {
    chrono::DateTime::from_timestamp_millis(milliseconds)
        .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_else(|| "1970-01-01T00:00:00.000Z".to_owned())
}
#[cfg(test)]
mod tests {
    use super::*;
    use kl_sandbox::SandboxConfig;

    type TestSessions = Arc<Mutex<HashMap<String, SessionState>>>;
    type TestSteers = Arc<Mutex<HashMap<String, Arc<SteerMailbox>>>>;

    fn state(meta: SessionMeta) -> SessionState {
        SessionState {
            meta,
            messages: Vec::new(),
            context_start: 0,
            hook_context: hooks::HookOutput::default(),
            active_turn: None,
            approval_rules: Vec::new(),
            queue: VecDeque::new(),
            goal: None,
            goal_turn_started: None,
            discovered_tools: Arc::new(Mutex::new(HashSet::new())),
            permission_grants: Vec::new(),
        }
    }

    fn fixture() -> (
        tempfile::TempDir,
        Arc<SessionStore>,
        TestSessions,
        TestSteers,
        MessageBoardService,
        SessionMeta,
        SessionMeta,
    ) {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(SessionStore::new(temp.path()).unwrap());
        let root = store
            .create(".", "scripted", "scripted", "medium")
            .unwrap()
            .meta;
        let child = store
            .create_subagent(
                &root.id,
                ".",
                "scripted",
                "scripted",
                "medium",
                Some("worker"),
            )
            .unwrap()
            .meta;
        let sessions = Arc::new(Mutex::new(HashMap::from([
            (root.id.clone(), state(root.clone())),
            (child.id.clone(), state(child.clone())),
        ])));
        let steers = Arc::new(Mutex::new(HashMap::new()));
        let service = MessageBoardService::open(
            temp.path().join("message_board.json"),
            sessions.clone(),
            store.clone(),
            steers.clone(),
        )
        .unwrap();
        (temp, store, sessions, steers, service, root, child)
    }

    #[test]
    fn channels_posts_subscriptions_delivery_and_replay_round_trip() {
        let (temp, store, sessions, steers, service, root, child) = fixture();
        service
            .create_channel(
                &root.id,
                CreateChannelArgs {
                    channel_name: "general".to_owned(),
                    description: Some("coordination".to_owned()),
                    subscribe: None,
                },
            )
            .unwrap();
        service
            .set_subscription(
                &child.id,
                SubscriptionArgs {
                    channel_name: Some("general".to_owned()),
                    thread_id: None,
                    target_agent: None,
                },
                true,
            )
            .unwrap();

        let posted = service
            .write_post(
                &child.id,
                "post-1",
                PostArgs {
                    text: "hello from worker".to_owned(),
                    channel_name: Some("general".to_owned()),
                    new_channel_name: None,
                    thread_id: None,
                    agents_to_notify: None,
                },
                RequestBehavior::Discussion,
            )
            .unwrap();
        let message_id = posted["message_id"].as_str().unwrap().to_owned();
        assert_eq!(posted["author"], child.id);
        {
            let sessions = sessions.lock().unwrap();
            let root_queue = &sessions[&root.id].queue;
            assert_eq!(root_queue.len(), 1);
            assert!(root_queue[0].prompt.contains("CHANNEL_POST"));
            assert!(root_queue[0].prompt.contains("hello from worker"));
        }

        let retry = service
            .write_post(
                &child.id,
                "post-1",
                PostArgs {
                    text: "hello from worker".to_owned(),
                    channel_name: Some("general".to_owned()),
                    new_channel_name: None,
                    thread_id: None,
                    agents_to_notify: None,
                },
                RequestBehavior::Discussion,
            )
            .unwrap();
        assert_eq!(retry["message_id"], message_id);
        assert_eq!(sessions.lock().unwrap()[&root.id].queue.len(), 1);
        assert!(
            service
                .write_post(
                    &child.id,
                    "post-1",
                    PostArgs {
                        text: "changed".to_owned(),
                        channel_name: Some("general".to_owned()),
                        new_channel_name: None,
                        thread_id: None,
                        agents_to_notify: None,
                    },
                    RequestBehavior::Discussion,
                )
                .is_err()
        );

        let child_mailbox = Arc::new(SteerMailbox::new());
        {
            let mut sessions = sessions.lock().unwrap();
            sessions.get_mut(&child.id).unwrap().active_turn = Some("child-turn".to_owned());
            steers
                .lock()
                .unwrap()
                .insert(child.id.clone(), child_mailbox.clone());
        }
        service
            .write_post(
                &root.id,
                "reply-1",
                PostArgs {
                    text: "acknowledged".to_owned(),
                    channel_name: None,
                    new_channel_name: None,
                    thread_id: Some(message_id.clone()),
                    agents_to_notify: None,
                },
                RequestBehavior::Discussion,
            )
            .unwrap();
        assert!(sessions.lock().unwrap()[&child.id].queue.is_empty());
        assert_eq!(child_mailbox.drain().len(), 1);

        service
            .write_post(
                &root.id,
                "append-1",
                PostArgs {
                    text: "证据🦀 silent evidence".to_owned(),
                    channel_name: None,
                    new_channel_name: None,
                    thread_id: Some(message_id.clone()),
                    agents_to_notify: None,
                },
                RequestBehavior::SilentAppend,
            )
            .unwrap();
        assert!(sessions.lock().unwrap()[&child.id].queue.is_empty());
        assert!(child_mailbox.drain().is_empty());

        let thread = service
            .read_thread(
                &root.id,
                ReadThreadArgs {
                    thread_id: message_id.clone(),
                    limit: None,
                    cursor: None,
                    max_chars_per_post: Some(12),
                },
            )
            .unwrap();
        assert_eq!(thread["n_returned"], 2);
        assert_eq!(thread["root_post"]["truncated"], true);
        let search = service
            .search_posts(
                &root.id,
                SearchPostsArgs {
                    channel_name: Some("general".to_owned()),
                    query: Some("evidence".to_owned()),
                    after_message_id: None,
                    author: None,
                    limit: Some(1),
                    cursor: None,
                    max_chars_per_post: None,
                },
            )
            .unwrap();
        assert_eq!(search["n_returned"], 1);
        assert_eq!(search["results"][0]["author"], root.id);
        let content = service
            .read_post(
                &root.id,
                ReadPostArgs {
                    message_id: search["results"][0]["message_id"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                    offset_chars: Some(1),
                    limit_chars: Some(2),
                },
            )
            .unwrap();
        assert_eq!(content["text"], "据🦀");
        let first = service
            .search_posts(
                &root.id,
                SearchPostsArgs {
                    channel_name: Some("general".to_owned()),
                    query: None,
                    after_message_id: None,
                    author: None,
                    limit: Some(1),
                    cursor: None,
                    max_chars_per_post: None,
                },
            )
            .unwrap();
        assert_eq!(first["has_more"], true);
        let cursor = first["next_cursor"].as_str().unwrap().to_owned();
        let second = service
            .search_posts(
                &root.id,
                SearchPostsArgs {
                    channel_name: Some("general".to_owned()),
                    query: None,
                    after_message_id: None,
                    author: None,
                    limit: Some(1),
                    cursor: Some(cursor),
                    max_chars_per_post: None,
                },
            )
            .unwrap();
        assert_eq!(second["n_returned"], 1);
        assert_ne!(
            first["results"][0]["message_id"],
            second["results"][0]["message_id"]
        );

        drop(service);
        let reopened = MessageBoardService::open(
            temp.path().join("message_board.json"),
            sessions,
            store,
            steers,
        )
        .unwrap();
        assert_eq!(
            reopened
                .get_channels(
                    &root.id,
                    GetChannelsArgs {
                        query: Some("gen".to_owned()),
                        recent_first: None,
                        limit: None,
                        cursor: None,
                    },
                )
                .unwrap()["results"][0]["message_count"],
            3
        );
    }

    #[test]
    fn board_tools_are_deferred_validated_and_executable() {
        let (temp, _store, _sessions, _steers, service, root, _child) = fixture();
        assert_eq!(service.tools().len(), TOOL_NAMES.len());
        assert!(service.tools().iter().all(|tool| tool.defer_loading()));

        let create = service
            .tools()
            .into_iter()
            .find(|tool| tool.name() == "create_channel")
            .unwrap();
        assert!(
            create
                .validate(&json!({"channel_name": " bad ", "description": "x"}))
                .is_err()
        );
        let policy = PolicyEngine::new(temp.path(), Default::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let sandbox = Arc::new(SandboxManager::probe(&SandboxConfig::default()));
        let context = ToolContext {
            policy: &policy,
            cancel: &cancel,
            sandbox,
            timeout: Duration::from_secs(1),
            max_output_bytes: 30_000,
            turn_id: "turn-1",
            call_id: "call-1",
            session_id: &root.id,
            prompt_cache_key: None,
            input: None,
            permissions: None,
        };
        let outcome = create
            .execute(&context, &json!({"channel_name": "work"}))
            .unwrap();
        assert!(outcome.success);
        assert_eq!(
            serde_json::from_str::<Value>(&outcome.output).unwrap()["channel_name"],
            "work"
        );
    }

    #[test]
    fn board_rejects_other_trees_side_sessions_and_ephemeral_persistence() {
        let (_temp, store, sessions, _steers, service, root, child) = fixture();
        let other_root = store
            .create(".", "scripted", "scripted", "medium")
            .unwrap()
            .meta;
        let other_child = store
            .create_subagent(
                &other_root.id,
                ".",
                "scripted",
                "scripted",
                "medium",
                Some("outsider"),
            )
            .unwrap()
            .meta;
        assert!(service.resolve_agent(&child.id, Some("outsider")).is_err());
        assert_eq!(
            service.resolve_agent(&child.id, Some("root")).unwrap(),
            root.id
        );

        let side = store
            .create_side(&root.id, ".", "scripted", "scripted", "medium")
            .unwrap()
            .meta;
        sessions
            .lock()
            .unwrap()
            .insert(side.id.clone(), state(side.clone()));
        assert!(
            service
                .create_channel(
                    &side.id,
                    CreateChannelArgs {
                        channel_name: "forbidden".to_owned(),
                        description: None,
                        subscribe: None,
                    },
                )
                .is_err()
        );

        let ephemeral = store
            .create_ephemeral(".", "scripted", "scripted", "medium")
            .unwrap()
            .meta;
        sessions
            .lock()
            .unwrap()
            .insert(ephemeral.id.clone(), state(ephemeral.clone()));
        service
            .create_channel(
                &ephemeral.id,
                CreateChannelArgs {
                    channel_name: "memory-only".to_owned(),
                    description: None,
                    subscribe: None,
                },
            )
            .unwrap();
        assert!(
            !std::fs::read_to_string(service.path.clone())
                .unwrap_or_default()
                .contains("memory-only")
        );
        assert_ne!(other_child.id, child.id);
    }
}
