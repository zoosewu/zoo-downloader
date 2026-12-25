// AppSettings model - application settings

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    // General settings
    /// A language code ("zh-TW", "en", "ja", or one of the user's files); "" follows the system.
    pub language: String,
    pub theme: Theme,
    /// Size of the interface in percent (80 to 200).
    #[serde(default = "default_ui_zoom")]
    pub ui_zoom: u32,

    // Download settings
    pub default_download_dir: PathBuf,
    pub max_concurrent_downloads: Option<usize>, // None = unlimited
    pub thread_count: usize,                     // connections per download, default 8
    pub speed_limit_mode: SpeedLimitMode,
    pub speed_limit_kbps: Option<u64>,
    /// The overall limit while the user is away from the computer.
    #[serde(default)]
    pub away_mode: AwayMode,
    /// For `AwayMode::Fixed`.
    #[serde(default)]
    pub away_limit_kbps: Option<u64>,
    /// Minutes without keyboard or mouse input that count as away.
    #[serde(default = "default_away_minutes")]
    pub away_minutes: u32,

    // Proxy settings
    pub enable_proxy: bool,
    /// When every proxy is unusable, connect directly instead of failing.
    #[serde(default = "default_true")]
    pub proxy_fallback_direct: bool,
    /// The network adapter (by name) downloads leave from; empty: the system's choice.
    #[serde(default)]
    pub network_adapter: String,
    pub proxy_verification_interval_hours: u64, // default 24

    // UI settings
    pub enable_clipboard_monitoring: bool,
    /// Deleted download files go to the recycle bin (else they are deleted for good).
    #[serde(default = "default_true")]
    pub delete_to_trash: bool,
    /// Downloads the browser extension sends start at once, unless their module says otherwise
    /// (each module has its own switch). Off: they wait in the add window.
    #[serde(default)]
    pub auto_start_browser: bool,
    /// The same for links copied to the clipboard (while it is watched).
    #[serde(default)]
    pub auto_start_copied: bool,
    pub enable_notifications: bool,
    /// Also when a download starts and will take a while (needs `enable_notifications`).
    #[serde(default)]
    pub notify_start: bool,
    /// A tray icon; closing the window then hides it there instead of quitting.
    pub enable_system_tray: bool,
    /// Start when the user logs in (the OS login item follows this).
    #[serde(default)]
    pub launch_at_startup: bool,
    /// Started at login: stay hidden in the tray (needs the tray icon).
    #[serde(default = "default_true")]
    pub start_in_tray: bool,

    // Advanced settings
    pub auto_retry_enabled: bool,
    pub max_retry_count: u32,
    pub retry_interval_secs: u64,
    /// User-Agent for downloads that do not set their own; `None` uses zoo-downloader's.
    #[serde(default)]
    pub user_agent: Option<String>,

    // Site modules
    /// Look for module updates when the app starts (never installs them).
    #[serde(default = "default_true")]
    pub check_module_updates: bool,
    /// Look for a new version of the app a minute after start and once a day; installing asks first.
    #[serde(default = "default_true")]
    pub check_app_updates: bool,
    /// When the app last read the latest release (RFC 3339); a check within a day is reused.
    #[serde(default)]
    pub update_last_check: Option<String>,
    /// The latest version that check found.
    #[serde(default)]
    pub update_latest: Option<String>,
    /// `major.minor` the user skipped: those versions are not offered on the main screen.
    #[serde(default)]
    pub update_skipped: Option<String>,

    // Categories
    /// The user's categories, in sidebar order; their rules tag new downloads.
    #[serde(default)]
    pub categories: Vec<zoo_core::Category>,
    /// How downloads from particular sites are made; the first that matches applies.
    #[serde(default)]
    pub site_settings: Vec<zoo_core::SiteSetting>,
}

fn default_true() -> bool {
    true
}

fn default_ui_zoom() -> u32 {
    100
}

fn default_away_minutes() -> u32 {
    1
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum AwayMode {
    /// The overall limit stays as it is.
    #[default]
    Same,
    Unlimited,
    Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    Light,
    Dark,
    /// Whatever the system uses, following its changes.
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SpeedLimitMode {
    Unlimited,
    Fixed,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: String::new(),
            theme: Theme::System,
            ui_zoom: default_ui_zoom(),
            default_download_dir: dirs::download_dir().unwrap_or_else(|| PathBuf::from(".")),
            max_concurrent_downloads: None,
            thread_count: 8,
            speed_limit_mode: SpeedLimitMode::Unlimited,
            speed_limit_kbps: None,
            away_mode: AwayMode::Same,
            away_limit_kbps: None,
            away_minutes: default_away_minutes(),
            enable_proxy: false,
            proxy_fallback_direct: true,
            network_adapter: String::new(),
            proxy_verification_interval_hours: 24,
            enable_clipboard_monitoring: true,
            delete_to_trash: true,
            auto_start_browser: true,
            auto_start_copied: true,
            enable_notifications: true,
            notify_start: true,
            enable_system_tray: true,
            launch_at_startup: true,
            start_in_tray: true,
            auto_retry_enabled: true,
            max_retry_count: 3,
            retry_interval_secs: 5,
            user_agent: None,
            check_module_updates: true,
            check_app_updates: true,
            update_last_check: None,
            update_latest: None,
            update_skipped: None,
            categories: Vec::new(),
            site_settings: Vec::new(),
        }
    }
}

impl AppSettings {
    /// Default options; the user's lists (categories, site settings) and the update checks stay.
    pub fn reset(&self) -> Self {
        Self {
            categories: self.categories.clone(),
            site_settings: self.site_settings.clone(),
            update_last_check: self.update_last_check.clone(),
            update_latest: self.update_latest.clone(),
            update_skipped: self.update_skipped.clone(),
            ..Self::default()
        }
    }

    /// `ui_zoom` as a factor, within what the interface is made for.
    pub fn zoom_factor(&self) -> f64 {
        f64::from(self.ui_zoom.clamp(80, 200)) / 100.0
    }

    /// The download engine's slice of the settings.
    pub fn engine_config(&self) -> zoo_core::Config {
        zoo_core::Config {
            max_concurrent: self.max_concurrent_downloads.filter(|&n| n > 0),
            connections_per_task: self.thread_count.max(1),
            // How a download splits across its connections is the engine's call.
            min_split: zoo_core::Config::default().min_split,
            speed_limit: match self.speed_limit_mode {
                SpeedLimitMode::Fixed => self.speed_limit_kbps.filter(|&k| k > 0).map(|k| k * 1024),
                SpeedLimitMode::Unlimited => None,
            },
            away_limit: match (self.away_mode, self.away_limit_kbps.filter(|&k| k > 0)) {
                (AwayMode::Same, _) | (AwayMode::Fixed, None) => zoo_core::AwayLimit::Same,
                (AwayMode::Unlimited, _) => zoo_core::AwayLimit::Unlimited,
                (AwayMode::Fixed, Some(kbps)) => zoo_core::AwayLimit::Limit(kbps * 1024),
            },
            auto_retry: zoo_core::AutoRetry {
                enabled: self.auto_retry_enabled,
                max_attempts: self.max_retry_count,
                interval: std::time::Duration::from_secs(self.retry_interval_secs.max(1)),
            },
            transfer_retry: Default::default(),
            user_agent: self.user_agent.clone().filter(|ua| !ua.trim().is_empty()),
            categories: self.classifier(),
            sites: zoo_core::SiteSettings::new(&self.site_settings).unwrap_or_else(|e| {
                // Saved ones were checked; a hand-edited file may not be.
                log::warn!("site settings: {e}");
                Default::default()
            }),
        }
    }

    /// Saved settings were checked (`settings_update`); a hand-edited file may not be, so a
    /// broken category is left out instead of failing the rest.
    fn classifier(&self) -> zoo_core::Classifier {
        zoo_core::Classifier::new(&self.categories).unwrap_or_else(|e| {
            log::warn!("categories: {e}");
            let mut usable: Vec<zoo_core::Category> = Vec::new();
            for c in &self.categories {
                let mut with = usable.clone();
                with.push(c.clone());
                if zoo_core::Classifier::new(&with).is_ok() {
                    usable = with;
                }
            }
            zoo_core::Classifier::new(&usable).unwrap_or_default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_files_without_new_fields_still_load() {
        let mut json = serde_json::to_value(AppSettings::default()).unwrap();
        json.as_object_mut().unwrap().remove("proxyFallbackDirect");
        let loaded: AppSettings = serde_json::from_value(json).unwrap();
        assert!(loaded.proxy_fallback_direct);
    }

    #[test]
    fn the_zoom_stays_in_range() {
        let zoom = |ui_zoom| AppSettings { ui_zoom, ..AppSettings::default() }.zoom_factor();
        assert_eq!([zoom(100), zoom(125), zoom(10), zoom(900)], [1.0, 1.25, 0.8, 2.0]);
    }

    #[test]
    fn reset_keeps_the_users_lists() {
        let category: zoo_core::Category =
            serde_json::from_value(serde_json::json!({ "id": "a", "name": "A", "match": "any", "rules": [] })).unwrap();
        let s = AppSettings { thread_count: 2, categories: vec![category], ..AppSettings::default() };
        let reset = s.reset();
        assert_eq!(reset.thread_count, AppSettings::default().thread_count);
        assert_eq!(reset.categories, s.categories);
    }

    #[test]
    fn engine_config_maps_every_engine_field() {
        let s = AppSettings {
            max_concurrent_downloads: Some(2),
            thread_count: 4,
            speed_limit_mode: SpeedLimitMode::Fixed,
            speed_limit_kbps: Some(100),
            auto_retry_enabled: false,
            max_retry_count: 7,
            retry_interval_secs: 9,
            ..AppSettings::default()
        };
        let c = s.engine_config();
        assert_eq!(c.max_concurrent, Some(2));
        assert_eq!(c.connections_per_task, 4);
        assert_eq!(c.speed_limit, Some(100 * 1024));
        assert!(!c.auto_retry.enabled);
        assert_eq!(c.auto_retry.max_attempts, 7);
        assert_eq!(c.auto_retry.interval.as_secs(), 9);

        assert_eq!(c.away_limit, zoo_core::AwayLimit::Same);
        let away = AppSettings { away_mode: AwayMode::Fixed, away_limit_kbps: Some(500), ..s.clone() }.engine_config();
        assert_eq!(away.away_limit, zoo_core::AwayLimit::Limit(500 * 1024));

        let unlimited = AppSettings { speed_limit_mode: SpeedLimitMode::Unlimited, ..s }.engine_config();
        assert_eq!(unlimited.speed_limit, None);
        assert_eq!(AppSettings::default().engine_config().max_concurrent, None, "default is unlimited (FR-013)");
    }
}
