mod attention;
mod automation;
mod autostart;
mod single_instance;
mod browser;
mod core;
mod files;
mod terminal;
mod tts;
#[cfg(windows)]
mod window_resize;

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_runtime_cef::{RuntimeStyle, WebviewWindowBuilderCefExt};

static ALLOW_CLOSE: AtomicBool = AtomicBool::new(false);

fn is_smoke() -> bool {
    std::env::var_os("KL_GUI_SMOKE_EXIT").is_some()
}

fn is_tray_start() -> bool {
    std::env::args().any(|arg| arg == "--tray")
}

#[tauri::command]
fn launch_flags() -> serde_json::Value {
    serde_json::json!({
        "smoke": is_smoke(),
        "tray": is_tray_start(),
        "capture": std::env::var_os("KL_GUI_CAPTURE").is_some(),
    })
}

fn is_new_window() -> bool {
    std::env::args().any(|arg| arg == "--new-window")
}

#[tauri::command]
fn system_motion_enabled() -> bool {
    #[cfg(windows)]
    {
        let out = Command::new("reg.exe")
            .args(["query", r"HKCU\Control Panel\Desktop\WindowMetrics", "/v", "MinAnimate"])
            .output();
        if let Ok(out) = out {
            let text = String::from_utf8_lossy(&out.stdout);
            if text.contains("0x0") {
                return false;
            }
        }
        true
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("defaults")
            .args(["read", "com.apple.universalaccess", "reduceMotion"])
            .output();
        if let Ok(out) = out {
            let text = String::from_utf8_lossy(&out.stdout);
            return text.trim() != "1";
        }
        true
    }
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output();
        if let Ok(out) = out {
            let text = String::from_utf8_lossy(&out.stdout);
            return text.trim() == "true";
        }
        true
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        true
    }
}
#[tauri::command]
fn window_resize_origin(window: tauri::WebviewWindow) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|error| error.to_string())?;
        let (x, y, width, height) = window_resize::bounds(hwnd.0 as isize)?;
        Ok(serde_json::json!({
            "x": x,
            "y": y,
            "width": width,
            "height": height,
            "minWidth": MIN_WINDOW_WIDTH,
            "minHeight": MIN_WINDOW_HEIGHT,
        }))
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        Err("window resizing is not supported on this platform".to_string())
    }
}

#[tauri::command]
fn window_resize_to(
    window: tauri::WebviewWindow,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|error| error.to_string())?;
        window_resize::set_bounds(hwnd.0 as isize, x, y, width, height)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, x, y, width, height);
        Err("window resizing is not supported on this platform".to_string())
    }
}
#[tauri::command]
fn window_hide(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn window_exit_background(app: AppHandle) {
    ALLOW_CLOSE.store(true, Ordering::Relaxed);
    if let Some(state) = app.try_state::<core::CoreState>() {
        core::shutdown(state.inner());
    }
    if let Some(state) = app.try_state::<tts::TtsState>() {
        state.cancel();
    }
    app.exit(0);
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn toggle_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        let focused = window.is_focused().unwrap_or(false);
        if visible && focused {
            let _ = window.hide();
        } else {
            show_main(app);
        }
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open KL", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Exit KL background", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &exit])?;
    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip("KL")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "exit" => window_exit_background(app.clone()),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn valid_cef_debug_port(value: &str) -> Option<u16> {
    value.parse::<u16>().ok().filter(|port| *port >= 1024)
}

const MIN_WINDOW_WIDTH: f64 = 960.0;
const MIN_WINDOW_HEIGHT: f64 = 640.0;
const MAX_WINDOW_WIDTH: f64 = 1280.0;
const MAX_WINDOW_HEIGHT: f64 = 820.0;

fn startup_window_size(work_area_width: u32, work_area_height: u32, scale_factor: f64) -> (f64, f64) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let width = (0.85 * f64::from(work_area_width) / scale)
        .round()
        .clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
    let height = (0.8 * f64::from(work_area_height) / scale)
        .round()
        .clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
    (width, height)
}

fn cef_config() -> tauri_runtime_cef::Cef {
    let mut cef =
        tauri_runtime_cef::Cef::default().command_line_arg("--disable-lcd-text", None::<String>);
    // Optional profile directory for isolated or portable runs. Normal launches
    // keep the platform cache location so browser login state survives upgrades.
    if let Ok(path) = std::env::var("KL_GUI_CEF_CACHE") {
        if !path.trim().is_empty() {
            cef = cef.root_cache_path(path.trim());
        }
    }
    // Opt-in CDP endpoint for diagnostics; normal launches keep it disabled.
    let port = std::env::var("KL_GUI_CEF_DEBUG_PORT")
        .ok()
        .and_then(|value| valid_cef_debug_port(&value));
    match port {
        Some(port) => cef.remote_debugging(tauri_runtime_cef::RemoteDebugging::Port {
            port,
            allowed_origins: Vec::new(),
        }),
        None => cef,
    }
}

#[tauri::command]
fn open_new_window() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    Command::new(exe)
        .arg("--new-window")
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn run() {
    if !is_new_window() && !single_instance::try_acquire() {
        single_instance::signal_existing();
        return;
    }
    tauri::Builder::default()
        .runtime(cef_config())
        .plugin(tauri_plugin_dialog::init())
        .manage(core::CoreState::default())
        .manage(terminal::TermState::default())
        .manage(tts::TtsState::default())
        .setup(|app| {
            let (width, height) = app
                .primary_monitor()
                .ok()
                .flatten()
                .map(|monitor| {
                    let work = monitor.work_area();
                    startup_window_size(work.size.width, work.size.height, monitor.scale_factor())
                })
                .unwrap_or((MAX_WINDOW_WIDTH, MAX_WINDOW_HEIGHT));
            let main_window = WebviewWindowBuilder::new(app.handle(), "main", WebviewUrl::default())
                .title("kl")
                .inner_size(width, height)
                .min_inner_size(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT)
                .center()
                .decorations(false)
                .theme(Some(tauri::Theme::Dark))
                .browser_runtime_style(RuntimeStyle::Alloy)
                .build()?;
            build_tray(app.handle())?;
            if !is_smoke() {
                automation::spawn(app.handle().clone());
            }
            if !is_new_window() {
                let show_handle = app.handle().clone();
                single_instance::spawn_show_server(move || show_main(&show_handle));
            }
            let handle = app.handle().clone();
            main_window.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if ALLOW_CLOSE.load(Ordering::Relaxed) || is_smoke() {
                        return;
                    }
                    api.prevent_close();
                    let _ = handle.emit("kl-close-requested", ());
                }
            });
            if is_tray_start() {
                let _ = main_window.hide();
            }
            if is_smoke() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1200));
                    handle.exit(0);
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            core::core_connect,
            core::core_reconnect,
            core::core_test,
            core::core_request,
            core::core_disconnect,
            core::session_create,
            core::session_switch,
            core::session_turn_start,
            core::session_attachment_put,
            core::session_turn_cancel,
            core::session_respond_approval,
            core::session_respond_user_input,
            core::session_take_write_lease,
            files::state_read,
            files::state_write,
            files::home_dir,
            files::kl_home_dir,
            files::find_readme,
            files::app_log_write,
            files::directory_exists,
            files::list_dir,
            autostart::autostart_set,
            autostart::autostart_get,
            window_hide,
            window_exit_background,
            window_resize_origin,
            window_resize_to,
            system_motion_enabled,
            attention::notification_attention,
            launch_flags,
            browser::open_external,
            browser::open_path,
            browser::browser_open,
            browser::browser_navigate,
            browser::browser_set_bounds,
            browser::browser_set_visible,
            browser::browser_reload,
            browser::browser_back,
            browser::browser_forward,
            browser::browser_history,
            browser::browser_close,
            open_new_window,
            terminal::term_create,
            terminal::term_write,
            terminal::term_resize,
            terminal::term_close,
            files::file_read,
            files::file_read_optional,
            files::state_export_backup,
            files::state_import_backup,
            files::file_write,
            files::file_create,
            files::file_delete,
            files::file_rename,
            files::file_copy,
            files::read_file_base64,
            files::dir_size,
            files::git_status,
            files::git_worktree_list,
            files::git_worktree_create,
            files::git_worktree_remove,
            files::import_scan,
            files::import_apply,
            files::pr_list,
            files::pr_diff,
            automation::automation_run_now,
            tts::tts_speak,
            tts::tts_stop,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn valid_cef_debug_port_accepts_tcp_ports() {
        assert_eq!(super::valid_cef_debug_port("1024"), Some(1024));
        assert_eq!(super::valid_cef_debug_port("9223"), Some(9223));
        assert_eq!(super::valid_cef_debug_port("1023"), None);
        assert_eq!(super::valid_cef_debug_port("65536"), None);
        assert_eq!(super::valid_cef_debug_port("abc"), None);
    }

    #[test]
    fn startup_window_size_matches_avalonia_clamps() {
        assert_eq!(super::startup_window_size(3840, 2080, 2.0), (1280.0, 820.0));
        assert_eq!(super::startup_window_size(1366, 728, 1.0), (1161.0, 640.0));
        assert_eq!(super::startup_window_size(1000, 600, 1.0), (960.0, 640.0));
        assert_eq!(super::startup_window_size(1920, 1040, 0.0), (1280.0, 820.0));
    }
}
