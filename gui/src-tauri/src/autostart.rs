use std::path::{Path, PathBuf};
use std::process::Command;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "KL";
#[allow(dead_code)] // platform-gated use below
const LAUNCH_AGENT_NAME: &str = "com.kl.gui.plist";

#[allow(dead_code)] // used by cfg-gated platform blocks and tests
fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn executable() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| format!("cannot determine executable path: {e}"))
}

#[allow(dead_code)] // used by cfg-gated platform blocks and tests
pub(crate) fn linux_desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=KL\nExec=\"{}\" --tray\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    )
}

#[allow(dead_code)] // used by cfg-gated platform blocks and tests
fn xml_escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[allow(dead_code)] // used by cfg-gated platform blocks and tests
pub(crate) fn macos_plist(exe: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>com.kl.gui</string>\n  <key>ProgramArguments</key>\n  <array>\n    <string>{}</string>\n    <string>--tray</string>\n  </array>\n  <key>RunAtLoad</key>\n  <true/>\n</dict>\n</plist>\n",
        xml_escape(&exe.display().to_string())
    )
}

#[allow(dead_code)] // used by cfg-gated platform blocks and tests
fn linux_autostart_file() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"));
    config.join("autostart").join("kl.desktop")
}

#[allow(dead_code)] // used by cfg-gated platform blocks and tests
fn macos_launch_agent_file() -> PathBuf {
    home_dir().join("Library").join("LaunchAgents").join(LAUNCH_AGENT_NAME)
}

#[cfg(windows)]
fn run_reg(args: &[&str]) -> Result<String, String> {
    let output = Command::new("reg.exe")
        .args(args)
        .output()
        .map_err(|e| format!("cannot start reg.exe: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    if output.status.success() {
        Ok(text)
    } else {
        Err(text.trim().to_string())
    }
}

#[tauri::command]
pub(crate) fn autostart_get() -> bool {
    #[cfg(windows)]
    {
        run_reg(&["query", RUN_KEY, "/v", VALUE_NAME]).is_ok()
    }
    #[cfg(target_os = "linux")]
    {
        linux_autostart_file().exists()
    }
    #[cfg(target_os = "macos")]
    {
        macos_launch_agent_file().exists()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

#[tauri::command]
pub(crate) fn autostart_set(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = executable()?;
        if enabled {
            let value = format!("\"{}\" --tray", exe.display());
            run_reg(&["add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &value, "/f"])?;
        } else {
            run_reg(&["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])?;
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let file = linux_autostart_file();
        if enabled {
            let exe = executable()?;
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&file, linux_desktop_entry(&exe)).map_err(|e| e.to_string())
        } else if file.exists() {
            std::fs::remove_file(&file).map_err(|e| e.to_string())
        } else {
            Ok(())
        }
    }
    #[cfg(target_os = "macos")]
    {
        let file = macos_launch_agent_file();
        if enabled {
            let exe = executable()?;
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&file, macos_plist(&exe)).map_err(|e| e.to_string())
        } else if file.exists() {
            std::fs::remove_file(&file).map_err(|e| e.to_string())
        } else {
            Ok(())
        }
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = enabled;
        Err("login startup is not supported on this platform".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_entry_starts_tray_shell() {
        let entry = linux_desktop_entry(Path::new("/opt/kl/kl"));
        assert!(entry.contains("Exec=\"/opt/kl/kl\" --tray"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true"));
    }

    #[test]
    fn macos_plist_starts_tray_shell_and_escapes_xml() {
        let plist = macos_plist(Path::new("/Applications/KL & Co.app/Contents/MacOS/kl"));
        assert!(plist.contains("<string>--tray</string>"));
        assert!(plist.contains("KL &amp; Co.app"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
    }
}

