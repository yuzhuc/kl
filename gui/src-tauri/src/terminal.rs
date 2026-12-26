use serde_json::json;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::AppHandle;

// ---------- terminal (portable-pty) ----------
struct TermSession {
    master: Box<dyn portable_pty::MasterPty + Send>,
    writer: Box<dyn std::io::Write + Send>,
    child: Box<dyn portable_pty::Child + Send>,
}
#[derive(Clone, Default)]
pub(crate) struct TermState(std::sync::Arc<Mutex<HashMap<String, TermSession>>>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellKind {
    PowerShell,
    Cmd,
    GitBash,
    Custom,
}

fn shell_kind(shell: Option<&str>) -> ShellKind {
    match shell.map(|value| value.trim().to_ascii_lowercase()).as_deref() {
        Some("cmd") | Some("cmd.exe") | Some("command-prompt") => ShellKind::Cmd,
        Some("git-bash") | Some("bash") | Some("gitbash") => ShellKind::GitBash,
        Some("powershell") | Some("pwsh") | Some("powershell.exe") | Some("pwsh.exe") | None | Some("") => ShellKind::PowerShell,
        Some(_) => ShellKind::Custom,
    }
}

fn find_on_path(file_name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(file_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn resolve_git_bash() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Some(git) = find_on_path(if cfg!(windows) { "git.exe" } else { "git" }) {
        if let Some(root) = git.parent().and_then(Path::parent) {
            candidates.push(root.join("bin").join(if cfg!(windows) { "bash.exe" } else { "bash" }));
            candidates.push(root.join("usr").join("bin").join(if cfg!(windows) { "bash.exe" } else { "bash" }));
        }
    }
    if cfg!(windows) {
        if let Some(program_files) = std::env::var_os("ProgramFiles") {
            let root = PathBuf::from(program_files).join("Git");
            candidates.push(root.join("bin").join("bash.exe"));
            candidates.push(root.join("usr").join("bin").join("bash.exe"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let root = PathBuf::from(local).join("Programs").join("Git");
            candidates.push(root.join("bin").join("bash.exe"));
            candidates.push(root.join("usr").join("bin").join("bash.exe"));
        }
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| "Git Bash was not found; install Git for Windows or choose another shell.".to_string())
}

fn resolve_powershell() -> (String, Vec<String>) {
    let args = vec![
        "-NoLogo".to_string(),
        "-NoExit".to_string(),
        "-Command".to_string(),
        "[Console]::InputEncoding = [Console]::OutputEncoding = [System.Text.Encoding]::UTF8".to_string(),
    ];
    if cfg!(windows) {
        if let Some(pwsh) = find_on_path("pwsh.exe") {
            return (pwsh.to_string_lossy().into_owned(), args);
        }
        let fallback = find_on_path("powershell.exe").unwrap_or_else(|| {
            std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe")
        });
        (fallback.to_string_lossy().into_owned(), args)
    } else {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        (shell, Vec::new())
    }
}

fn resolve_shell(shell: Option<&str>) -> Result<(String, Vec<String>), String> {
    let requested = shell.map(str::trim).filter(|value| !value.is_empty());
    if requested.is_none() {
        if let Some(configured) = std::env::var("KL_SHELL").ok().filter(|value| !value.trim().is_empty()) {
            return Ok((configured, Vec::new()));
        }
    }
    match shell_kind(requested) {
        ShellKind::Cmd => {
            if !cfg!(windows) {
                return Err("cmd.exe is only available on Windows".to_string());
            }
            let cmd = std::env::var("ComSpec")
                .ok()
                .filter(|value| Path::new(value).is_file())
                .map(PathBuf::from)
                .or_else(|| find_on_path("cmd.exe"))
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"));
            Ok((
                cmd.to_string_lossy().into_owned(),
                vec!["/K".to_string(), "chcp 65001 >nul".to_string()],
            ))
        }
        ShellKind::GitBash => {
            let bash = resolve_git_bash()?;
            Ok((
                bash.to_string_lossy().into_owned(),
                vec!["--login".to_string(), "-i".to_string()],
            ))
        }
        ShellKind::PowerShell => Ok(resolve_powershell()),
        ShellKind::Custom => {
            let configured = shell.unwrap_or_default().trim().to_string();
            if configured.is_empty() {
                return Err("empty terminal shell".to_string());
            }
            Ok((configured, Vec::new()))
        }
    }
}

#[tauri::command]
pub(crate) fn term_create(
    app: AppHandle,
    state: tauri::State<'_, TermState>,
    cwd: String,
    cols: u16,
    rows: u16,
    shell: Option<String>,
) -> Result<String, String> {
    use portable_pty::{native_pty_system, CommandBuilder, PtySize};
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| e.to_string())?;
    let (shell, args) = resolve_shell(shell.as_deref())?;
    let mut cmd = CommandBuilder::new(&shell);
    for a in &args {
        cmd.arg(a);
    }
    let dir = if PathBuf::from(&cwd).is_dir() {
        cwd.clone()
    } else {
        crate::files::home_dir()
    };
    cmd.cwd(dir);
    cmd.env("TERM", "xterm-256color");
    let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    let master = pair.master;
    let mut reader = master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = master.take_writer().map_err(|e| e.to_string())?;
    let id = format!(
        "term-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    state.0.lock().unwrap().insert(
        id.clone(),
        TermSession {
            master,
            writer,
            child,
        },
    );
    let thread_state = state.inner().clone();
    let thread_id = id.clone();
    std::thread::spawn(move || {
        use std::io::Read;
        use tauri::Emitter;
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&buf[..n]).to_string();
                    let _ = app.emit("term-output", json!({ "id": thread_id, "data": text }));
                }
            }
        }
        thread_state.0.lock().unwrap().remove(&thread_id);
        let _ = app.emit("term-exit", json!({ "id": thread_id }));
    });
    Ok(id)
}

#[tauri::command]
pub(crate) fn term_write(
    state: tauri::State<'_, TermState>,
    id: String,
    data: String,
) -> Result<(), String> {
    let mut map = state.0.lock().unwrap();
    let s = map.get_mut(&id).ok_or("terminal not found")?;
    s.writer
        .write_all(data.as_bytes())
        .map_err(|e| e.to_string())?;
    s.writer.flush().map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn term_resize(
    state: tauri::State<'_, TermState>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    use portable_pty::PtySize;
    let mut map = state.0.lock().unwrap();
    let s = map.get_mut(&id).ok_or("terminal not found")?;
    s.master
        .resize(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn term_close(state: tauri::State<'_, TermState>, id: String) {
    if let Some(mut s) = state.0.lock().unwrap().remove(&id) {
        let _ = s.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::{shell_kind, ShellKind};

    #[test]
    fn shell_names_map_to_supported_terminals() {
        assert_eq!(shell_kind(None), ShellKind::PowerShell);
        assert_eq!(shell_kind(Some("powershell")), ShellKind::PowerShell);
        assert_eq!(shell_kind(Some("cmd")), ShellKind::Cmd);
        assert_eq!(shell_kind(Some("git-bash")), ShellKind::GitBash);
        assert_eq!(shell_kind(Some("/bin/zsh")), ShellKind::Custom);
    }
}