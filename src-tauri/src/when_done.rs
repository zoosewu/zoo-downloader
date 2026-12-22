//! What to do once every download is done: sleep, hibernate, shut down or quit.
//!
//! The choice is for this run only (never saved) and goes back to "nothing" once it fires. It
//! fires when the downloads go from busy to idle, after a countdown the user can cancel; work
//! that starts during the countdown cancels it and keeps the choice.

use crate::app_window;
use crate::commands::error::{CmdResult, CommandError};
use crate::downloads::Downloads;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;
use zoo_core::{Event, Task, TaskId, TaskState};

/// Frontend event: `WhenDoneStatus` changed.
pub const WHEN_DONE_EVENT: &str = "when-done-changed";
const COUNTDOWN: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WhenDone {
    Nothing,
    Sleep,
    Hibernate,
    Shutdown,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WhenDoneStatus {
    pub action: WhenDone,
    /// What this computer can do, in menu order.
    pub available: Vec<WhenDone>,
    /// Counting down to `action` (which `action` above no longer holds).
    pub countdown: Option<Countdown>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Countdown {
    pub action: WhenDone,
    /// Milliseconds since the Unix epoch.
    pub deadline: u64,
}

#[derive(Default)]
pub struct State(Mutex<Inner>);

struct Inner {
    action: WhenDone,
    /// Some download was busy since `action` was chosen: going idle now fires it.
    armed: bool,
    busy: HashSet<TaskId>,
    countdown: Option<Countdown>,
    /// Tells a countdown's timer whether it is still the current one.
    generation: u64,
}

impl Default for Inner {
    fn default() -> Self {
        Self { action: WhenDone::Nothing, armed: false, busy: HashSet::new(), countdown: None, generation: 0 }
    }
}

fn lock(app: &AppHandle) -> std::sync::MutexGuard<'_, Inner> {
    app.state::<State>().inner().0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Still has work ahead: running, waiting for a slot or a time, or failed with a retry coming.
fn busy(task: &Task) -> bool {
    match task.state {
        TaskState::Running | TaskState::Queued | TaskState::Scheduled => true,
        TaskState::Failed => task.next_retry_at.is_some(),
        _ => false,
    }
}

/// What a change of the downloads means.
#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    /// Every download is done: count down to this.
    Start(WhenDone),
    /// Work came back during the countdown.
    Cancelled,
}

impl Inner {
    fn status(&self) -> WhenDoneStatus {
        WhenDoneStatus { action: self.action, available: available(), countdown: self.countdown.clone() }
    }

    fn set(&mut self, action: WhenDone) {
        self.stop_countdown();
        self.action = action;
        self.armed = action != WhenDone::Nothing && !self.busy.is_empty();
    }

    fn stop_countdown(&mut self) -> Option<Countdown> {
        self.generation += 1;
        self.countdown.take()
    }

    fn track(&mut self, task: &Task) -> Step {
        if busy(task) {
            self.busy.insert(task.id);
        } else {
            self.busy.remove(&task.id);
        }
        self.step()
    }

    fn forget(&mut self, id: TaskId) -> Step {
        self.busy.remove(&id);
        self.step()
    }

    fn step(&mut self) -> Step {
        if !self.busy.is_empty() {
            if let Some(countdown) = self.stop_countdown() {
                self.action = countdown.action;
                self.armed = true;
                return Step::Cancelled;
            }
            self.armed |= self.action != WhenDone::Nothing;
            return Step::Nothing;
        }
        if !self.armed || self.action == WhenDone::Nothing || self.countdown.is_some() {
            return Step::Nothing;
        }
        let action = std::mem::replace(&mut self.action, WhenDone::Nothing);
        self.armed = false;
        self.generation += 1;
        self.countdown = Some(Countdown { action, deadline: now_ms() + COUNTDOWN.as_millis() as u64 });
        Step::Start(action)
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Learn which downloads are busy now; afterwards `on_event` keeps track.
pub async fn init(app: &AppHandle) {
    let Ok(tasks) = app.state::<Downloads>().manager.list().await else { return };
    let mut inner = lock(app);
    inner.busy = tasks.iter().filter(|t| busy(t)).map(|t| t.id).collect();
}

pub fn on_event(app: &AppHandle, event: &Event) {
    let step = {
        let mut inner = lock(app);
        match event {
            Event::Upserted(task) => inner.track(task),
            Event::Removed(id) => inner.forget(*id),
            _ => return,
        }
    };
    match step {
        Step::Nothing => {}
        Step::Cancelled => changed(app),
        Step::Start(action) => {
            changed(app);
            start_countdown(app, action);
        }
    }
}

fn start_countdown(app: &AppHandle, action: WhenDone) {
    app_window::show(app);
    crate::notifications::when_done(app, action);
    let generation = lock(app).generation;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(COUNTDOWN).await;
        let due = {
            let mut inner = lock(&app);
            (inner.generation == generation).then(|| inner.stop_countdown()).flatten()
        };
        if let Some(countdown) = due {
            changed(&app);
            run(&app, countdown.action);
        }
    });
}

fn changed(app: &AppHandle) {
    let status = lock(app).status();
    app_window::refresh_tray(app);
    if let Err(e) = app.emit(WHEN_DONE_EVENT, &status) {
        log::warn!("failed to emit {WHEN_DONE_EVENT}: {e}");
    }
}

pub fn status(app: &AppHandle) -> WhenDoneStatus {
    lock(app).status()
}

pub fn set(app: &AppHandle, action: WhenDone) {
    lock(app).set(action);
    changed(app);
}

fn run(app: &AppHandle, action: WhenDone) {
    log::info!("every download is done: {action:?}");
    if action == WhenDone::Quit {
        // The exit handler stops and saves the downloads.
        app.exit(0);
        return;
    }
    // Sleeping blocks until the computer wakes up.
    std::thread::spawn(move || {
        if let Err(e) = system::run(action) {
            log::error!("cannot {action:?}: {e}");
        }
    });
}

#[tauri::command]
pub async fn when_done_status(app: AppHandle) -> CmdResult<WhenDoneStatus> {
    Ok(status(&app))
}

#[tauri::command]
pub async fn when_done_set(action: WhenDone, app: AppHandle) -> CmdResult<WhenDoneStatus> {
    if !available().contains(&action) {
        return Err(CommandError::new("invalid", format!("{action:?} is not available on this computer")));
    }
    set(&app, action);
    Ok(status(&app))
}

/// Cancel the countdown; the choice is already back to "nothing".
#[tauri::command]
pub async fn when_done_cancel(app: AppHandle) -> CmdResult<WhenDoneStatus> {
    lock(&app).stop_countdown();
    changed(&app);
    Ok(status(&app))
}

/// Do it now instead of waiting for the countdown.
#[tauri::command]
pub async fn when_done_run_now(app: AppHandle) -> CmdResult<()> {
    let countdown = lock(&app).stop_countdown();
    changed(&app);
    match countdown {
        Some(countdown) => {
            run(&app, countdown.action);
            Ok(())
        }
        None => Err(CommandError::new("invalid", "no countdown is running")),
    }
}

pub fn available() -> Vec<WhenDone> {
    let mut actions = vec![WhenDone::Nothing];
    actions.extend(system::AVAILABLE.iter().copied().filter(|&a| system::can(a)));
    actions.push(WhenDone::Quit);
    actions
}

#[cfg(windows)]
mod system {
    use super::WhenDone;
    use windows_sys::Win32::System::Power::{IsPwrHibernateAllowed, IsPwrSuspendAllowed, SetSuspendState};

    pub const AVAILABLE: &[WhenDone] = &[WhenDone::Sleep, WhenDone::Hibernate, WhenDone::Shutdown];

    pub fn can(action: WhenDone) -> bool {
        // SAFETY: no arguments; they only read the power capabilities.
        match action {
            WhenDone::Sleep => unsafe { IsPwrSuspendAllowed() },
            WhenDone::Hibernate => unsafe { IsPwrHibernateAllowed() },
            _ => true,
        }
    }

    pub fn run(action: WhenDone) -> Result<(), String> {
        match action {
            WhenDone::Sleep | WhenDone::Hibernate => {
                // SAFETY: plain flags; returns once the computer wakes up.
                if !unsafe { SetSuspendState(action == WhenDone::Hibernate, false, false) } {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                Ok(())
            }
            WhenDone::Shutdown => super::command("shutdown", &["/s", "/t", "0"]),
            WhenDone::Nothing | WhenDone::Quit => Ok(()),
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::WhenDone;

    pub const AVAILABLE: &[WhenDone] = &[WhenDone::Sleep, WhenDone::Shutdown];

    pub fn can(_: WhenDone) -> bool {
        true
    }

    pub fn run(action: WhenDone) -> Result<(), String> {
        match action {
            WhenDone::Sleep => super::command("pmset", &["sleepnow"]),
            WhenDone::Shutdown => super::command("osascript", &["-e", "tell application \"System Events\" to shut down"]),
            _ => Ok(()),
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    use super::WhenDone;

    pub const AVAILABLE: &[WhenDone] = &[WhenDone::Sleep, WhenDone::Hibernate, WhenDone::Shutdown];

    pub fn can(_: WhenDone) -> bool {
        true
    }

    pub fn run(action: WhenDone) -> Result<(), String> {
        match action {
            WhenDone::Sleep => super::command("systemctl", &["suspend"]),
            WhenDone::Hibernate => super::command("systemctl", &["hibernate"]),
            WhenDone::Shutdown => super::command("systemctl", &["poweroff"]),
            _ => Ok(()),
        }
    }
}

#[allow(dead_code)] // not every platform runs a command
fn command(program: &str, args: &[&str]) -> Result<(), String> {
    let status = std::process::Command::new(program).args(args).status().map_err(|e| format!("{program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(state: TaskState) -> Task {
        let mut t: Task = serde_json::from_value(serde_json::json!({
            "id": TaskId::new(), "url": "https://example.com/a", "name": "a", "customName": false,
            "dir": "/tmp", "headers": [], "finalPath": null, "state": "queued", "phase": null, "error": null,
            "downloaded": 0, "total": null, "speed": 0, "createdAt": "2026-01-01T00:00:00Z",
            "startedAt": null, "finishedAt": null, "scheduledAt": null, "retryCount": 0,
            "nextRetryAt": null, "rev": 0, "order": 1.0
        }))
        .unwrap();
        t.state = state;
        t
    }

    #[test]
    fn fires_once_when_busy_downloads_finish() {
        let mut inner = Inner::default();
        let mut t = task(TaskState::Running);
        assert_eq!(inner.track(&t), Step::Nothing);
        inner.set(WhenDone::Shutdown);
        t.state = TaskState::Completed;
        assert_eq!(inner.track(&t), Step::Start(WhenDone::Shutdown));
        assert_eq!(inner.action, WhenDone::Nothing, "back to nothing once it fires");
        assert!(inner.countdown.is_some());
        // Another change while counting down does not start a second countdown.
        assert_eq!(inner.track(&t), Step::Nothing);
    }

    #[test]
    fn choosing_while_idle_waits_for_work() {
        let mut inner = Inner::default();
        inner.set(WhenDone::Sleep);
        let mut t = task(TaskState::Paused);
        assert_eq!(inner.track(&t), Step::Nothing, "nothing ran yet");
        t.state = TaskState::Queued;
        assert_eq!(inner.track(&t), Step::Nothing);
        t.state = TaskState::Completed;
        assert_eq!(inner.track(&t), Step::Start(WhenDone::Sleep));
    }

    #[test]
    fn a_retry_still_coming_is_not_done() {
        let mut inner = Inner::default();
        let mut t = task(TaskState::Running);
        inner.track(&t);
        inner.set(WhenDone::Quit);
        t.state = TaskState::Failed;
        t.next_retry_at = serde_json::from_value(serde_json::json!("2026-01-01T00:00:00Z")).unwrap();
        assert_eq!(inner.track(&t), Step::Nothing);
        t.next_retry_at = None;
        assert_eq!(inner.track(&t), Step::Start(WhenDone::Quit));
    }

    #[test]
    fn new_work_cancels_the_countdown_and_keeps_the_choice() {
        let mut inner = Inner::default();
        let a = task(TaskState::Running);
        inner.track(&a);
        inner.set(WhenDone::Hibernate);
        assert_eq!(inner.forget(a.id), Step::Start(WhenDone::Hibernate));
        let b = task(TaskState::Queued);
        assert_eq!(inner.track(&b), Step::Cancelled);
        assert_eq!(inner.action, WhenDone::Hibernate);
        assert!(inner.countdown.is_none());
    }

    #[test]
    fn choosing_nothing_disarms() {
        let mut inner = Inner::default();
        let mut t = task(TaskState::Running);
        inner.track(&t);
        inner.set(WhenDone::Shutdown);
        inner.set(WhenDone::Nothing);
        t.state = TaskState::Completed;
        assert_eq!(inner.track(&t), Step::Nothing);
    }

    #[test]
    fn wire_shape() {
        assert_eq!(serde_json::to_value(WhenDone::Hibernate).unwrap(), "hibernate");
        let status = WhenDoneStatus { action: WhenDone::Nothing, available: vec![WhenDone::Nothing], countdown: None };
        let json = serde_json::to_value(&status).unwrap();
        assert!(json.get("countdown").is_some());
        assert_eq!(available().first(), Some(&WhenDone::Nothing));
        assert_eq!(available().last(), Some(&WhenDone::Quit));
    }
}
