use crate::ToolError;
use kl_policy::{PermissionGlob, PermissionOverlay, PolicyEngine, resolve_workspace_path};
use kl_protocol::{
    FileSystemAccessMode, FileSystemPath, FileSystemPermissions, FileSystemSandboxEntry,
    FileSystemSpecialPath, NetworkPermissions, RequestPermissionProfile,
};
use kl_sandbox::SandboxPolicy;
use std::path::{Component, Path, PathBuf};

pub fn normalize_request_profile(
    workspace: &Path,
    profile: &RequestPermissionProfile,
) -> Result<RequestPermissionProfile, ToolError> {
    let network = profile
        .network
        .clone()
        .filter(|network| !network.is_empty());
    let file_system = match &profile.file_system {
        Some(file_system) => {
            let mut entries = Vec::new();
            for entry in &file_system.entries {
                let path = match &entry.path {
                    FileSystemPath::Path { path } => FileSystemPath::Path {
                        path: resolve_permission_path(workspace, path)?,
                    },
                    FileSystemPath::GlobPattern { pattern } => {
                        if entry.access != FileSystemAccessMode::Deny {
                            return Err(ToolError::InvalidArgs(
                                "glob file system permissions only support deny access".to_owned(),
                            ));
                        }
                        FileSystemPath::GlobPattern {
                            pattern: normalize_glob_pattern(workspace, pattern),
                        }
                    }
                    FileSystemPath::Special { value } => {
                        validate_special_path(workspace, value)?;
                        FileSystemPath::Special {
                            value: value.clone(),
                        }
                    }
                };
                let normalized = FileSystemSandboxEntry {
                    path,
                    access: entry.access,
                    missing_path_behavior: entry.missing_path_behavior,
                };
                if !entries.contains(&normalized) {
                    entries.push(normalized);
                }
            }
            (!entries.is_empty()).then_some(FileSystemPermissions {
                entries,
                glob_scan_max_depth: file_system.glob_scan_max_depth,
            })
        }
        None => None,
    };
    Ok(RequestPermissionProfile {
        network,
        file_system,
    })
}

pub fn intersect_request_profiles(
    workspace: &Path,
    requested: &RequestPermissionProfile,
    granted: &RequestPermissionProfile,
) -> RequestPermissionProfile {
    let Ok(requested) = normalize_request_profile(workspace, requested) else {
        return RequestPermissionProfile::default();
    };
    let Ok(granted) = normalize_request_profile(workspace, granted) else {
        return RequestPermissionProfile::default();
    };
    let network = match (&requested.network, &granted.network) {
        (
            Some(NetworkPermissions {
                enabled: Some(true),
            }),
            Some(NetworkPermissions {
                enabled: Some(true),
            }),
        ) => Some(NetworkPermissions {
            enabled: Some(true),
        }),
        _ => None,
    };
    let file_system = match (requested.file_system.as_ref(), granted.file_system.as_ref()) {
        (Some(requested_fs), Some(granted_fs)) => {
            intersect_file_systems(workspace, requested_fs, granted_fs)
        }
        _ => None,
    };
    RequestPermissionProfile {
        network,
        file_system,
    }
}

pub fn apply_permission_profile(
    policy: &PolicyEngine,
    profile: &RequestPermissionProfile,
) -> RequestPermissionProfile {
    let Ok(normalized) = normalize_request_profile(policy.workspace(), profile) else {
        return RequestPermissionProfile::default();
    };
    let overlay = permission_overlay(policy.workspace(), &normalized);
    policy.apply_permission_overlay(&overlay);
    normalized
}

pub fn permission_overlay(
    workspace: &Path,
    profile: &RequestPermissionProfile,
) -> PermissionOverlay {
    let mut overlay = PermissionOverlay {
        allow_network: profile
            .network
            .as_ref()
            .and_then(|network| network.enabled)
            .unwrap_or(false),
        ..PermissionOverlay::default()
    };
    let Some(file_system) = &profile.file_system else {
        return overlay;
    };
    for entry in &file_system.entries {
        if let FileSystemPath::GlobPattern { pattern } = &entry.path {
            if entry.access == FileSystemAccessMode::Deny {
                overlay.deny_globs.push(PermissionGlob {
                    pattern: pattern.clone(),
                    max_depth: file_system.glob_scan_max_depth,
                });
            }
            continue;
        }
        let Some(path) = entry_path(workspace, entry) else {
            continue;
        };
        let roots = match entry.access {
            FileSystemAccessMode::Read => &mut overlay.read_roots,
            FileSystemAccessMode::Write => &mut overlay.write_roots,
            FileSystemAccessMode::Deny => &mut overlay.deny_roots,
        };
        push_unique(roots, path);
    }
    overlay
}

pub fn sandbox_policy(policy: &PolicyEngine) -> SandboxPolicy {
    let mut sandbox = SandboxPolicy::workspace(policy.workspace());
    let overlay = policy.permission_overlay();
    for root in overlay.read_roots {
        push_unique(&mut sandbox.read_roots, root);
    }
    for root in overlay.write_roots {
        push_unique(&mut sandbox.read_roots, root.clone());
        push_unique(&mut sandbox.write_roots, root);
    }
    for root in overlay.deny_roots {
        push_unique(&mut sandbox.deny_paths, root);
    }
    for glob in overlay.deny_globs {
        for path in expand_deny_glob(&glob.pattern, glob.max_depth) {
            push_unique(&mut sandbox.deny_paths, path);
        }
    }
    sandbox.allow_network = overlay.allow_network;
    sandbox
}

fn intersect_file_systems(
    workspace: &Path,
    requested: &FileSystemPermissions,
    granted: &FileSystemPermissions,
) -> Option<FileSystemPermissions> {
    let mut entries = Vec::new();
    for entry in requested
        .entries
        .iter()
        .chain(&granted.entries)
        .filter(|entry| entry.access == FileSystemAccessMode::Deny)
    {
        push_unique(&mut entries, entry.clone());
    }
    for entry in granted
        .entries
        .iter()
        .filter(|entry| entry.access != FileSystemAccessMode::Deny)
    {
        if requested
            .entries
            .iter()
            .any(|requested| entry_covers(workspace, requested, entry))
        {
            push_unique(&mut entries, entry.clone());
        }
    }
    if entries.is_empty() {
        return None;
    }
    let glob_scan_max_depth = match (requested.glob_scan_max_depth, granted.glob_scan_max_depth) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (left, right) => left.or(right),
    };
    Some(FileSystemPermissions {
        entries,
        glob_scan_max_depth,
    })
}

fn entry_covers(
    workspace: &Path,
    requested: &FileSystemSandboxEntry,
    granted: &FileSystemSandboxEntry,
) -> bool {
    let access_covers = matches!(
        (requested.access, granted.access),
        (FileSystemAccessMode::Read, FileSystemAccessMode::Read)
            | (FileSystemAccessMode::Write, FileSystemAccessMode::Read)
            | (FileSystemAccessMode::Write, FileSystemAccessMode::Write)
    );
    if !access_covers {
        return false;
    }
    if requested.path == granted.path {
        return true;
    }
    match (&requested.path, &granted.path) {
        (FileSystemPath::Path { path: requested }, FileSystemPath::Path { path: granted }) => {
            path_is_within(Path::new(requested), Path::new(granted))
        }
        (
            FileSystemPath::Special { value: requested },
            FileSystemPath::Special { value: granted },
        ) => match (
            resolve_special_path(workspace, requested),
            resolve_special_path(workspace, granted),
        ) {
            (Some(requested), Some(granted)) => path_is_within(&requested, &granted),
            _ => requested == granted,
        },
        (FileSystemPath::Special { value: requested }, FileSystemPath::Path { path: granted }) => {
            resolve_special_path(workspace, requested)
                .is_some_and(|requested| path_is_within(&requested, Path::new(granted)))
        }
        _ => false,
    }
}

fn entry_path(workspace: &Path, entry: &FileSystemSandboxEntry) -> Option<PathBuf> {
    match &entry.path {
        FileSystemPath::Path { path } => Some(PathBuf::from(path)),
        FileSystemPath::Special { value } => resolve_special_path(workspace, value),
        FileSystemPath::GlobPattern { .. } => None,
    }
}

fn resolve_permission_path(workspace: &Path, raw: &str) -> Result<String, ToolError> {
    let expanded = expand_home(raw)?;
    resolve_workspace_path(workspace, &expanded.to_string_lossy())
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|error| ToolError::InvalidArgs(error.to_string()))
}

fn expand_home(raw: &str) -> Result<PathBuf, ToolError> {
    if raw == "~" || raw.starts_with("~/") || raw.starts_with("~\\") {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .ok_or_else(|| {
                ToolError::InvalidArgs(
                    "cannot expand home directory for permission path".to_owned(),
                )
            })?;
        if raw == "~" {
            return Ok(PathBuf::from(home));
        }
        return Ok(PathBuf::from(home).join(&raw[2..]));
    }
    Ok(PathBuf::from(raw))
}

fn validate_special_path(workspace: &Path, value: &FileSystemSpecialPath) -> Result<(), ToolError> {
    match value {
        FileSystemSpecialPath::InheritedMetadata { .. } => Err(ToolError::InvalidArgs(
            "inherited metadata is not a grantable permission path".to_owned(),
        )),
        FileSystemSpecialPath::ProjectRoots {
            subpath: Some(subpath),
        } => {
            let path = resolve_project_roots(workspace, Some(subpath))?;
            if !path_is_within(workspace, &path) {
                return Err(ToolError::InvalidArgs(
                    "project_roots permission must stay inside the workspace".to_owned(),
                ));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn resolve_special_path(workspace: &Path, value: &FileSystemSpecialPath) -> Option<PathBuf> {
    match value {
        FileSystemSpecialPath::Root => Some(filesystem_root(workspace)),
        FileSystemSpecialPath::ProjectRoots { subpath } => {
            resolve_project_roots(workspace, subpath.as_deref()).ok()
        }
        FileSystemSpecialPath::Tmpdir => {
            let temp = std::env::temp_dir();
            resolve_workspace_path(workspace, &temp.to_string_lossy()).ok()
        }
        FileSystemSpecialPath::SlashTmp if cfg!(unix) => {
            resolve_workspace_path(workspace, "/tmp").ok()
        }
        FileSystemSpecialPath::SlashTmp
        | FileSystemSpecialPath::Minimal
        | FileSystemSpecialPath::InheritedMetadata { .. }
        | FileSystemSpecialPath::Unknown { .. } => None,
    }
}

fn resolve_project_roots(workspace: &Path, subpath: Option<&str>) -> Result<PathBuf, ToolError> {
    let Some(subpath) = subpath.filter(|value| !value.trim().is_empty()) else {
        return Ok(workspace.to_path_buf());
    };
    let requested = Path::new(subpath);
    if requested.is_absolute() {
        return Err(ToolError::InvalidArgs(
            "project_roots subpath must be relative".to_owned(),
        ));
    }
    let candidate = normalize_components(&workspace.join(requested));
    if !path_is_within(workspace, &candidate) {
        return Err(ToolError::InvalidArgs(
            "project_roots subpath escapes the workspace".to_owned(),
        ));
    }
    resolve_workspace_path(workspace, &candidate.to_string_lossy())
        .map_err(|error| ToolError::InvalidArgs(error.to_string()))
}

fn normalize_glob_pattern(workspace: &Path, pattern: &str) -> String {
    let raw = if pattern == "~" || pattern.starts_with("~/") || pattern.starts_with("~\\") {
        expand_home(pattern)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| pattern.to_owned())
    } else {
        pattern.to_owned()
    };
    let combined = if Path::new(&raw).is_absolute() {
        raw
    } else {
        format!("{}/{}", normalize_slashes(workspace), raw)
    };
    canonicalize_glob_prefix(&normalize_pattern_components(&combined))
}

fn canonicalize_glob_prefix(pattern: &str) -> String {
    let mut literal = PathBuf::new();
    let mut suffix = Vec::new();
    for component in Path::new(pattern).components() {
        if !suffix.is_empty() {
            suffix.push(component.as_os_str().to_string_lossy().into_owned());
            continue;
        }
        match component {
            Component::Prefix(prefix) => literal.push(prefix.as_os_str()),
            Component::RootDir => literal.push(std::path::MAIN_SEPARATOR.to_string()),
            Component::Normal(part) => {
                let piece = part.to_string_lossy();
                let candidate = literal.join(part);
                if contains_glob_meta(&piece) && !candidate.exists() {
                    suffix.push(piece.into_owned());
                } else {
                    literal.push(part);
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                literal.pop();
            }
        }
    }
    let literal_text = normalize_slashes(&literal);
    let canonical = resolve_workspace_path(&literal, &literal_text)
        .map(|path| normalize_slashes(&path))
        .unwrap_or(literal_text);
    let escaped = globset::escape(&canonical);
    if suffix.is_empty() {
        escaped
    } else {
        format!("{}/{}", escaped.trim_end_matches('/'), suffix.join("/"))
    }
}

fn contains_glob_meta(value: &str) -> bool {
    value.contains(['*', '?', '[', '{'])
}

fn normalize_pattern_components(pattern: &str) -> String {
    let pattern = pattern.replace('\\', "/");
    let (prefix, rest) = if pattern.starts_with('/') {
        ("/".to_owned(), &pattern[1..])
    } else if pattern.len() >= 3 && pattern.as_bytes()[1] == b':' && pattern.as_bytes()[2] == b'/' {
        (pattern[..3].to_owned(), &pattern[3..])
    } else if pattern.len() >= 2 && pattern.as_bytes()[1] == b':' {
        (pattern[..2].to_owned(), &pattern[2..])
    } else {
        (String::new(), pattern.as_str())
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            value => parts.push(value),
        }
    }
    format!("{prefix}{}", parts.join("/"))
}

fn normalize_slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn expand_deny_glob(pattern: &str, max_depth: Option<usize>) -> Vec<PathBuf> {
    let Ok(glob) = globset::GlobBuilder::new(pattern)
        .literal_separator(true)
        .case_insensitive(cfg!(windows))
        .build()
    else {
        return Vec::new();
    };
    let matcher = glob.compile_matcher();
    let wildcard = first_unescaped_glob(pattern);
    let literal = unescape_literal_glob(wildcard.map_or(pattern, |index| &pattern[..index]));
    let literal_path = Path::new(&literal);
    let mut base = if literal_path.is_dir() {
        literal_path.to_path_buf()
    } else {
        literal_path.parent().unwrap_or(literal_path).to_path_buf()
    };
    while !base.exists() {
        if !base.pop() {
            return Vec::new();
        }
    }
    let mut walker = walkdir::WalkDir::new(base).follow_links(false);
    if let Some(depth) = max_depth {
        walker = walker.max_depth(depth.saturating_add(1));
    }
    walker
        .into_iter()
        .filter_map(Result::ok)
        .map(|entry| entry.into_path())
        .filter(|path| matcher.is_match(normalize_match_path(path)))
        .collect()
}

fn first_unescaped_glob(pattern: &str) -> Option<usize> {
    let bytes = pattern.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'['
            && index + 2 < bytes.len()
            && bytes[index + 2] == b']'
            && matches!(bytes[index + 1], b'*' | b'?' | b'[' | b']' | b'{' | b'}')
        {
            index += 3;
            continue;
        }
        if matches!(bytes[index], b'*' | b'?' | b'[' | b'{') {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn unescape_literal_glob(pattern: &str) -> String {
    let mut output = String::with_capacity(pattern.len());
    let mut chars = pattern.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '[' {
            let mut rest = chars.clone();
            if let (Some(inner), Some(']')) = (rest.next(), rest.next()) {
                if matches!(inner, '*' | '?' | '[' | ']' | '{' | '}') {
                    output.push(inner);
                    chars = rest;
                    continue;
                }
            }
        }
        output.push(character);
    }
    output
}

fn normalize_match_path(path: &Path) -> String {
    let value = path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned();
    if cfg!(windows) {
        value.to_lowercase()
    } else {
        value
    }
}

fn filesystem_root(workspace: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let mut root = PathBuf::new();
        for component in workspace.components() {
            match component {
                Component::Prefix(prefix) => root.push(prefix.as_os_str()),
                Component::RootDir => {
                    root.push("\\");
                    break;
                }
                _ => break,
            }
        }
        if root.as_os_str().is_empty() {
            PathBuf::from("\\")
        } else {
            root
        }
    }
    #[cfg(not(windows))]
    {
        let _ = workspace;
        PathBuf::from("/")
    }
}

fn normalize_components(path: &Path) -> PathBuf {
    let mut output = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                output.pop();
            }
            other => output.push(other.as_os_str()),
        }
    }
    output
}

fn path_is_within(root: &Path, candidate: &Path) -> bool {
    let root = normalize_match_path(root);
    let candidate = normalize_match_path(candidate);
    candidate == root || candidate.starts_with(&format!("{root}/"))
}

fn push_unique<T: PartialEq>(values: &mut Vec<T>, value: T) {
    if !values.contains(&value) {
        values.push(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kl_policy::{Action, Effect, PolicyConfig};
    use kl_protocol::{NetworkPermissions, RequestPermissionProfile};

    #[test]
    fn intersection_never_expands_the_requested_scope() {
        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path();
        let requested = RequestPermissionProfile {
            network: Some(NetworkPermissions {
                enabled: Some(true),
            }),
            file_system: Some(FileSystemPermissions {
                entries: vec![FileSystemSandboxEntry {
                    path: FileSystemPath::Path {
                        path: "out".to_owned(),
                    },
                    access: FileSystemAccessMode::Write,
                    missing_path_behavior: None,
                }],
                glob_scan_max_depth: None,
            }),
        };
        let outside = temp.path().join("outside");
        let granted = RequestPermissionProfile {
            network: Some(NetworkPermissions {
                enabled: Some(false),
            }),
            file_system: Some(FileSystemPermissions {
                entries: vec![
                    FileSystemSandboxEntry {
                        path: FileSystemPath::Path {
                            path: "out/a.txt".to_owned(),
                        },
                        access: FileSystemAccessMode::Read,
                        missing_path_behavior: None,
                    },
                    FileSystemSandboxEntry {
                        path: FileSystemPath::Path {
                            path: outside.to_string_lossy().into_owned(),
                        },
                        access: FileSystemAccessMode::Write,
                        missing_path_behavior: None,
                    },
                ],
                glob_scan_max_depth: None,
            }),
        };
        let effective = intersect_request_profiles(workspace, &requested, &granted);
        assert!(effective.network.is_none());
        let entries = &effective.file_system.as_ref().unwrap().entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].access, FileSystemAccessMode::Read);
        let FileSystemPath::Path { path } = &entries[0].path else {
            panic!("expected literal path");
        };
        assert_eq!(
            Path::new(path),
            kl_policy::resolve_workspace_path(workspace, "out/a.txt").unwrap()
        );
    }

    #[test]
    fn sandbox_policy_carries_file_network_and_glob_grants() {
        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path().join("workspace");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let blocked = outside.join("blocked-secret.txt");
        std::fs::write(&blocked, "no").unwrap();
        let policy = PolicyEngine::new(&workspace, PolicyConfig::default()).unwrap();
        let resolved_outside = policy.resolve(outside.to_str().unwrap()).unwrap();
        let resolved_blocked = policy.resolve(blocked.to_str().unwrap()).unwrap();
        let profile = RequestPermissionProfile {
            network: Some(NetworkPermissions {
                enabled: Some(true),
            }),
            file_system: Some(FileSystemPermissions {
                entries: vec![FileSystemSandboxEntry {
                    path: FileSystemPath::Special {
                        value: FileSystemSpecialPath::ProjectRoots {
                            subpath: Some("../outside".to_owned()),
                        },
                    },
                    access: FileSystemAccessMode::Read,
                    missing_path_behavior: None,
                }],
                glob_scan_max_depth: Some(2),
            }),
        };
        assert!(normalize_request_profile(&workspace, &profile).is_err());

        let profile = RequestPermissionProfile {
            network: Some(NetworkPermissions {
                enabled: Some(true),
            }),
            file_system: Some(FileSystemPermissions {
                entries: vec![
                    FileSystemSandboxEntry {
                        path: FileSystemPath::Path {
                            path: outside.to_string_lossy().into_owned(),
                        },
                        access: FileSystemAccessMode::Write,
                        missing_path_behavior: None,
                    },
                    FileSystemSandboxEntry {
                        path: FileSystemPath::GlobPattern {
                            pattern: format!("{}/blocked-*", normalize_slashes(&outside)),
                        },
                        access: FileSystemAccessMode::Deny,
                        missing_path_behavior: None,
                    },
                ],
                glob_scan_max_depth: Some(2),
            }),
        };
        let normalized = normalize_request_profile(&workspace, &profile).unwrap();
        let overlay = permission_overlay(&workspace, &normalized);
        policy.apply_permission_overlay(&overlay);
        assert_eq!(
            policy
                .evaluate(Action::Edit, outside.to_str().unwrap())
                .effect,
            Effect::Allow
        );
        assert_eq!(
            policy
                .evaluate(Action::Read, blocked.to_str().unwrap())
                .effect,
            Effect::Deny
        );
        let sandbox = sandbox_policy(&policy);
        assert!(sandbox.allow_network);
        assert!(
            sandbox
                .write_roots
                .iter()
                .any(|root| path_is_within(root, &resolved_outside))
        );
        assert!(
            sandbox
                .deny_paths
                .iter()
                .any(|path| path_is_within(path, &resolved_blocked))
        );
    }

    #[test]
    fn glob_grants_escape_literal_path_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path().join("workspace");
        let outside = temp.path().join("outside-[literal]{x}");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let blocked = outside.join("blocked-secret.txt");
        std::fs::write(&blocked, "no").unwrap();
        let policy = PolicyEngine::new(&workspace, PolicyConfig::default()).unwrap();
        let profile = RequestPermissionProfile {
            network: None,
            file_system: Some(FileSystemPermissions {
                entries: vec![FileSystemSandboxEntry {
                    path: FileSystemPath::GlobPattern {
                        pattern: format!("{}/blocked-*", normalize_slashes(&outside)),
                    },
                    access: FileSystemAccessMode::Deny,
                    missing_path_behavior: None,
                }],
                glob_scan_max_depth: Some(2),
            }),
        };
        let normalized = normalize_request_profile(&workspace, &profile).unwrap();
        policy.apply_permission_overlay(&permission_overlay(&workspace, &normalized));
        let resolved_blocked = policy.resolve(blocked.to_str().unwrap()).unwrap();
        assert_eq!(
            policy
                .evaluate(Action::Read, blocked.to_str().unwrap())
                .effect,
            Effect::Deny
        );
        assert!(
            sandbox_policy(&policy)
                .deny_paths
                .iter()
                .any(|path| path_is_within(path, &resolved_blocked))
        );
    }
}
