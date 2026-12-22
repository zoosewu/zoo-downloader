//! System notifications for downloads: finished or failed, and started when it will take a
//! while. A click shows the main window with the task selected (`FOCUS_TASK_EVENT`).

use crate::app_window;
use crate::commands::error::CmdResult;
use crate::commands::settings::SettingsState;
use crate::downloads::Downloads;
use crate::MAIN_WINDOW;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use ts_rs::TS;
use zoo_core::{Phase, Task, TaskId, TaskState};

/// Frontend event: show this task (its id) in the list.
pub const FOCUS_TASK_EVENT: &str = "focus-task";
/// How long after the transfer starts its speed is measured.
const MEASURE: Duration = Duration::from_secs(1);
/// A download expected to finish within this long (from its start) gets no "started" notice.
const QUICK_SECS: u64 = 10;
/// Starts this close together are one notification.
const GATHER: Duration = Duration::from_millis(500);
const TASK_KEY: &str = "taskId";

/// Notification text in the user's language; the page sends it with the tray menu's.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NotificationLabels {
    pub completed: String,
    pub failed: String,
    pub started: String,
    /// `{count}` is the number of downloads.
    pub started_many: String,
    /// Every download is done; `{action}` (a tray label) happens in a minute unless cancelled.
    pub when_done: String,
}

impl Default for NotificationLabels {
    fn default() -> Self {
        Self {
            completed: "Download complete".into(),
            failed: "Download failed".into(),
            started: "Download started".into(),
            started_many: "Started {count} downloads".into(),
            when_done: "All downloads done: {action} in 60 seconds".into(),
        }
    }
}

#[derive(Default)]
pub struct Notifier {
    labels: Mutex<NotificationLabels>,
    /// Tasks whose transfer started in this run: a resume or retry is not a new start.
    started: Mutex<HashSet<TaskId>>,
    /// "Started" notices waiting to be shown together.
    gathered: Mutex<Vec<Task>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[tauri::command]
pub async fn app_set_notification_labels(labels: NotificationLabels, app: AppHandle) -> CmdResult<()> {
    *lock(&app.state::<Notifier>().labels) = labels;
    Ok(())
}

/// A click on one of our notifications: the window, and the task when it names one. Registered
/// before the first notification, since earlier ones report no clicks.
pub fn init(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.notification().on_action(move |performed| {
        if performed.action_id() != "tap" {
            return;
        }
        app_window::show(&handle);
        let task = performed.notification().and_then(|n| n.extra().get(TASK_KEY)).and_then(|v| v.as_str());
        if let Some(id) = task {
            let _ = handle.emit(FOCUS_TASK_EVENT, id);
        }
    });
}

/// Every download is done and `action` comes after a countdown (shown regardless of the
/// notification settings: the computer is about to change state).
pub fn when_done(app: &AppHandle, action: crate::when_done::WhenDone) {
    let name = app_window::labels(app).when_done_actions.of(action).to_string();
    let title = lock(&app.state::<Notifier>().labels).when_done.replace("{action}", &name);
    show(app, &title, "", None);
}

/// The download finished: completed, or failed for good.
pub async fn finished(app: &AppHandle, task: &Task) {
    let labels = lock(&app.state::<Notifier>().labels).clone();
    let (title, body) = match task.state {
        TaskState::Completed => (labels.completed, task.name.clone()),
        TaskState::Failed => (
            labels.failed,
            format!("{}: {}", task.name, task.error.as_ref().map(ToString::to_string).unwrap_or_default()),
        ),
        _ => return,
    };
    if allowed(app, false).await {
        show(app, &title, &body, Some(task.id));
    }
}

/// A task changed: when its transfer starts for the first time, look at it a second later.
pub fn upserted(app: &AppHandle, task: &Task) {
    if !matches!(task.phase, Some(Phase::Transferring)) || !lock(&app.state::<Notifier>().started).insert(task.id) {
        return;
    }
    // Continuing a partial download or retrying: the user already heard about it.
    if task.downloaded > 0 || task.retry_count > 0 {
        return;
    }
    let (app, id) = (app.clone(), task.id);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(MEASURE).await;
        let Ok(tasks) = app.state::<Downloads>().manager.list().await else { return };
        let Some(task) = tasks.into_iter().find(|t| t.id == id) else { return };
        if task.state != TaskState::Running || !takes_a_while(task.downloaded, task.total, MEASURE) {
            return;
        }
        if !allowed(&app, true).await || window_in_front(&app) {
            return;
        }
        gather(app, task);
    });
}

/// From `done` bytes after `elapsed`: will the whole download take longer than `QUICK_SECS`?
/// An unknown size, or nothing received yet, counts as a while.
fn takes_a_while(done: u64, total: Option<u64>, elapsed: Duration) -> bool {
    let Some(total) = total else { return true };
    if done == 0 {
        return true;
    }
    let expected = elapsed.as_secs_f64() * total as f64 / done as f64;
    expected > QUICK_SECS as f64
}

fn gather(app: AppHandle, task: Task) {
    let notifier = app.state::<Notifier>();
    let mut gathered = lock(&notifier.gathered);
    gathered.push(task);
    if gathered.len() > 1 {
        return;
    }
    drop(gathered);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(GATHER).await;
        let notifier = app.state::<Notifier>();
        let tasks = std::mem::take(&mut *lock(&notifier.gathered));
        let labels = lock(&notifier.labels).clone();
        match tasks.as_slice() {
            [] => {}
            [task] => show(&app, &labels.started, &task.name, Some(task.id)),
            many => show(&app, &labels.started_many.replace("{count}", &many.len().to_string()), "", None),
        }
    });
}

async fn allowed(app: &AppHandle, start: bool) -> bool {
    let Some(settings) = app.try_state::<SettingsState>() else { return false };
    let s = settings.settings.lock().await;
    s.enable_notifications && (!start || s.notify_start)
}

/// The user is looking at the list already.
fn window_in_front(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_WINDOW)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

fn show(app: &AppHandle, title: &str, body: &str, task: Option<TaskId>) {
    let mut builder = app.notification().builder().title(title);
    if !body.is_empty() {
        builder = builder.body(body);
    }
    if let Some(id) = task {
        builder = builder.extra(TASK_KEY, id.to_string());
    }
    // The title only: the body names the user's file.
    match builder.show() {
        Ok(()) => log::info!("notification: {title}"),
        Err(e) => log::warn!("failed to show notification: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_downloads_get_no_start_notice() {
        let second = Duration::from_secs(1);
        // 1 MB of 5 MB in a second: done in 5 s.
        assert!(!takes_a_while(1_000_000, Some(5_000_000), second));
        // Exactly ten seconds is still quick.
        assert!(!takes_a_while(1_000_000, Some(10_000_000), second));
        assert!(takes_a_while(1_000_000, Some(10_000_001), second));
    }

    #[test]
    fn unknown_size_or_no_bytes_yet_takes_a_while() {
        assert!(takes_a_while(1_000_000, None, Duration::from_secs(1)));
        assert!(takes_a_while(0, Some(5), Duration::from_secs(1)));
    }

    #[test]
    fn labels_deserialize_from_camel_case() {
        let labels: NotificationLabels =
            serde_json::from_str(r#"{"completed":"a","failed":"b","started":"c","startedMany":"d {count}","whenDone":"e {action}"}"#).unwrap();
        assert_eq!(labels.started_many, "d {count}");
    }
}
