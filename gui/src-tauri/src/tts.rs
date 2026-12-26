use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

#[derive(Clone, Default)]
pub(crate) struct TtsState {
    child: Arc<Mutex<Option<Child>>>,
    generation: Arc<AtomicU64>,
}

impl TtsState {
    pub(crate) fn cancel(&self) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        generation
    }
}

fn clean_temp_file(path: &std::path::Path) {
    let _ = std::fs::remove_file(path);
}

fn temp_file_name(pid: u32, generation: u64) -> String {
    format!("kl-readaloud-{pid}-{generation}.txt")
}

#[tauri::command]
pub(crate) fn tts_speak(
    app: AppHandle,
    state: State<'_, TtsState>,
    text: String,
    label: String,
) -> Result<(), String> {
    let generation = state.cancel();
    if text.trim().is_empty() {
        return Ok(());
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        let path = std::env::temp_dir().join(temp_file_name(std::process::id(), generation));
        std::fs::write(&path, &text).map_err(|error| error.to_string())?;
        let literal = path.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Speech; (New-Object System.Speech.Synthesis.SpeechSynthesizer).Speak([IO.File]::ReadAllText('{literal}')); Remove-Item -LiteralPath '{literal}' -ErrorAction SilentlyContinue"
        );
        let mut command = Command::new("powershell");
        command
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000);
        let child = command.spawn().map_err(|error| {
            clean_temp_file(&path);
            error.to_string()
        })?;
        *state.child.lock().map_err(|_| "tts state poisoned".to_string())? = Some(child);
        let child_arc = state.child.clone();
        let generation_arc = state.generation.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(50));
                if generation_arc.load(Ordering::SeqCst) != generation {
                    clean_temp_file(&path);
                    return;
                }
                let exited = {
                    let mut guard = match child_arc.lock() {
                        Ok(guard) => guard,
                        Err(_) => return,
                    };
                    guard.as_mut().map(|child| matches!(child.try_wait(), Ok(Some(_)))).unwrap_or(false)
                };
                if !exited {
                    continue;
                }
                if generation_arc.load(Ordering::SeqCst) == generation {
                    if let Ok(mut guard) = child_arc.lock() {
                        let _ = guard.take();
                    }
                    let _ = app.emit("tts-ended", serde_json::json!({ "generation": generation, "label": label }));
                }
                clean_temp_file(&path);
                return;
            }
        });
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = app;
        let _ = label;
        Err("当前平台不支持系统朗读".to_string())
    }
}

#[tauri::command]
pub(crate) fn tts_stop(state: State<'_, TtsState>) {
    state.cancel();
}

#[cfg(test)]
mod tests {
    use super::TtsState;

    #[test]
    fn cancel_is_idempotent_and_advances_generation() {
        let state = TtsState::default();
        assert_eq!(state.cancel(), 1);
        assert_eq!(state.cancel(), 2);
    }

    #[test]
    fn temp_file_name_is_unique_per_generation() {
        assert_ne!(super::temp_file_name(7, 1), super::temp_file_name(7, 2));
    }
}
