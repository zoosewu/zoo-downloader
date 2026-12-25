//! The mini window: a small one that stays on top and shows the overall speed and how many
//! downloads run. Opened and closed from the tray menu or the footer; it comes back where the
//! user left it.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};
use zoo_core::store::JsonStore;

use crate::app_window;
use crate::commands::error::{CmdResult, CommandError};
use crate::commands::settings::SettingsState;
use crate::storage::paths::get_app_data_dir;

pub const MINI_WINDOW: &str = "mini";
/// The app commands its page may call (see `lib.rs`): it only reads.
pub const COMMANDS: [&str; 6] = ["app_ready", "app_show", "downloads_list", "locales_list", "mini_window_toggle", "settings_get"];

/// Logical size at 100 % zoom.
const SIZE: (f64, f64) = (240.0, 40.0);
/// From the corner of the screen, the first time.
const MARGIN: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Place {
    x: i32,
    y: i32,
}

/// Where the window was last (physical pixels).
#[derive(Default)]
pub struct LastPlace(Mutex<Option<Place>>);

fn store() -> JsonStore<Place> {
    JsonStore::new(PathBuf::from(get_app_data_dir()).join("mini-window.json"))
}

pub fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(MINI_WINDOW).is_some()
}

pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MINI_WINDOW) {
        let _ = window.destroy();
    }
}

/// The window's size and its page's zoom follow the interface zoom.
pub fn set_zoom(app: &AppHandle, zoom: f64) {
    if let Some(window) = app.get_webview_window(MINI_WINDOW) {
        let _ = window.set_size(LogicalSize::new(SIZE.0 * zoom, SIZE.1 * zoom));
        let _ = window.set_zoom(zoom);
    }
}

async fn open(app: &AppHandle) -> CmdResult<()> {
    let zoom = app.state::<SettingsState>().settings.lock().await.zoom_factor();
    let failed = |e: tauri::Error| CommandError::new("window", format!("cannot open the mini window: {e}"));
    let window = WebviewWindowBuilder::new(app, MINI_WINDOW, WebviewUrl::default())
        .title("Zoo Downloader")
        .inner_size(SIZE.0 * zoom, SIZE.1 * zoom)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(failed)?;
    let _ = window.set_zoom(zoom);
    if let Some(place) = place(app, &window) {
        let _ = window.set_position(place);
    }
    window.show().map_err(failed)?;
    app_window::refresh_tray(app);
    Ok(())
}

/// Where it was, if that is still on a screen; else the bottom right corner.
fn place(app: &AppHandle, window: &tauri::WebviewWindow) -> Option<PhysicalPosition<i32>> {
    let last = app.state::<LastPlace>();
    let saved = last.0.lock().unwrap().or_else(|| store().load().ok().flatten());
    let size = window.outer_size().ok()?;
    let areas: Vec<_> = window.available_monitors().ok()?.iter().map(|m| (m.work_area().position, m.work_area().size)).collect();
    if let Some(p) = saved.filter(|p| areas.iter().any(|&(at, area)| holds(at, area, *p, size))) {
        return Some(PhysicalPosition::new(p.x, p.y));
    }
    let monitor = window.primary_monitor().ok().flatten()?;
    let (at, area) = (monitor.work_area().position, monitor.work_area().size);
    let margin = (MARGIN * monitor.scale_factor()) as i32;
    Some(PhysicalPosition::new(
        at.x + area.width as i32 - size.width as i32 - margin,
        at.y + area.height as i32 - size.height as i32 - margin,
    ))
}

/// Whether the middle of a window of `size` at `place` is on this screen.
fn holds(at: PhysicalPosition<i32>, area: PhysicalSize<u32>, place: Place, size: PhysicalSize<u32>) -> bool {
    let (x, y) = (place.x + size.width as i32 / 2, place.y + size.height as i32 / 2);
    (at.x..at.x + area.width as i32).contains(&x) && (at.y..at.y + area.height as i32).contains(&y)
}

pub fn moved(app: &AppHandle, to: PhysicalPosition<i32>) {
    *app.state::<LastPlace>().0.lock().unwrap() = Some(Place { x: to.x, y: to.y });
}

/// Keep the place for the next run.
pub fn save_place(app: &AppHandle) {
    let place = *app.state::<LastPlace>().0.lock().unwrap();
    if let Some(place) = place {
        if let Err(e) = store().save(&place) {
            log::warn!("cannot save the mini window's place: {e}");
        }
    }
}

/// Open it, or close it if it is open.
pub async fn toggle(app: &AppHandle) -> CmdResult<()> {
    if is_open(app) {
        close(app);
        Ok(())
    } else {
        open(app).await
    }
}

#[tauri::command]
pub async fn mini_window_toggle(app: AppHandle) -> CmdResult<()> {
    toggle(&app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_counts_only_while_its_screen_is_there() {
        let (at, area, size) = (PhysicalPosition::new(1920, 0), PhysicalSize::new(1920, 1040), PhysicalSize::new(240, 40));
        assert!(holds(at, area, Place { x: 2000, y: 100 }, size));
        // Half off the edge still shows its middle.
        assert!(holds(at, area, Place { x: 1810, y: 100 }, size));
        assert!(!holds(at, area, Place { x: 100, y: 100 }, size));
        assert!(!holds(at, area, Place { x: 2000, y: 1030 }, size));
    }
}
