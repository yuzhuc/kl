use tauri::{AppHandle, Manager};

#[cfg(windows)]
#[repr(C)]
struct FlashInfo {
    size: u32,
    hwnd: isize,
    flags: u32,
    count: u32,
    timeout: u32,
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn FlashWindowEx(info: *mut FlashInfo) -> i32;
    fn MessageBeep(beep_type: u32) -> i32;
}

#[tauri::command]
pub fn notification_attention(app: AppHandle, sound: bool) {
    #[cfg(windows)]
    {
        if let Some(window) = app.get_webview_window("main") {
            if let Ok(hwnd) = window.hwnd() {
                let mut info = FlashInfo {
                    size: std::mem::size_of::<FlashInfo>() as u32,
                    hwnd: hwnd.0 as isize,
                    flags: 0x3 | 0xC,
                    count: 3,
                    timeout: 0,
                };
                unsafe {
                    FlashWindowEx(&mut info);
                }
            }
        }
        if sound {
            unsafe {
                MessageBeep(0xFFFF_FFFF);
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = sound;
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.request_user_attention(Some(tauri::UserAttentionType::Critical));
        }
    }
}