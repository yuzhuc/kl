#![cfg_attr(windows, windows_subsystem = "windows")]

#[tauri_runtime_cef::cef_entry_point]
fn main() {
    kl_gui_tauri_lib::run()
}
