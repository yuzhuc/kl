//! One-time host screen-reader probe for the reduced-motion default.

use crate::config::Preferences;
use crate::motion::MotionMode;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;
use toml_edit::{DocumentMut, Item, Table, value};

const DETECTION_TIMEOUT: Duration = Duration::from_millis(450);

pub fn initialize(home: &Path, preferences: &mut Preferences) -> Result<(), String> {
    initialize_with_timeout(home, preferences, DETECTION_TIMEOUT, detect)
}

fn initialize_with_timeout(
    home: &Path,
    preferences: &mut Preferences,
    timeout: Duration,
    probe: impl FnOnce() -> bool + Send + 'static,
) -> Result<(), String> {
    if preferences.screen_reader_detection_done.is_some() {
        return Ok(());
    }
    let detected = detect_with_timeout(timeout, probe);
    if detected && !preferences.animations_configured {
        preferences.motion = MotionMode::Reduced;
    }
    persist_detection(home, detected, preferences.animations_configured)?;
    preferences.screen_reader_detection_done = Some(true);
    Ok(())
}

fn detect_with_timeout(timeout: Duration, probe: impl FnOnce() -> bool + Send + 'static) -> bool {
    let (tx, rx) = mpsc::sync_channel(1);
    let spawned = std::thread::Builder::new()
        .name("screen-reader".to_owned())
        .spawn(move || {
            let _ = tx.send(probe());
        });
    if spawned.is_err() {
        return false;
    }
    rx.recv_timeout(timeout).unwrap_or(false)
}

fn persist_detection(
    home: &Path,
    detected: bool,
    animations_configured: bool,
) -> Result<(), String> {
    let path = home.join("tui.toml");
    let mut doc = match std::fs::read_to_string(&path) {
        Ok(text) => text
            .parse::<DocumentMut>()
            .map_err(|error| format!("invalid {}: {error}", path.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => DocumentMut::new(),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    if marker_present(&doc) {
        return Ok(());
    }
    if doc.get("ui").is_none() {
        doc["ui"] = Item::Table(Table::new());
    }
    let ui = doc["ui"]
        .as_table_mut()
        .ok_or_else(|| format!("invalid {}: `ui` must be a table", path.display()))?;
    if detected && !animations_configured && ui.get("animations").is_none() {
        ui["animations"] = value(false);
    }
    ui["screen_reader_detection_done"] = value(true);
    std::fs::create_dir_all(home)
        .map_err(|error| format!("cannot create {}: {error}", home.display()))?;
    std::fs::write(&path, doc.to_string())
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn marker_present(doc: &DocumentMut) -> bool {
    doc.get("ui")
        .and_then(Item::as_table)
        .and_then(|ui| ui.get("screen_reader_detection_done"))
        .is_some()
}

#[cfg(windows)]
fn detect() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETSCREENREADER, SystemParametersInfoW};
    let mut enabled: windows_sys::core::BOOL = 0;
    // SAFETY: SPI_GETSCREENREADER writes one BOOL to this valid, aligned pointer.
    let success = unsafe {
        SystemParametersInfoW(
            SPI_GETSCREENREADER,
            0,
            (&mut enabled as *mut windows_sys::core::BOOL).cast(),
            0,
        )
    };
    (success != 0 && enabled != 0) || windows_screen_reader::narrator_running() == Some(true)
}

#[cfg(target_os = "macos")]
fn detect() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().isVoiceOverEnabled()
}

#[cfg(target_os = "linux")]
fn detect() -> bool {
    // shortcut: Linux detection shells out to gdbus, switch to a native D-Bus client if gdbus cannot be assumed.
    let atspi = run_probe(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.a11y.Bus",
            "--object-path",
            "/org/a11y/bus",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.a11y.Status",
            "ScreenReaderEnabled",
        ],
        Duration::from_millis(180),
    );
    if atspi.as_deref().and_then(gdbus_boolean) == Some(true) {
        return true;
    }
    let names = run_probe(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.ListNames",
        ],
        Duration::from_millis(180),
    );
    names.is_some_and(|output| {
        output.contains("org.gnome.Orca.Service") || output.contains("org.gnome.Orca1.Service")
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn detect() -> bool {
    false
}

#[cfg(target_os = "linux")]
fn gdbus_boolean(output: &str) -> Option<bool> {
    if output.contains("true") {
        Some(true)
    } else if output.contains("false") {
        Some(false)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn run_probe(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let mut output = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut output);
                }
                return Some(output);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(windows)]
mod windows_screen_reader {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;

    pub(super) fn narrator_running() -> Option<bool> {
        let current_session = process_session(std::process::id())?;
        // SAFETY: This requests a system-wide process snapshot and ignores the process ID.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let result = (|| {
            // SAFETY: All-zero is valid for this Win32 struct; dwSize must then be set.
            let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut inaccessible_match = false;
            // SAFETY: The snapshot is valid and entry is initialized and correctly sized.
            let mut has_entry = unsafe { Process32FirstW(snapshot, &mut entry) };
            while has_entry != 0 {
                let name_end = entry
                    .szExeFile
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..name_end])
                    .eq_ignore_ascii_case("Narrator.exe")
                {
                    match process_session(entry.th32ProcessID) {
                        Some(session) if session == current_session => return Some(true),
                        Some(_) => {}
                        None => inaccessible_match = true,
                    }
                }
                // SAFETY: The snapshot and output remain valid during iteration.
                has_entry = unsafe { Process32NextW(snapshot, &mut entry) };
            }
            // SAFETY: This immediately follows the failed enumeration call.
            (unsafe { GetLastError() } == ERROR_NO_MORE_FILES && !inaccessible_match)
                .then_some(false)
        })();
        // SAFETY: This closes the successful snapshot exactly once after its last use.
        unsafe { CloseHandle(snapshot) };
        result
    }

    fn process_session(process_id: u32) -> Option<u32> {
        let mut session = 0;
        // SAFETY: The API writes a session ID to this valid output pointer.
        (unsafe { ProcessIdToSessionId(process_id, &mut session) } != 0).then_some(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    #[test]
    fn detected_screen_reader_defaults_to_reduced_motion_and_persists() {
        let home = tempfile::tempdir().unwrap();
        let mut preferences = Preferences::default();
        initialize_with_timeout(
            home.path(),
            &mut preferences,
            Duration::from_secs(1),
            || true,
        )
        .unwrap();
        assert_eq!(preferences.motion, MotionMode::Reduced);
        assert_eq!(preferences.screen_reader_detection_done, Some(true));

        let saved = Preferences::load(home.path()).unwrap();
        assert_eq!(saved.motion, MotionMode::Reduced);
        assert!(saved.animations_configured);
        assert_eq!(saved.screen_reader_detection_done, Some(true));
    }

    #[test]
    fn explicit_animations_win_over_screen_reader_default() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("tui.toml"), "[ui]\nanimations = true\n").unwrap();
        let mut preferences = Preferences::load(home.path()).unwrap();
        initialize_with_timeout(
            home.path(),
            &mut preferences,
            Duration::from_secs(1),
            || true,
        )
        .unwrap();
        assert_eq!(preferences.motion, MotionMode::Animated);
        let saved = Preferences::load(home.path()).unwrap();
        assert_eq!(saved.motion, MotionMode::Animated);
        assert!(saved.animations_configured);
    }

    #[test]
    fn existing_marker_skips_the_probe() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "[ui]\nscreen_reader_detection_done = false\n",
        )
        .unwrap();
        let mut preferences = Preferences::load(home.path()).unwrap();
        let called = Arc::new(AtomicBool::new(false));
        let probe_called = Arc::clone(&called);
        initialize_with_timeout(
            home.path(),
            &mut preferences,
            Duration::from_secs(1),
            move || {
                probe_called.store(true, Ordering::SeqCst);
                true
            },
        )
        .unwrap();
        assert!(!called.load(Ordering::SeqCst));
        assert_eq!(preferences.motion, MotionMode::Animated);
    }

    #[test]
    fn missing_screen_reader_records_marker_without_disabling_animations() {
        let home = tempfile::tempdir().unwrap();
        let mut preferences = Preferences::default();
        initialize_with_timeout(
            home.path(),
            &mut preferences,
            Duration::from_secs(1),
            || false,
        )
        .unwrap();
        let saved = Preferences::load(home.path()).unwrap();
        assert_eq!(saved.motion, MotionMode::Animated);
        assert!(!saved.animations_configured);
        assert_eq!(saved.screen_reader_detection_done, Some(true));
    }

    #[test]
    fn detection_preserves_comments_and_unrelated_config() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join("tui.toml"),
            "# keep this comment\n[theme]\nname = \"quiet\"\n\n[ui]\nraw_output_mode = true\n",
        )
        .unwrap();
        let mut preferences = Preferences::load(home.path()).unwrap();
        initialize_with_timeout(
            home.path(),
            &mut preferences,
            Duration::from_secs(1),
            || true,
        )
        .unwrap();
        let text = std::fs::read_to_string(home.path().join("tui.toml")).unwrap();
        assert!(text.contains("# keep this comment"), "{text}");
        assert!(text.contains("raw_output_mode = true"), "{text}");
        assert!(text.contains("animations = false"), "{text}");
        assert!(
            text.contains("screen_reader_detection_done = true"),
            "{text}"
        );
    }

    #[test]
    fn probe_timeout_falls_back_to_false() {
        let started = Instant::now();
        let detected = detect_with_timeout(Duration::from_millis(10), || {
            std::thread::sleep(Duration::from_millis(80));
            true
        });
        assert!(!detected);
        assert!(started.elapsed() < Duration::from_millis(70));
    }
}
