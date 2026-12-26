use super::{ClientError, ClientOptions};
use serde_json::Value;
use std::path::{Path, PathBuf};
pub fn resolve_home(options: &ClientOptions) -> PathBuf {
    if let Some(path) = &options.home_path {
        return std::path::absolute(path).unwrap_or_else(|_| path.clone());
    }
    if let Some(path) = env_non_empty("KL_HOME") {
        let path = PathBuf::from(path);
        return std::path::absolute(&path).unwrap_or(path);
    }
    let profile = env_non_empty("USERPROFILE")
        .or_else(|| env_non_empty("HOME"))
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|path| path.to_string_lossy().into_owned())
        });
    let base = profile
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(".kl")
}

pub fn discover_endpoint(home: &Path) -> Option<String> {
    let bytes = std::fs::read(home.join("server.json")).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value
        .get("endpoint")
        .and_then(Value::as_str)
        .filter(|endpoint| !endpoint.trim().is_empty())
        .map(str::to_owned)
}

pub fn locate_core(explicit: Option<&Path>) -> Result<PathBuf, ClientError> {
    let name = if cfg!(windows) {
        "kl-core.exe"
    } else {
        "kl-core"
    };
    let mut candidates = Vec::new();
    if let Some(path) = explicit {
        candidates.push(normalize_core_path(path, name));
    }
    if let Some(path) = env_non_empty("KL_CORE_PATH") {
        candidates.push(normalize_core_path(Path::new(&path), name));
    }
    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            candidates.push(directory.join(name));
        }
        for directory in executable.ancestors().take(8) {
            candidates.push(directory.join("target").join("debug").join(name));
            candidates.push(directory.join("target").join("release").join(name));
        }
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| {
            ClientError::Io(format!(
                "could not find {name}; build it with `cargo build` or pass --core <path>"
            ))
        })
}

fn normalize_core_path(path: &Path, name: &str) -> PathBuf {
    if path.is_dir() {
        path.join(name)
    } else {
        path.to_path_buf()
    }
}

pub(super) fn absolute_string(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

pub(super) fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
