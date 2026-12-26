#[cfg(not(windows))]
use std::process::{Command, Stdio};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Webview, WebviewUrl};
use tauri_runtime_cef::{FrameEventKind, RuntimeStyle, WebviewBuilderCefExt};

const DEFAULT_BROWSER_LABEL: &str = "browser";

fn open_with_shell(target: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_shell_execute(std::ffi::OsStr::new(target), None)
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("--")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
fn windows_shell_execute(
    file: &std::ffi::OsStr,
    parameters: Option<&str>,
) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> *mut core::ffi::c_void;
    }

    fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    let operation = wide(std::ffi::OsStr::new("open"));
    let file = wide(file);
    let parameters = parameters.map(|value| wide(std::ffi::OsStr::new(value)));
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            parameters
                .as_ref()
                .map_or(std::ptr::null(), |value| value.as_ptr()),
            std::ptr::null(),
            1,
        )
    };
    if result as usize > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW failed with code {}", result as usize))
    }
}

fn try_open_in_vscode(path: &str) -> bool {
    #[cfg(windows)]
    {
        let parameters = format!("--reuse-window \"{}\"", path.replace('"', "\"\""));
        windows_shell_execute(std::ffi::OsStr::new("code"), Some(&parameters)).is_ok()
    }
    #[cfg(not(windows))]
    {
        Command::new("code")
            .args(["--reuse-window", path])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    }
}

fn open_path_with<F, G>(path: &str, target: &str, try_vscode: F, open_system: G) -> Result<(), String>
where
    F: FnOnce(&str) -> bool,
    G: FnOnce(&str) -> Result<(), String>,
{
    if path.trim().is_empty() {
        return Err("path is required".to_string());
    }
    if target.trim().eq_ignore_ascii_case("vscode") && try_vscode(path) {
        return Ok(());
    }
    open_system(path)
}

#[tauri::command]
pub(crate) fn open_external(url: String) -> Result<(), String> {
    open_with_shell(&url)
}

#[tauri::command]
pub(crate) fn open_path(path: String, target: String) -> Result<(), String> {
    open_path_with(&path, &target, try_open_in_vscode, open_with_shell)
}

fn resolve_label(label: Option<String>) -> Result<String, String> {
    let label = label.unwrap_or_else(|| DEFAULT_BROWSER_LABEL.to_string());
    let valid = !label.is_empty()
        && label.len() <= 64
        && label
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_');
    if !valid {
        return Err("invalid browser label".to_string());
    }
    Ok(label)
}

fn parse_url(url: &str) -> Result<tauri::Url, String> {
    url.parse().map_err(|e| format!("bad url: {e}"))
}

#[tauri::command]
pub(crate) fn browser_open(
    app: AppHandle,
    label: Option<String>,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let label = resolve_label(label)?;
    let parsed = parse_url(&url)?;
    match app.get_webview(&label) {
        Some(webview) => {
            webview
                .navigate(parsed)
                .map_err(|e| format!("navigate: {e}"))?;
            set_browser_bounds(&webview, x, y, width, height)?;
            webview.show().map_err(|e| e.to_string())?;
        }
        None => {
            let navigation_app = app.clone();
            let navigation_label = label.clone();
            let load_app = app.clone();
            let load_label = label.clone();
            let title_app = app.clone();
            let title_label = label.clone();
            let frame_app = app.clone();
            let frame_label = label.clone();
            let builder =
                tauri::webview::WebviewBuilder::new(&label, WebviewUrl::External(parsed))
                    .position(PhysicalPosition::new(x, y))
                    .size(PhysicalSize::new(width.max(1.0), height.max(1.0)))
                    .on_navigation(move |url| {
                        let _ = navigation_app.emit(
                            "browser-navigation",
                            serde_json::json!({ "label": navigation_label, "url": url.as_str() }),
                        );
                        true
                    })
                    .on_page_load(move |_, payload| {
                        if payload.event() == PageLoadEvent::Finished {
                            let _ = load_app.emit(
                                "browser-navigation",
                                serde_json::json!({ "label": load_label, "url": payload.url().as_str() }),
                            );
                        }
                    })
                    .on_document_title_changed(move |_, title| {
                        let _ = title_app.emit(
                            "browser-title",
                            serde_json::json!({ "label": title_label, "title": title }),
                        );
                    })
                    .on_frame_event(move |event| {
                        if !event.is_main {
                            return;
                        }
                        match event.kind {
                            FrameEventKind::LoadingStateChanged { is_loading } => {
                                let _ = frame_app.emit(
                                    "browser-loading",
                                    serde_json::json!({ "label": frame_label, "loading": is_loading }),
                                );
                            }
                            FrameEventKind::NavigationFailed { url } => {
                                let _ = frame_app.emit(
                                    "browser-error",
                                    serde_json::json!({ "label": frame_label, "url": url.as_str() }),
                                );
                            }
                            _ => {}
                        }
                    })
                    .browser_runtime_style(RuntimeStyle::Alloy);
            let _webview = app
                .get_window("main")
                .ok_or("main window not found")?
                .add_child(builder)
                .map_err(|e| format!("create webview: {e}"))?;
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn browser_navigate(
    app: AppHandle,
    label: Option<String>,
    url: String,
) -> Result<(), String> {
    let label = resolve_label(label)?;
    let parsed = parse_url(&url)?;
    let webview = app
        .get_webview(&label)
        .ok_or_else(|| "browser webview not found".to_string())?;
    webview
        .navigate(parsed)
        .map_err(|e| format!("navigate: {e}"))
}

pub(crate) fn set_browser_bounds(
    webview: &Webview,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    webview
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| e.to_string())?;
    webview
        .set_size(PhysicalSize::new(width.max(1.0), height.max(1.0)))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn browser_set_bounds(
    app: AppHandle,
    label: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let label = resolve_label(label)?;
    match app.get_webview(&label) {
        Some(webview) => set_browser_bounds(&webview, x, y, width, height),
        None => Ok(()),
    }
}

#[tauri::command]
pub(crate) fn browser_set_visible(app: AppHandle, label: Option<String>, visible: bool) {
    let Ok(label) = resolve_label(label) else {
        return;
    };
    if let Some(webview) = app.get_webview(&label) {
        if visible {
            let _ = webview.show();
        } else {
            let _ = webview.hide();
        }
    }
}

#[tauri::command]
pub(crate) fn browser_reload(app: AppHandle, label: Option<String>) {
    let Ok(label) = resolve_label(label) else {
        return;
    };
    if let Some(webview) = app.get_webview(&label) {
        let _ = webview.reload();
    }
}

#[tauri::command]
pub(crate) fn browser_back(app: AppHandle, label: Option<String>) {
    let Ok(label) = resolve_label(label) else {
        return;
    };
    if let Some(webview) = app.get_webview(&label) {
        // CEF 156 can skip renderer-initiated history entries through native GoBack.
        let _ = webview.eval("history.back()");
    }
}

#[tauri::command]
pub(crate) fn browser_forward(app: AppHandle, label: Option<String>) {
    let Ok(label) = resolve_label(label) else {
        return;
    };
    if let Some(webview) = app.get_webview(&label) {
        // Keep history movement symmetric with browser_back on the CEF runtime.
        let _ = webview.eval("history.forward()");
    }
}

#[tauri::command]
pub(crate) fn browser_history(
    app: AppHandle,
    label: Option<String>,
) -> Result<serde_json::Value, String> {
    let label = resolve_label(label)?;
    let Some(webview) = app.get_webview(&label) else {
        return Ok(serde_json::json!({
            "canGoBack": false,
            "canGoForward": false,
            "url": "",
        }));
    };
    Ok(serde_json::json!({
        "canGoBack": webview.can_go_back().unwrap_or(false),
        "canGoForward": webview.can_go_forward().unwrap_or(false),
        "url": webview.url().map(|url| url.to_string()).unwrap_or_default(),
    }))
}

#[tauri::command]
pub(crate) fn browser_close(app: AppHandle, label: Option<String>) {
    let Ok(label) = resolve_label(label) else {
        return;
    };
    if let Some(webview) = app.get_webview(&label) {
        let _ = webview.close();
    }
}

#[cfg(test)]
mod tests {
    use super::{open_path_with, resolve_label};

    #[test]
    fn browser_labels_are_bounded_to_cef_safe_identifiers() {
        assert_eq!(resolve_label(None).unwrap(), "browser");
        assert_eq!(resolve_label(Some("browser-tab_2".into())).unwrap(), "browser-tab_2");
        assert!(resolve_label(Some(String::new())).is_err());
        assert!(resolve_label(Some("bad:label".into())).is_err());
        assert!(resolve_label(Some("x".repeat(65))).is_err());
    }

    #[test]
    fn open_path_uses_system_target_and_falls_back_when_vscode_is_missing() {
        let mut opened = None;
        open_path_with(
            "C:/repo/README.md",
            "system",
            |_| panic!("system target must not try VS Code"),
            |path| {
                opened = Some(path.to_string());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(opened.as_deref(), Some("C:/repo/README.md"));

        let mut vscode_called = false;
        let mut fallback = None;
        open_path_with(
            "C:/repo/config.toml",
            "VSCODE",
            |_| {
                vscode_called = true;
                false
            },
            |path| {
                fallback = Some(path.to_string());
                Ok(())
            },
        )
        .unwrap();
        assert!(vscode_called);
        assert_eq!(fallback.as_deref(), Some("C:/repo/config.toml"));
    }

    #[test]
    fn open_path_keeps_vscode_launch_when_available_and_rejects_empty_paths() {
        let mut fallback_called = false;
        open_path_with(
            "C:/repo/hooks.toml",
            "vscode",
            |_| true,
            |_| {
                fallback_called = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(!fallback_called);
        assert!(open_path_with("  ", "vscode", |_| true, |_| Ok(())).is_err());
    }
}