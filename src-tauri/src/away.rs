//! Whether the user is away from the computer: no keyboard or mouse input for `away_minutes`.
//! The download engine then uses the away speed limits (`DownloadManager::set_away`).

use crate::commands::error::CmdResult;
use crate::commands::settings::SettingsState;
use crate::downloads::Downloads;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

/// Frontend event: `AwayStatus` changed.
pub const AWAY_EVENT: &str = "away-changed";
/// Input is a time condition: look this often.
const POLL: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Away(AtomicBool);

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AwayStatus {
    /// This system tells how long the user has been idle.
    pub supported: bool,
    pub away: bool,
}

fn status(app: &AppHandle) -> AwayStatus {
    AwayStatus { supported: idle::seconds().is_some(), away: app.state::<Away>().0.load(Ordering::SeqCst) }
}

pub fn start(app: AppHandle) {
    if idle::seconds().is_none() {
        log::info!("idle time is not available here: no away mode");
        return;
    }
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(POLL).await;
            let minutes = app.state::<SettingsState>().settings.lock().await.away_minutes.max(1);
            let away = idle::seconds().is_some_and(|idle| idle >= u64::from(minutes) * 60);
            if app.state::<Away>().0.swap(away, Ordering::SeqCst) != away {
                log::info!("user {}", if away { "away" } else { "back" });
                app.state::<Downloads>().manager.set_away(away);
                let _ = app.emit(AWAY_EVENT, status(&app));
            }
        }
    });
}

#[tauri::command]
pub async fn app_away_status(app: AppHandle) -> CmdResult<AwayStatus> {
    Ok(status(&app))
}

#[cfg(windows)]
mod idle {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    /// Seconds since the last keyboard or mouse input.
    pub fn seconds() -> Option<u64> {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: `info` is a valid LASTINPUTINFO with its size set.
        if unsafe { GetLastInputInfo(&mut info) } == 0 {
            return None;
        }
        // Both tick counts wrap every 49.7 days; the difference does not care.
        let idle_ms = unsafe { GetTickCount() }.wrapping_sub(info.dwTime);
        Some(u64::from(idle_ms) / 1000)
    }
}

#[cfg(target_os = "macos")]
mod idle {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
    }
    /// kCGEventSourceStateCombinedSessionState
    const COMBINED_SESSION: i32 = 0;
    /// kCGAnyInputEventType
    const ANY_INPUT: u32 = !0;

    pub fn seconds() -> Option<u64> {
        // SAFETY: plain values in, a number out.
        let secs = unsafe { CGEventSourceSecondsSinceLastEventType(COMBINED_SESSION, ANY_INPUT) };
        secs.is_finite().then_some(secs.max(0.0) as u64)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod idle {
    /// X11 and Wayland differ; not supported.
    pub fn seconds() -> Option<u64> {
        None
    }
}
