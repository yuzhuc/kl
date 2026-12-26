use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) fn kl_home_path() -> PathBuf {
    if let Ok(home) = std::env::var("KL_HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home);
        }
    }
    let profile = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    profile.join(".kl")
}

pub(crate) fn write_app_log_at(home: &Path, message: &str) -> Result<(), String> {
    let directory = home.join("log");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let path = directory.join("kl-gui.log");
    let line = format!(
        "{} {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S %:z"),
        message
    );
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    file.write_all(line.as_bytes()).map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn app_log_write(message: String) -> Result<(), String> {
    write_app_log_at(&kl_home_path(), &message)
}

pub(crate) fn state_path() -> Result<PathBuf, String> {
    if let Ok(path) = std::env::var("KL_GUI_STATE") {
        if !path.trim().is_empty() {
            return Ok(PathBuf::from(path));
        }
    }
    Ok(kl_home_path().join("gui").join("state.json"))
}

const TOP_LEVEL_ALIASES: &[(&str, &str)] = &[
    ("endpoint", "Endpoint"),
    ("model", "Model"),
    ("permissionMode", "PermissionMode"),
    ("fullAccessWarningDismissed", "FullAccessWarningDismissed"),
    ("contentFontSize", "ContentFontSize"),
    ("uiFontIndex", "UiFontIndex"),
    ("contentFontIndex", "ContentFontIndex"),
    ("codeFontIndex", "CodeFontIndex"),
    ("uiFontWeightIndex", "UiFontWeightIndex"),
    ("contentFontWeightIndex", "ContentFontWeightIndex"),
    ("codeFontWeightIndex", "CodeFontWeightIndex"),
    ("contrast", "Contrast"),
    ("translucentSidebar", "TranslucentSidebar"),
    ("compressHistory", "CompressHistory"),
    ("interactionMode", "InteractionMode"),
    ("isAddProjectPinned", "IsAddProjectPinned"),
    ("isProjectSectionExpanded", "IsProjectSectionExpanded"),
    ("isCodeReviewPinned", "IsCodeReviewPinned"),
    ("sidebarWidth", "SidebarWidth"),
    ("isSidebarGrouped", "IsSidebarGrouped"),
    ("sessionSort", "SessionSort"),
    ("pinnedSort", "PinnedSort"),
    ("agentPreset", "AgentPreset"),
    ("qualityMode", "QualityMode"),
    ("modelReasoningEfforts", "ModelReasoningEfforts"),
    ("language", "Language"),
    ("notificationFilter", "NotificationFilter"),
    ("remoteCoreEndpoint", "RemoteCoreEndpoint"),
    ("remoteCoreTlsFingerprint", "RemoteCoreTlsFingerprint"),
    ("sendShortcut", "SendShortcut"),
    ("closeWindowAction", "CloseWindowAction"),
    ("fileOpenTarget", "FileOpenTarget"),
    ("launchAtLogin", "LaunchAtLogin"),
    ("autoArchiveDays", "AutoArchiveDays"),
    ("turnNotifications", "TurnNotifications"),
    ("approvalNotifications", "ApprovalNotifications"),
    ("questionNotifications", "QuestionNotifications"),
    ("automationNotifications", "AutomationNotifications"),
    ("notificationSound", "NotificationSound"),
    ("showContextUsage", "ShowContextUsage"),
    ("numberShortcuts", "NumberShortcuts"),
    ("shortcutBindings", "ShortcutBindings"),
    ("accentColor", "AccentColor"),
    ("themeMode", "ThemeMode"),
    ("separateThemeSettings", "SeparateThemeSettings"),
    ("lightAccentColor", "LightAccentColor"),
    ("darkAccentColor", "DarkAccentColor"),
    ("lightContrast", "LightContrast"),
    ("darkContrast", "DarkContrast"),
    ("diffMarkerMode", "DiffMarkerMode"),
    ("terminalShell", "TerminalShell"),
    ("terminalPosition", "TerminalPosition"),
    ("terminalPanelSize", "TerminalPanelSize"),
    ("showTerminalPanelControl", "ShowTerminalPanelControl"),
    ("terminalPanelOpen", "TerminalPanelOpen"),
    ("usePointerCursor", "UsePointerCursor"),
    ("contentCodeFontSize", "ContentCodeFontSize"),
    ("reduceMotion", "ReduceMotion"),
    ("followUpMode", "FollowUpMode"),
    ("reviewMode", "ReviewMode"),
    ("reviewFullFiles", "ReviewFullFiles"),
    ("reviewInstructions", "ReviewInstructions"),
    ("worktreeRoot", "WorktreeRoot"),
    ("worktreeFetchBeforeCreate", "WorktreeFetchBeforeCreate"),
    ("worktreeConfirmDelete", "WorktreeConfirmDelete"),
    ("gitBranchPrefix", "GitBranchPrefix"),
    ("lastSettingsPane", "LastSettingsPane"),
    ("activeWorkspaceId", "ActiveWorkspaceId"),
    ("activeSessionId", "ActiveSessionId"),
    ("workspaces", "Workspaces"),
    ("automations", "Automations"),
    ("libraryItems", "LibraryItems"),
    ("reviewPrs", "ReviewPrs"),
    ("providerProfiles", "ProviderProfiles"),
];

const AUTOMATION_ALIASES: &[(&str, &str)] = &[
    ("id", "Id"),
    ("name", "Name"),
    ("prompt", "Prompt"),
    ("intervalMinutes", "IntervalMinutes"),
    ("weekdaysOnly", "WeekdaysOnly"),
    ("timeOfDay", "TimeOfDay"),
    ("notify", "Notify"),
    ("effort", "Effort"),
    ("newChatEachRun", "NewChatEachRun"),
    ("model", "Model"),
    ("enabled", "IsEnabled"),
    ("createdAt", "CreatedAt"),
    ("lastRunAt", "LastRunAt"),
    ("nextRunAt", "NextRunAt"),
    ("lastStatus", "LastStatus"),
    ("lastResult", "LastResult"),
];

const WORKSPACE_ALIASES: &[(&str, &str)] = &[
    ("id", "Id"),
    ("name", "Name"),
    ("path", "Path"),
    ("isExpanded", "IsExpanded"),
    ("isPinned", "IsPinned"),
    ("sessions", "Sessions"),
];

const SESSION_ALIASES: &[(&str, &str)] = &[
    ("id", "Id"),
    ("title", "Title"),
    ("createdAt", "CreatedAt"),
    ("updatedAt", "UpdatedAt"),
    ("isPinned", "IsPinned"),
    ("isArchived", "IsArchived"),
    ("isUnread", "IsUnread"),
    ("pinnedOrder", "PinnedOrder"),
    ("sortOrder", "SortOrder"),
    ("inputTokens", "InputTokens"),
    ("outputTokens", "OutputTokens"),
    ("costUsd", "CostUsd"),
];

const LIBRARY_ALIASES: &[(&str, &str)] = &[
    ("id", "Id"),
    ("title", "Title"),
    ("content", "Content"),
    ("createdAt", "CreatedAt"),
    ("updatedAt", "UpdatedAt"),
    ("isStarred", "IsStarred"),
    ("isUploaded", "IsUploaded"),
];

const REVIEW_ALIASES: &[(&str, &str)] = &[
    ("id", "Id"),
    ("url", "Url"),
    ("owner", "Owner"),
    ("repo", "Repo"),
    ("number", "Number"),
    ("title", "Title"),
    ("createdAt", "CreatedAt"),
];

const PROVIDER_PROFILE_ALIASES: &[(&str, &str)] = &[
    ("displayName", "DisplayName"),
    ("note", "Note"),
    ("website", "Website"),
];

fn alias_lookup<'a>(aliases: &'a [(&'a str, &'a str)], key: &str, to_camel: bool) -> Option<&'a str> {
    for (camel, pascal) in aliases {
        if to_camel && *pascal == key {
            return Some(camel);
        }
        if !to_camel && *camel == key {
            return Some(pascal);
        }
    }
    None
}

fn convert_object_keys(map: &Map<String, Value>, aliases: &[(&str, &str)], to_camel: bool) -> Map<String, Value> {
    let mut out = Map::new();
    for (key, value) in map {
        let converted = alias_lookup(aliases, key, to_camel).unwrap_or(key.as_str()).to_string();
        out.insert(converted, value.clone());
    }
    out
}

fn convert_array_items(value: &Value, aliases: &[(&str, &str)], to_camel: bool) -> Value {
    let Value::Array(items) = value else {
        return value.clone();
    };
    Value::Array(
        items
            .iter()
            .map(|item| match item {
                Value::Object(map) => Value::Object(convert_object_keys(map, aliases, to_camel)),
                other => other.clone(),
            })
            .collect(),
    )
}

fn convert_workspaces(value: &Value, to_camel: bool) -> Value {
    let Value::Array(items) = value else {
        return value.clone();
    };
    let sessions_key = if to_camel { "sessions" } else { "Sessions" };
    Value::Array(
        items
            .iter()
            .map(|item| {
                let Value::Object(map) = item else {
                    return item.clone();
                };
                let mut converted = convert_object_keys(map, WORKSPACE_ALIASES, to_camel);
                if let Some(sessions) = converted.get(sessions_key).cloned() {
                    converted.insert(
                        sessions_key.to_string(),
                        convert_array_items(&sessions, SESSION_ALIASES, to_camel),
                    );
                }
                Value::Object(converted)
            })
            .collect(),
    )
}

fn convert_provider_profiles(value: &Value, to_camel: bool) -> Value {
    let Value::Object(map) = value else {
        return value.clone();
    };
    let mut out = Map::new();
    for (key, profile) in map {
        let converted = match profile {
            Value::Object(profile_map) => {
                Value::Object(convert_object_keys(profile_map, PROVIDER_PROFILE_ALIASES, to_camel))
            }
            other => other.clone(),
        };
        out.insert(key.clone(), converted);
    }
    Value::Object(out)
}

fn convert_nested_state_field(camel_key: &str, value: &Value, to_camel: bool) -> Value {
    match camel_key {
        "workspaces" => convert_workspaces(value, to_camel),
        "automations" => convert_array_items(value, AUTOMATION_ALIASES, to_camel),
        "libraryItems" => convert_array_items(value, LIBRARY_ALIASES, to_camel),
        "reviewPrs" => convert_array_items(value, REVIEW_ALIASES, to_camel),
        "providerProfiles" => convert_provider_profiles(value, to_camel),
        _ => value.clone(),
    }
}

pub(crate) fn to_camel_state(value: Value) -> Value {
    let Value::Object(map) = value else {
        return Value::Null;
    };
    let mut out = convert_object_keys(&map, TOP_LEVEL_ALIASES, true);
    if let Some(theme) = map.get("ThemeMode").or_else(|| map.get("themeMode")).cloned() {
        out.entry("theme".to_string()).or_insert(theme);
    }
    if let Some(lang) = map.get("Language").or_else(|| map.get("language")).cloned() {
        out.entry("lang".to_string()).or_insert(lang);
    }
    let keys: Vec<String> = out.keys().cloned().collect();
    for key in keys {
        if let Some(current) = out.get(&key) {
            let converted = convert_nested_state_field(&key, current, true);
            out.insert(key, converted);
        }
    }
    Value::Object(out)
}

pub(crate) fn to_pascal_state(value: &Value) -> Value {
    let Value::Object(map) = value else {
        return Value::Null;
    };
    let mut out = Map::new();
    for (key, val) in map {
        if key == "theme" {
            out.entry("ThemeMode".to_string()).or_insert_with(|| val.clone());
            continue;
        }
        if key == "lang" {
            out.entry("Language".to_string()).or_insert_with(|| val.clone());
            continue;
        }
        let camel_key = alias_lookup(TOP_LEVEL_ALIASES, key, true).unwrap_or(key.as_str());
        let converted = convert_nested_state_field(camel_key, val, false);
        let target = alias_lookup(TOP_LEVEL_ALIASES, key, false).unwrap_or(key.as_str());
        out.insert(target.to_string(), converted);
    }
    Value::Object(out)
}
fn read_state_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() >= 2 && bytes[0] == 0x1F && bytes[1] == 0x8B {
        let mut decoder = flate2::read::GzDecoder::new(&bytes[..]);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).map_err(|e| e.to_string())?;
        Ok(out)
    } else {
        Ok(bytes)
    }
}

fn compress_state_bytes(json: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(json).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}

pub(crate) fn read_state_value() -> Option<Value> {
    let path = state_path().ok()?;
    if !path.exists() {
        return None;
    }
    let bytes = match read_state_bytes(&path) {
        Ok(bytes) => bytes,
        Err(_) => return None,
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(value) => Some(to_camel_state(value)),
        Err(_) => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let backup = path.with_extension(format!("json.corrupt-{stamp}"));
            let _ = std::fs::copy(&path, backup);
            None
        }
    }
}

pub(crate) fn write_state_value(value: &Value) -> Result<(), String> {
    let path = state_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let compress = value
        .get("compressHistory")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let stored = to_pascal_state(value);
    let json = serde_json::to_vec_pretty(&stored).map_err(|e| e.to_string())?;
    let payload = if compress {
        compress_state_bytes(&json)?
    } else {
        json
    };
    let tmp = path.with_extension(format!("tmp-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    std::fs::write(&tmp, &payload).map_err(|e| e.to_string())?;
    if let Err(error) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error.to_string());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn state_read() -> Option<Value> {
    read_state_value()
}

#[tauri::command]
pub(crate) fn state_write(value: Value) -> Result<(), String> {
    write_state_value(&value)
}

fn export_state_backup_at(state: &Path, target: &Path) -> Result<(), String> {
    let decoded = read_state_bytes(state)?;
    std::fs::write(target, decoded).map_err(|error| error.to_string())
}

fn import_state_backup_at(state: &Path, source: &Path, stamp: &str) -> Result<(), String> {
    let decoded = read_state_bytes(source)?;
    let root: Value = serde_json::from_slice(&decoded).map_err(|_| "invalid_gui_state_backup".to_string())?;
    let looks_like_state = root.as_object().is_some_and(|object| {
        object.contains_key("Workspaces") || object.contains_key("workspaces")
    });
    if !looks_like_state {
        return Err("invalid_gui_state_backup".to_string());
    }

    if let Some(parent) = state.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if state.exists() {
        let backup = PathBuf::from(format!("{}.before-import-{}", state.display(), stamp));
        std::fs::copy(state, backup).map_err(|error| error.to_string())?;
    }

    let temporary = PathBuf::from(format!("{}.import.tmp", state.display()));
    std::fs::copy(source, &temporary).map_err(|error| error.to_string())?;
    if let Err(error) = std::fs::rename(&temporary, state) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error.to_string());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn state_export_backup(target_path: String) -> Result<(), String> {
    export_state_backup_at(&state_path()?, Path::new(&target_path))
}

#[tauri::command]
pub(crate) fn state_import_backup(source_path: String) -> Result<(), String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    import_state_backup_at(&state_path()?, Path::new(&source_path), &stamp)
}

#[cfg(test)]
mod state_tests {
    use super::*;

    #[test]
    fn pascal_state_converts_to_camel_and_back() {
        let pascal = json!({
            "ContentFontSize": 16,
            "RemoteCoreEndpoint": "tls://example.com:7788",
            "ThemeMode": "dark",
            "Language": "en",
            "UnknownFutureField": 42,
            "Automations": [{"Id": "a1", "IsEnabled": true, "IntervalMinutes": 30}],
            "Workspaces": [{
                "Id": "w1",
                "Name": "Workspace",
                "Path": "D:/repo",
                "IsExpanded": true,
                "IsPinned": false,
                "Sessions": [{
                    "Id": "s1",
                    "Title": "Session",
                    "InputTokens": 12,
                    "OutputTokens": 4,
                    "CostUsd": 0.25,
                    "IsUnread": true,
                    "PinnedOrder": 2,
                    "SortOrder": 3
                }]
            }],
            "LibraryItems": [{"Id": "l1", "Title": "Note", "Content": "hi", "IsStarred": true, "IsUploaded": false}],
            "ReviewPrs": [{"Id": "p1", "Url": "https://example.test/pr/1", "Number": 1, "CreatedAt": "now"}],
            "ProviderProfiles": {"deepseek": {"DisplayName": "DeepSeek", "Website": "https://example.test"}}
        });
        let camel = to_camel_state(pascal);
        assert_eq!(camel["contentFontSize"], json!(16));
        assert_eq!(camel["remoteCoreEndpoint"], json!("tls://example.com:7788"));
        assert_eq!(camel["theme"], json!("dark"));
        assert_eq!(camel["lang"], json!("en"));
        assert_eq!(camel["automations"][0]["enabled"], json!(true));
        assert_eq!(camel["automations"][0]["intervalMinutes"], json!(30));
        assert_eq!(camel["workspaces"][0]["path"], json!("D:/repo"));
        assert_eq!(camel["workspaces"][0]["sessions"][0]["inputTokens"], json!(12));
        assert_eq!(camel["workspaces"][0]["sessions"][0]["costUsd"], json!(0.25));
        assert_eq!(camel["workspaces"][0]["sessions"][0]["isUnread"], json!(true));
        assert_eq!(camel["libraryItems"][0]["isStarred"], json!(true));
        assert_eq!(camel["reviewPrs"][0]["number"], json!(1));
        assert_eq!(camel["providerProfiles"]["deepseek"]["displayName"], json!("DeepSeek"));
        let back = to_pascal_state(&camel);
        assert_eq!(back["ContentFontSize"], json!(16));
        assert_eq!(back["Automations"][0]["IsEnabled"], json!(true));
        assert_eq!(back["Workspaces"][0]["Path"], json!("D:/repo"));
        assert_eq!(back["Workspaces"][0]["Sessions"][0]["InputTokens"], json!(12));
        assert_eq!(back["Workspaces"][0]["Sessions"][0]["SortOrder"], json!(3));
        assert_eq!(back["LibraryItems"][0]["IsStarred"], json!(true));
        assert_eq!(back["ReviewPrs"][0]["Number"], json!(1));
        assert_eq!(back["ProviderProfiles"]["deepseek"]["DisplayName"], json!("DeepSeek"));
        assert_eq!(back["UnknownFutureField"], json!(42));
        assert_eq!(back["ThemeMode"], json!("dark"));
    }

    fn backup_test_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "kl-gui-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0),
        ))
    }

    #[test]
    fn backup_export_decodes_gzip_and_import_preserves_raw_bytes() {
        let root = backup_test_dir("backup");
        std::fs::create_dir_all(&root).unwrap();
        let state = root.join("state.json");
        let exported = root.join("exported.json");
        let source = root.join("source.json");
        let raw_state = br#"{"Workspaces":[],"CompressHistory":true}"#;
        std::fs::write(&state, compress_state_bytes(raw_state).unwrap()).unwrap();

        export_state_backup_at(&state, &exported).unwrap();
        assert_eq!(std::fs::read(&exported).unwrap(), raw_state);

        let old = br#"{"Current":true}"#;
        std::fs::write(&state, old).unwrap();
        let source_payload = br#"{"workspaces":[],"UnknownField":7}"#;
        std::fs::write(&source, compress_state_bytes(source_payload).unwrap()).unwrap();
        import_state_backup_at(&state, &source, "20260101-120000").unwrap();

        assert_eq!(std::fs::read(&state).unwrap(), std::fs::read(&source).unwrap());
        let backup = PathBuf::from(format!("{}.before-import-20260101-120000", state.display()));
        assert_eq!(std::fs::read(&backup).unwrap(), old);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn backup_import_rejects_unrelated_json_without_touching_state() {
        let root = backup_test_dir("bad-backup");
        std::fs::create_dir_all(&root).unwrap();
        let state = root.join("state.json");
        let source = root.join("bad.json");
        std::fs::write(&state, br#"{"Workspaces":[]}"#).unwrap();
        std::fs::write(&source, br#"{"unrelated":true}"#).unwrap();

        assert_eq!(
            import_state_backup_at(&state, &source, "20260101-120000"),
            Err("invalid_gui_state_backup".to_string()),
        );
        assert_eq!(std::fs::read(&state).unwrap(), br#"{"Workspaces":[]}"#);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn gzip_roundtrip() {
        let raw = br#"{"a":1}"#;
        let compressed = compress_state_bytes(raw).expect("compress");
        assert_eq!(compressed[0], 0x1F);
        let mut decoder = flate2::read::GzDecoder::new(&compressed[..]);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).expect("decompress");
        assert_eq!(out, raw);
    }
}
#[tauri::command]
pub(crate) fn kl_home_dir() -> String {
    kl_home_path().to_string_lossy().to_string()
}

#[tauri::command]
pub(crate) fn home_dir() -> String {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string())
}

fn find_readme_from(starts: &[PathBuf]) -> Option<PathBuf> {
    for start in starts {
        let mut directory = Some(start.as_path());
        for _ in 0..10 {
            let Some(current) = directory else { break };
            let candidate = current.join("README.md");
            if candidate.is_file() {
                return Some(candidate);
            }
            directory = current.parent();
        }
    }
    None
}

#[tauri::command]
pub(crate) fn find_readme(workspace: String) -> Option<String> {
    let mut starts = Vec::new();
    if let Some(directory) = std::env::current_exe().ok().and_then(|path| path.parent().map(Path::to_path_buf)) {
        starts.push(directory);
    }
    if let Ok(directory) = std::env::current_dir() {
        starts.push(directory);
    }
    let workspace = workspace.trim();
    if !workspace.is_empty() {
        starts.push(PathBuf::from(workspace));
    }
    find_readme_from(&starts).map(|path| path.to_string_lossy().to_string())
}

#[tauri::command]
pub(crate) fn directory_exists(path: String) -> bool {
    Path::new(path.trim()).is_dir()
}

#[tauri::command]
pub(crate) fn list_dir(path: String) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let entries = std::fs::read_dir(&path).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let p = entry.path();
        let meta = std::fs::metadata(&p).ok();
        let mtime = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let size = meta.map(|m| m.len()).unwrap_or(0);
        out.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "path": p.to_string_lossy(),
            "isDir": p.is_dir(),
            "mtime": mtime,
            "size": size,
        }));
    }
    out.sort_by(|a, b| {
        let ad = a.get("isDir").and_then(|v| v.as_bool()).unwrap_or(false);
        let bd = b.get("isDir").and_then(|v| v.as_bool()).unwrap_or(false);
        bd.cmp(&ad).then_with(|| {
            a.get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .cmp(b.get("name").and_then(|v| v.as_str()).unwrap_or(""))
        })
    });
    Ok(out)
}

// ---------- files ----------
#[tauri::command]
pub(crate) fn file_read(path: String) -> Result<String, String> {
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > 5 * 1024 * 1024 {
        return Err("file too large".to_string());
    }
    std::fs::read_to_string(&path).map_err(|e| e.to_string())
}
fn read_text_if_exists(path: &Path) -> Result<Option<String>, String> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if meta.len() > 5 * 1024 * 1024 {
        return Err("file too large".to_string());
    }
    std::fs::read_to_string(path).map(Some).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn file_read_optional(path: String) -> Result<Option<String>, String> {
    read_text_if_exists(Path::new(&path))
}

#[tauri::command]
pub(crate) fn file_write(path: String, content: String) -> Result<(), String> {
    if let Some(parent) = Path::new(&path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, content).map_err(|e| e.to_string())
}
#[tauri::command]
pub(crate) fn file_create(path: String, is_dir: bool) -> Result<(), String> {
    if is_dir {
        std::fs::create_dir_all(&path).map_err(|e| e.to_string())
    } else {
        if let Some(parent) = Path::new(&path).parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, "").map_err(|e| e.to_string())
    }
}
#[tauri::command]
pub(crate) fn file_delete(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if p.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub(crate) fn file_rename(from: String, to: String) -> Result<(), String> {
    std::fs::rename(&from, &to).map_err(|e| e.to_string())
}
#[tauri::command]
pub(crate) fn file_copy(from: String, to: String) -> Result<(), String> {
    if let Some(parent) = Path::new(&to).parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub(crate) fn read_file_base64(path: String) -> Result<String, String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    Ok(STANDARD.encode(bytes))
}
pub(crate) fn dir_size_inner(path: &Path, budget: &mut usize) -> u64 {
    if *budget == 0 {
        return 0;
    }
    *budget -= 1;
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for e in entries.flatten() {
            total = total.saturating_add(dir_size_inner(&e.path(), budget));
        }
    }
    total
}
#[tauri::command]
pub(crate) fn dir_size(path: String) -> u64 {
    dir_size_inner(Path::new(&path), &mut 20000usize)
}

fn run_git(workspace: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(["-C", workspace])
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[tauri::command]
pub(crate) fn git_status(workspace: String) -> Result<Value, String> {
    let run = |args: &[&str]| run_git(&workspace, args);
    let branch = run(&["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string();
    let porcelain = run(&["status", "--porcelain"]).unwrap_or_default();
    let entries: Vec<Value> = porcelain
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (status, path) = if l.len() >= 3 {
                (l[..2].trim().to_string(), l[3..].trim().to_string())
            } else {
                (String::new(), l.to_string())
            };
            json!({ "status": status, "path": path })
        })
        .collect();
    Ok(json!({ "branch": branch, "entries": entries }))
}

// ---------- import (Codex / Claude safe config discovery) ----------
pub(crate) fn import_candidates(home: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let codex_home = std::env::var("CODEX_HOME").unwrap_or_else(|_| format!("{home}/.codex"));
    let claude_home = format!("{home}/.claude");
    for (src_label, base) in [
        ("Codex", codex_home.clone()),
        ("Claude", claude_home.clone()),
    ] {
        let instr_name = if src_label == "Codex" {
            "AGENTS.md"
        } else {
            "CLAUDE.md"
        };
        let p = format!("{base}/{instr_name}");
        if Path::new(&p).exists() {
            out.push(json!({ "kind": "instructions", "source": src_label, "name": instr_name, "path": p }));
        }
        let skills_dir = format!("{base}/skills");
        if let Ok(entries) = std::fs::read_dir(&skills_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() && p.join("SKILL.md").exists() {
                    out.push(json!({ "kind": "skill", "source": src_label, "name": e.file_name().to_string_lossy().to_string(), "path": p.to_string_lossy().to_string() }));
                }
            }
        }
    }
    out
}
#[tauri::command]
pub(crate) fn import_scan(home: String) -> Vec<Value> {
    import_candidates(&home)
}

pub(crate) fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let d = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &d)?;
        } else {
            std::fs::copy(&p, &d).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
#[tauri::command]
pub(crate) fn import_apply(kind: String, src: String, workspace: String) -> Result<String, String> {
    if kind == "instructions" {
        let content = std::fs::read_to_string(&src).map_err(|e| e.to_string())?;
        let dest = format!("{workspace}/AGENTS.md");
        let existing = std::fs::read_to_string(&dest).unwrap_or_default();
        let mut next = existing.clone();
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        if !next.is_empty() {
            next.push('\n');
        }
        next.push_str(&format!("<!-- imported from {src} -->\n{content}"));
        std::fs::write(&dest, next).map_err(|e| e.to_string())?;
        Ok(dest)
    } else {
        let name = Path::new(&src)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "skill".to_string());
        let dest = Path::new(&workspace).join(".kl").join("skills").join(&name);
        copy_dir_recursive(Path::new(&src), &dest)?;
        Ok(dest.to_string_lossy().to_string())
    }
}

// ---------- GitHub PRs (code review page) ----------
#[tauri::command]
pub(crate) fn pr_list(workspace: String) -> Result<Value, String> {
    let out = Command::new("gh")
        .args([
            "pr",
            "list",
            "--limit",
            "30",
            "--json",
            "number,title,author,url,isDraft,state",
        ])
        .current_dir(&workspace)
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn pr_diff(workspace: String, number: u32) -> Result<String, String> {
    let out = Command::new("gh")
        .args(["pr", "diff", &number.to_string()])
        .current_dir(&workspace)
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    Ok(text.chars().take(200_000).collect())
}

// ---------- Git worktrees ----------
pub(crate) fn parse_worktree_list(text: &str) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut current = json!({ "path": "", "head": "", "branch": "", "bare": false, "detached": false, "prunable": "" });
    let mut started = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            if started { out.push(current); }
            current = json!({ "path": "", "head": "", "branch": "", "bare": false, "detached": false, "prunable": "" });
            started = false;
            continue;
        }
        started = true;
        if let Some(v) = line.strip_prefix("worktree ") { current["path"] = json!(v.trim()); }
        else if let Some(v) = line.strip_prefix("HEAD ") { current["head"] = json!(v.trim()); }
        else if let Some(v) = line.strip_prefix("branch ") { current["branch"] = json!(v.trim().strip_prefix("refs/heads/").unwrap_or(v.trim())); }
        else if line == "detached" { current["detached"] = json!(true); }
        else if line == "bare" { current["bare"] = json!(true); }
        else if let Some(v) = line.strip_prefix("prunable ") { current["prunable"] = json!(v.trim()); }
    }
    if started { out.push(current); }
    out
}

#[tauri::command]
pub(crate) fn git_worktree_list(workspace: String) -> Result<Vec<Value>, String> {
    let text = run_git(&workspace, &["worktree", "list", "--porcelain"])?;
    Ok(parse_worktree_list(&text))
}

fn user_home_path() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn expand_percent_env(mut value: String) -> String {
    loop {
        let Some(start) = value.find('%') else { break; };
        let Some(relative_end) = value[start + 1..].find('%') else { break; };
        let end = start + 1 + relative_end;
        let name = value[start + 1..end].to_owned();
        if name.is_empty() {
            break;
        }
        let Ok(replacement) = std::env::var(&name) else { break; };
        value.replace_range(start..=end, &replacement);
    }
    value
}

fn expand_worktree_root(raw: &str, home: &Path) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        return home.join(rest);
    }
    let expanded = expand_percent_env(trimmed.to_owned());
    let normalized = if home != Path::new(".") {
        let home_text = home.to_string_lossy();
        expanded.replace("%USERPROFILE%", home_text.as_ref())
    } else {
        expanded
    };
    PathBuf::from(normalized)
}

fn valid_worktree_name(name: &str) -> bool {
    let value = name.trim();
    !value.is_empty()
        && value != "."
        && value != ".."
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

fn valid_worktree_branch(branch: &str) -> bool {
    let value = branch.trim();
    !value.is_empty()
        && value.len() <= 128
        && !value.contains("..")
        && !value.starts_with('/')
        && !value.starts_with('.')
        && !value.starts_with('-')
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '/' | '-' | '_' | '.')
        })
}

fn resolve_worktree_paths(workspace: &str, configured_root: &str, name: &str, home: &Path) -> (PathBuf, PathBuf) {
    let root = if configured_root.trim().is_empty() {
        Path::new(workspace).join(".kl").join("worktrees")
    } else {
        expand_worktree_root(configured_root, home)
    };
    let target = root.join(name.trim());
    (root, target)
}

#[tauri::command]
pub(crate) fn git_worktree_create(
    workspace: String,
    branch: String,
    root: String,
    name: String,
    fetch_before: bool,
) -> Result<Value, String> {
    let name = name.trim();
    if !valid_worktree_name(name) {
        return Err("工作树名称只能包含字母、数字、点、下划线和短横线。".to_string());
    }
    let branch = branch.trim();
    if !valid_worktree_branch(branch) {
        return Err("分支前缀包含非法字符，请检查 Git 设置。".to_string());
    }
    let (root_path, target) = resolve_worktree_paths(&workspace, &root, name, &user_home_path());
    if target.exists() {
        return Err("目标工作树已存在。".to_string());
    }
    if fetch_before {
        run_git(&workspace, &["fetch", "--all", "--prune"])?;
    }
    std::fs::create_dir_all(&root_path).map_err(|error| error.to_string())?;
    let target_text = target.to_string_lossy().to_string();
    run_git(&workspace, &["worktree", "add", "-b", branch, &target_text, "HEAD"])?;
    Ok(json!({ "path": target_text, "branch": branch }))
}

#[tauri::command]
pub(crate) fn git_worktree_remove(workspace: String, path: String) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("path is required".to_string());
    }
    run_git(&workspace, &["worktree", "remove", path.trim()])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_readme_from_workspace_parent() {
        let root = std::env::temp_dir().join(format!("kl-gui-readme-test-{}", std::process::id()));
        let nested = root.join("project").join("src");
        std::fs::create_dir_all(&nested).unwrap();
        let readme = root.join("README.md");
        std::fs::write(&readme, "# KL\n").unwrap();
        assert_eq!(find_readme_from(&[nested]), Some(readme.clone()));
        let _ = std::fs::remove_file(readme);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn app_log_write_appends_timestamped_lines() {
        let home = std::env::temp_dir().join(format!("kl-gui-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        write_app_log_at(&home, "performance trace started").unwrap();
        write_app_log_at(&home, "performance trace stopped").unwrap();
        let text = std::fs::read_to_string(home.join("log").join("kl-gui.log")).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().next().unwrap().ends_with(" performance trace started"));
        assert!(text.lines().nth(1).unwrap().ends_with(" performance trace stopped"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn dir_size_sums_files() {
        let base = std::env::temp_dir().join(format!("kl-gui-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("sub")).unwrap();
        std::fs::write(base.join("a.txt"), b"12345").unwrap();
        std::fs::write(base.join("sub").join("b.txt"), b"123").unwrap();
        let mut budget = 20000usize;
        assert_eq!(dir_size_inner(&base, &mut budget), 8);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn worktree_validation_and_paths_match_avalonia() {
        assert!(valid_worktree_name("feature_1-a.b"));
        assert!(!valid_worktree_name(".."));
        assert!(!valid_worktree_name("bad/name"));
        assert!(valid_worktree_branch("kl/feature_1"));
        assert!(!valid_worktree_branch("../bad"));
        let (root, target) = resolve_worktree_paths("D:/repo", "", "feature", Path::new("C:/Users/me"));
        assert_eq!(root, Path::new("D:/repo").join(".kl").join("worktrees"));
        assert_eq!(target.file_name().and_then(|name| name.to_str()), Some("feature"));
        let (root, target) = resolve_worktree_paths("D:/repo", "~/trees", "feature", Path::new("C:/Users/me"));
        assert_eq!(root, Path::new("C:/Users/me").join("trees"));
        assert_eq!(target, root.join("feature"));
    }

    #[test]
    fn parse_worktree_list_handles_porcelain() {
        let text = "worktree /repo\nHEAD abc123\nbranch refs/heads/main\n\nworktree /repo-wt\nHEAD def456\ndetached\nprunable gone\n";
        let rows = parse_worktree_list(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["path"], "/repo");
        assert_eq!(rows[0]["branch"], "main");
        assert_eq!(rows[0]["bare"], false);
        assert_eq!(rows[1]["detached"], true);
        assert_eq!(rows[1]["prunable"], "gone");
    }

    #[test]
    fn optional_read_distinguishes_missing_and_present_files() {
        let base = std::env::temp_dir().join(format!("kl-gui-optional-{}", std::process::id()));
        let _ = std::fs::remove_file(&base);
        assert_eq!(read_text_if_exists(&base), Ok(None));
        std::fs::write(&base, "hello").unwrap();
        assert_eq!(read_text_if_exists(&base), Ok(Some("hello".to_string())));
        let _ = std::fs::remove_file(&base);
    }

    #[test]
    fn import_candidates_handles_missing_home() {
        let found = import_candidates("Z:/nonexistent-kl-home-xyz");
        assert!(found.iter().all(|c| c["path"]
            .as_str()
            .map(|p| p.starts_with("Z:"))
            .unwrap_or(false)));
    }
}


