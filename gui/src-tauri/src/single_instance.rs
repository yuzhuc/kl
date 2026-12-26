use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

static LOCK_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn lock_path() -> PathBuf {
    crate::files::kl_home_path().join("gui").join("single-instance.lock")
}

fn show_request_path() -> PathBuf {
    crate::files::kl_home_path().join("gui").join("show-request")
}

pub(crate) fn try_acquire() -> bool {
    let path = lock_path();
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return true;
        }
    }
    match OpenOptions::new().create(true).write(true).open(&path) {
        Ok(file) => match file.try_lock() {
            Ok(()) => {
                let mut guard = LOCK_FILE.lock().unwrap_or_else(|e| e.into_inner());
                *guard = Some(file);
                true
            }
            Err(_) => false,
        },
        Err(_) => true,
    }
}

pub(crate) fn signal_existing() {
    let path = show_request_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).write(true).truncate(true).open(&path) {
        let _ = writeln!(file, "{}", std::process::id());
    }
}

pub(crate) fn spawn_show_server<F>(mut on_show: F)
where
    F: FnMut() + Send + 'static,
{
    std::thread::spawn(move || {
        let mut last_seen: Option<SystemTime> = None;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            if let Ok(meta) = std::fs::metadata(show_request_path()) {
                if let Ok(modified) = meta.modified() {
                    if last_seen.map(|seen| modified > seen).unwrap_or(true) {
                        last_seen = Some(modified);
                        on_show();
                    }
                }
            }
        }
    });
}
