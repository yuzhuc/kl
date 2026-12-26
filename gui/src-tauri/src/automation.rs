use crate::core::{detached_options, CoreState};
use crate::files;
use chrono::{DateTime, Datelike, Duration, FixedOffset, Local, NaiveTime, Weekday};
use kl_sdk::protocol::ApprovalDecision;
use kl_sdk::session::{EventPoll, SessionClient};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration as StdDuration;
use tauri::{AppHandle, Emitter, Manager};

fn running_items() -> &'static Mutex<HashSet<String>> {
    static RUNNING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    RUNNING.get_or_init(|| Mutex::new(HashSet::new()))
}

fn try_begin(id: &str) -> bool {
    !id.is_empty()
        && running_items()
            .lock()
            .map(|mut running| running.insert(id.to_string()))
            .unwrap_or(false)
}

fn end(id: &str) {
    if let Ok(mut running) = running_items().lock() {
        running.remove(id);
    }
}

fn parse_rfc3339(text: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(text).ok()
}

fn is_due(item: &Value, now: &DateTime<FixedOffset>) -> bool {
    if item.get("enabled").and_then(Value::as_bool) != Some(true) {
        return false;
    }
    let Some(next) = item.get("nextRunAt").and_then(Value::as_str).and_then(parse_rfc3339) else {
        return false;
    };
    if next > *now {
        return false;
    }
    let weekdays_only = item.get("weekdaysOnly").and_then(Value::as_bool).unwrap_or(false);
    if weekdays_only && matches!(now.weekday(), Weekday::Sat | Weekday::Sun) {
        return false;
    }
    true
}

/// Mirrors the Avalonia ComputeNextRun: daily/weekly schedules fire at TimeOfDay.
fn compute_next_run(item: &Value, now: &DateTime<FixedOffset>) -> DateTime<FixedOffset> {
    let interval = item.get("intervalMinutes").and_then(Value::as_i64).unwrap_or(60);
    if interval == 1440 || interval == 10080 {
        if let Some(time_text) = item.get("timeOfDay").and_then(Value::as_str) {
            if let Ok(time) = NaiveTime::parse_from_str(time_text, "%H:%M") {
                let days = if interval == 10080 { 7 } else { 1 };
                if let Some(date) = now.date_naive().checked_add_signed(Duration::days(days)) {
                    if let Some(candidate) = date.and_time(time).and_local_timezone(*now.offset()).single() {
                        return candidate;
                    }
                }
            }
        }
    }
    *now + Duration::minutes(interval.max(1))
}

fn resolve_workspace(state: &Value) -> String {
    if let Some(ws) = state.get("workspace").and_then(Value::as_str) {
        if !ws.trim().is_empty() {
            return ws.to_string();
        }
    }
    let active_id = state.get("activeWorkspaceId").and_then(Value::as_str).unwrap_or("");
    if let Some(workspaces) = state.get("workspaces").and_then(Value::as_array) {
        for w in workspaces {
            let id = w.get("Id").or_else(|| w.get("id")).and_then(Value::as_str).unwrap_or("");
            if !active_id.is_empty() && id == active_id {
                if let Some(p) = w.get("Path").or_else(|| w.get("path")).and_then(Value::as_str) {
                    if !p.trim().is_empty() {
                        return p.to_string();
                    }
                }
            }
        }
        if let Some(first) = workspaces.first() {
            if let Some(p) = first.get("Path").or_else(|| first.get("path")).and_then(Value::as_str) {
                if !p.trim().is_empty() {
                    return p.to_string();
                }
            }
        }
    }
    files::kl_home_path().parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| ".".to_string())
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Runs one automation on a throwaway core session, mirroring Avalonia RunEphemeralTurnAsync.
fn run_ephemeral(app: &AppHandle, item: &Value) -> Result<(String, String), String> {
    let prompt = item.get("prompt").and_then(Value::as_str).unwrap_or("").to_string();
    if prompt.trim().is_empty() {
        return Err("empty prompt".to_string());
    }
    let state = app.state::<CoreState>();
    let client = SessionClient::open_detached(detached_options(state.inner()))
        .map_err(|e| e.to_string())?;
    let full_state = files::read_state_value().unwrap_or(Value::Null);
    let workspace = resolve_workspace(&full_state);
    let snapshot = client.create_session(Path::new(&workspace)).map_err(|e| e.to_string())?;
    let session_id = snapshot.session_id;
    if let Some(model) = item.get("model").and_then(Value::as_str) {
        let mut parts = model.splitn(2, '/');
        let provider = parts.next().unwrap_or("");
        let model_name = parts.next().unwrap_or("");
        if !provider.is_empty() && !model_name.is_empty() {
            client.set_model(Some(provider.to_string()), Some(model_name.to_string()));
        }
    }
    if let Some(effort) = item.get("effort").and_then(Value::as_str) {
        if !effort.trim().is_empty() {
            client.set_reasoning_effort(Some(effort.to_string()));
        }
    }
    client.start_turn(&prompt, Vec::new()).map_err(|e| e.to_string())?;
    let mut accumulated = String::new();
    loop {
        match client.poll_event(StdDuration::from_millis(500)) {
            EventPoll::Event(value) => {
                let event = value.get("params").and_then(|p| p.get("event"));
                let Some(event) = event else { continue };
                let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
                let data = event.get("data").cloned().unwrap_or(Value::Null);
                match kind {
                    "turn.delta" => {
                        if let Some(t) = data.get("text").and_then(Value::as_str) {
                            accumulated.push_str(t);
                        }
                    }
                    "turn.completed" => {
                        let text = data.get("text").and_then(Value::as_str).filter(|t| !t.trim().is_empty()).map(str::to_string).unwrap_or(accumulated);
                        let text = text.trim().to_string();
                        if text.is_empty() {
                            return Err("模型没有返回可保存的正文结果。".to_string());
                        }
                        return Ok((session_id, truncate_chars(&text, 12000)));
                    }
                    "turn.failed" | "error" => {
                        let msg = data.get("message").and_then(Value::as_str).filter(|t| !t.is_empty())
                            .or_else(|| data.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()))
                            .unwrap_or("自动化任务执行失败。");
                        return Err(msg.to_string());
                    }
                    "tool.approval.requested" => {
                        if let Some(aid) = data.get("approval_id").and_then(Value::as_str) {
                            let _ = client.respond_approval(aid, ApprovalDecision::Deny);
                        }
                    }
                    _ => {}
                }
            }
            EventPoll::Timeout => {}
            EventPoll::Closed => return Err("connection closed".to_string()),
        }
    }
}

fn finish(app: &AppHandle, item: &Value, outcome: &Result<(String, String), String>) {
    let id = item.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let name = item.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let now = Local::now().fixed_offset();
    let (status, result, session_id) = match outcome {
        Ok((sid, text)) => ("completed", text.clone(), sid.clone()),
        Err(error) => ("failed", error.clone(), String::new()),
    };
    if let Some(mut state) = files::read_state_value() {
        if let Some(items) = state.get_mut("automations").and_then(Value::as_array_mut) {
            for entry in items.iter_mut() {
                let entry_id = entry.get("id").and_then(Value::as_str).unwrap_or("");
                if entry_id == id && !id.is_empty() {
                    entry["lastRunAt"] = json!(now.to_rfc3339());
                    entry["lastStatus"] = json!(status);
                    entry["lastResult"] = json!(result);
                    let enabled = entry.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                    if enabled {
                        let snapshot = entry.clone();
                        let next = compute_next_run(&snapshot, &now);
                        entry["nextRunAt"] = json!(next.to_rfc3339());
                    } else if let Some(obj) = entry.as_object_mut() {
                        obj.remove("nextRunAt");
                    }
                }
            }
        }
        let _ = files::write_state_value(&state);
    }
    let _ = app.emit("automation-ran", json!({
        "id": id,
        "name": name,
        "sessionId": session_id,
        "status": status,
        "result": result,
        "notify": item.get("notify").and_then(Value::as_str).unwrap_or("important"),
        "newChatEachRun": item.get("newChatEachRun").and_then(Value::as_bool).unwrap_or(false),
    }));
}

fn run_one(app: &AppHandle, item: &Value) {
    let id = item.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let _ = app.emit("automation-started", json!({ "id": id }));
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_ephemeral(app, item)))
        .unwrap_or_else(|_| Err("automation task panicked".to_string()));
    finish(app, item, &outcome);
    end(&id);
}

fn tick(app: &AppHandle) {
    let Some(state) = files::read_state_value() else { return };
    let now = Local::now().fixed_offset();
    let Some(items) = state.get("automations").and_then(Value::as_array) else { return };
    let due: Vec<Value> = items.iter().filter(|item| is_due(item, &now)).cloned().collect();
    for item in &due {
        let id = item.get("id").and_then(Value::as_str).unwrap_or("");
        if try_begin(id) {
            run_one(app, item);
        }
    }
}

pub(crate) fn spawn(app: AppHandle) {
    std::thread::spawn(move || loop {
        tick(&app);
        std::thread::sleep(StdDuration::from_secs(30));
    });
}

#[tauri::command]
pub(crate) fn automation_run_now(app: AppHandle, id: String) -> Result<(), String> {
    let state = files::read_state_value().ok_or_else(|| "state unavailable".to_string())?;
    let item = state
        .get("automations")
        .and_then(Value::as_array)
        .and_then(|items| items.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(id.as_str())).cloned())
        .ok_or_else(|| "automation not found".to_string())?;
    if !try_begin(&id) {
        return Err("automation already running".to_string());
    }
    std::thread::spawn(move || run_one(&app, &item));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(text).unwrap()
    }

    #[test]
    fn daily_next_run_uses_time_of_day_tomorrow() {
        let item = json!({ "intervalMinutes": 1440, "timeOfDay": "09:30" });
        let next = compute_next_run(&item, &at("2026-01-05T15:00:00+08:00"));
        assert_eq!(next.to_rfc3339(), "2026-01-06T09:30:00+08:00");
    }

    #[test]
    fn weekly_and_interval_fallback() {
        let weekly = json!({ "intervalMinutes": 10080, "timeOfDay": "08:00" });
        assert_eq!(compute_next_run(&weekly, &at("2026-01-05T15:00:00+08:00")).to_rfc3339(), "2026-01-12T08:00:00+08:00");
        let hourly = json!({ "intervalMinutes": 60, "timeOfDay": "08:00" });
        assert_eq!(compute_next_run(&hourly, &at("2026-01-05T15:00:00+08:00")).to_rfc3339(), "2026-01-05T16:00:00+08:00");
    }

    #[test]
    fn due_respects_weekdays_only() {
        // 2026-01-03 is a Saturday, 2026-01-05 is a Monday.
        let item = json!({ "enabled": true, "weekdaysOnly": true, "nextRunAt": "2026-01-03T09:00:00+08:00" });
        assert!(!is_due(&item, &at("2026-01-03T10:00:00+08:00")));
        assert!(is_due(&item, &at("2026-01-05T10:00:00+08:00")));
        let disabled = json!({ "enabled": false, "nextRunAt": "2026-01-01T09:00:00+08:00" });
        assert!(!is_due(&disabled, &at("2026-01-05T10:00:00+08:00")));
    }
}
