//! Persistent content cache for `session.search`.

use kl_store::{SessionData, SessionMeta, SessionStore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

const INDEX_VERSION: u32 = 1;
const INDEX_FILE: &str = "session_search_index.json";

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct SearchIndex {
    version: u32,
    sessions: BTreeMap<String, IndexedSession>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct IndexedSession {
    meta: SessionMeta,
    archived: bool,
    len: u64,
    modified_ns: u64,
    pub(crate) readable: bool,
    pub(crate) messages: Vec<Value>,
}

struct ExpectedSession {
    meta: SessionMeta,
    archived: bool,
    len: u64,
    modified_ns: u64,
}

impl IndexedSession {
    fn matches(&self, expected: &ExpectedSession) -> bool {
        self.meta == expected.meta
            && self.archived == expected.archived
            && self.len == expected.len
            && self.modified_ns == expected.modified_ns
    }
}

impl SearchIndex {
    pub(crate) fn load_or_rebuild(
        home: &Path,
        store: &SessionStore,
        sources: &[(SessionMeta, bool)],
    ) -> Self {
        let path = home.join(INDEX_FILE);
        let expected = expected_sessions(store, sources);
        if let Ok(bytes) = fs::read(&path) {
            if let Ok(index) = serde_json::from_slice::<Self>(&bytes) {
                if index.version == INDEX_VERSION
                    && index.sessions.len() == expected.len()
                    && expected.iter().all(|(id, source)| {
                        index
                            .sessions
                            .get(id)
                            .is_some_and(|entry| entry.matches(source))
                    })
                {
                    return index;
                }
            }
        }
        let index = rebuild(store, &expected);
        if let Ok(bytes) = serde_json::to_vec(&index) {
            // A read-only home must not make search or session recovery fail.
            let _ = super::write_file_atomic(&path, &bytes);
        }
        index
    }

    pub(crate) fn get(&self, session_id: &str) -> Option<&IndexedSession> {
        self.sessions.get(session_id)
    }
}

fn expected_sessions(
    store: &SessionStore,
    sources: &[(SessionMeta, bool)],
) -> BTreeMap<String, ExpectedSession> {
    let mut expected = BTreeMap::new();
    for (meta, archived) in sources {
        let Some(stamp) = rollout_stamp(store.stored_path(&meta.id).ok().as_deref()) else {
            continue;
        };
        expected.insert(
            meta.id.clone(),
            ExpectedSession {
                meta: meta.clone(),
                archived: *archived,
                len: stamp.0,
                modified_ns: stamp.1,
            },
        );
    }
    expected
}

fn rebuild(store: &SessionStore, expected: &BTreeMap<String, ExpectedSession>) -> SearchIndex {
    let mut sessions = BTreeMap::new();
    for (id, source) in expected {
        let (readable, messages) = match store.load(id) {
            Ok(SessionData { messages, .. }) => (true, messages),
            Err(_) => (false, Vec::new()),
        };
        sessions.insert(
            id.clone(),
            IndexedSession {
                meta: source.meta.clone(),
                archived: source.archived,
                len: source.len,
                modified_ns: source.modified_ns,
                readable,
                messages,
            },
        );
    }
    SearchIndex {
        version: INDEX_VERSION,
        sessions,
    }
}

fn rollout_stamp(path: Option<&Path>) -> Option<(u64, u64)> {
    let metadata = fs::metadata(path?).ok()?;
    let modified_ns = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos()
        .min(u64::MAX as u128) as u64;
    Some((metadata.len(), modified_ns))
}
