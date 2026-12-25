//! Settings commands. Every change is saved atomically and applied to the engine at once.

use crate::commands::error::{CmdResult, CommandError};
use crate::downloads::Downloads;
use crate::models::settings::AppSettings;
use crate::settings_file::{self, ImportPreview, Imported, SettingsFile};
use crate::site_modules::{SiteModules, MODULES_EVENT};
use crate::storage::paths::get_config_file;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;
use zoo_core::store::JsonStore;

/// Sent with the new settings after every change, for the windows that did not make it.
const SETTINGS_EVENT: &str = "settings-changed";

pub struct SettingsState {
    pub settings: Arc<Mutex<AppSettings>>,
}

fn store() -> JsonStore<AppSettings> {
    JsonStore::new(get_config_file())
}

/// Saved settings, or defaults (written out) if there are none or they cannot be read.
pub fn load_settings_from_file() -> AppSettings {
    match store().load() {
        Ok(Some(settings)) => return settings,
        Ok(None) => {}
        Err(e) => log::error!("cannot read settings, using defaults: {e}"),
    }
    let defaults = AppSettings::default();
    if let Err(e) = store().save(&defaults) {
        log::warn!("cannot save default settings: {e}");
    }
    defaults
}

/// Save, remember and apply `new`.
async fn replace(new: AppSettings, state: &SettingsState, downloads: &Downloads, app: &AppHandle) -> CmdResult<AppSettings> {
    zoo_core::Classifier::new(&new.categories)?;
    zoo_core::SiteSettings::new(&new.site_settings)?;
    store().save(&new)?;
    *state.settings.lock().await = new.clone();
    downloads.apply(&new);
    crate::app_window::apply(app, &new, false);
    let _ = app.emit(SETTINGS_EVENT, &new);
    Ok(new)
}

#[tauri::command]
pub async fn settings_get(state: State<'_, SettingsState>) -> CmdResult<AppSettings> {
    Ok(state.settings.lock().await.clone())
}

#[tauri::command]
pub async fn settings_update(
    settings: AppSettings,
    state: State<'_, SettingsState>,
    downloads: State<'_, Downloads>,
    app: AppHandle,
) -> CmdResult<AppSettings> {
    replace(settings, &state, &downloads, &app).await
}

/// Save the settings file (`settings_file`) to `path`.
#[tauri::command]
pub async fn settings_export(
    path: String,
    state: State<'_, SettingsState>,
    downloads: State<'_, Downloads>,
    modules: State<'_, SiteModules>,
) -> CmdResult<()> {
    // Local folders are paths on this computer; the official marketplace comes with the app.
    let sources = modules
        .market
        .sources()
        .into_iter()
        .filter(|s| s.trust == zoo_marketplace::Trust::Community && !Path::new(&s.location).is_absolute())
        .map(|s| s.location)
        .collect();
    let file = settings_file::export(&*state.settings.lock().await, downloads.pool.export(), sources);
    JsonStore::new(&path).save(&file)?;
    Ok(())
}

/// The file at `path` and the settings it makes.
async fn read_import(path: &str, state: &SettingsState) -> CmdResult<(SettingsFile, AppSettings, AppSettings)> {
    let text = std::fs::read_to_string(path).map_err(|e| CommandError::new("io", format!("cannot read {path}: {e}")))?;
    let file = settings_file::parse(&text).map_err(CommandError::invalid)?;
    let current = state.settings.lock().await.clone();
    let next = settings_file::merge(&current, &file).map_err(CommandError::invalid)?;
    zoo_core::Classifier::new(&next.categories)?;
    zoo_core::SiteSettings::new(&next.site_settings)?;
    Ok((file, current, next))
}

fn new_sources<'a>(file: &'a SettingsFile, modules: &SiteModules) -> Vec<&'a String> {
    let mut seen: Vec<&String> = Vec::new();
    for s in &file.module_sources {
        if modules.market.find_source(s).is_none() && !seen.contains(&s) {
            seen.push(s);
        }
    }
    seen
}

/// What importing `path` would change; nothing is changed yet.
#[tauri::command]
pub async fn settings_import_preview(
    path: String,
    state: State<'_, SettingsState>,
    downloads: State<'_, Downloads>,
    modules: State<'_, SiteModules>,
) -> CmdResult<ImportPreview> {
    let (file, current, next) = read_import(&path, &state).await?;
    Ok(ImportPreview {
        proxies: downloads.pool.count_new(&file.proxies) as u32,
        module_sources: new_sources(&file, &modules).into_iter().cloned().collect(),
        ..settings_file::preview(&current, &next)
    })
}

/// Import `path`: its settings replace the current ones (except this computer's own), its
/// proxies and marketplaces are added to those there are.
#[tauri::command]
pub async fn settings_import(
    path: String,
    state: State<'_, SettingsState>,
    downloads: State<'_, Downloads>,
    modules: State<'_, SiteModules>,
    app: AppHandle,
) -> CmdResult<Imported> {
    let (file, _, next) = read_import(&path, &state).await?;
    let settings = replace(next, &state, &downloads, &app).await?;
    if !file.proxies.is_empty() {
        downloads.pool.import(&file.proxies.join("\n"));
    }
    let mut failed_sources = Vec::new();
    let sources: Vec<String> = new_sources(&file, &modules).into_iter().cloned().collect();
    for source in &sources {
        if let Err(e) = modules.market.add_source(source).await {
            log::warn!("settings import: cannot add the marketplace {source}: {e}");
            failed_sources.push((source.clone(), e.to_string()));
        }
    }
    if !sources.is_empty() {
        modules.sync();
        let _ = app.emit(MODULES_EVENT, ());
    }
    Ok(Imported { settings, failed_sources })
}

#[tauri::command]
pub async fn settings_reset(state: State<'_, SettingsState>, downloads: State<'_, Downloads>, app: AppHandle) -> CmdResult<AppSettings> {
    let reset = state.settings.lock().await.reset();
    replace(reset, &state, &downloads, &app).await
}
