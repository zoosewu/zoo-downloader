//! The settings file the user exports to move or back up the app's setup: every option, plus
//! the proxy list and the marketplaces added. Left out: what belongs to this computer (update
//! checks, the network adapter, marketplaces in local folders) and site accounts, which live in
//! the system keyring and never leave it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use crate::models::settings::AppSettings;

pub const FORMAT: &str = "zoo-downloader-settings";
const VERSION: u32 = 1;

/// Settings that stay on this computer: an import keeps the current values.
const LOCAL: [&str; 4] = ["updateLastCheck", "updateLatest", "updateSkipped", "networkAdapter"];

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsFile {
    format: String,
    version: u32,
    settings: Map<String, Value>,
    /// One proxy per line, as the proxy import reads them (with their passwords).
    #[serde(default)]
    pub proxies: Vec<String>,
    /// Where the marketplaces were added from (`owner/repo`, URLs).
    #[serde(default)]
    pub module_sources: Vec<String>,
}

/// What an import changes, shown before it does.
#[derive(Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    /// Options whose value changes (setting names), apart from the lists below.
    pub options: Vec<String>,
    /// The categories are replaced by this many (`None`: they stay the same).
    pub categories: Option<u32>,
    pub site_settings: Option<u32>,
    /// Proxies added (those already in the list are skipped).
    pub proxies: u32,
    /// Marketplaces added.
    pub module_sources: Vec<String>,
}

/// The result of an import.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub settings: AppSettings,
    /// Marketplaces that could not be added (offline, moved), with why.
    pub failed_sources: Vec<(String, String)>,
}

pub fn export(settings: &AppSettings, proxies: Vec<String>, module_sources: Vec<String>) -> SettingsFile {
    let Value::Object(mut map) = serde_json::to_value(settings).expect("settings serialize") else {
        unreachable!("settings are an object")
    };
    LOCAL.iter().for_each(|k| drop(map.remove(*k)));
    SettingsFile { format: FORMAT.into(), version: VERSION, settings: map, proxies, module_sources }
}

/// A settings file; also the plain settings object earlier versions exported.
pub fn parse(text: &str) -> Result<SettingsFile, String> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("not a settings file: {e}"))?;
    match value.get("format") {
        Some(_) => {
            let file: SettingsFile = serde_json::from_value(value).map_err(|e| format!("not a settings file: {e}"))?;
            if file.format != FORMAT {
                return Err(format!("not a settings file (format {:?})", file.format));
            }
            Ok(file)
        }
        None => match value {
            Value::Object(settings) if settings.contains_key("defaultDownloadDir") => {
                Ok(SettingsFile { format: FORMAT.into(), version: 0, settings, proxies: Vec::new(), module_sources: Vec::new() })
            }
            _ => Err("not a settings file".into()),
        },
    }
}

/// `current` with the file's settings over it. Options the file does not have (written by an
/// older version) keep their current values.
pub fn merge(current: &AppSettings, file: &SettingsFile) -> Result<AppSettings, String> {
    let Value::Object(mut map) = serde_json::to_value(current).expect("settings serialize") else {
        unreachable!("settings are an object")
    };
    for (k, v) in &file.settings {
        if map.contains_key(k) && !LOCAL.contains(&k.as_str()) {
            map.insert(k.clone(), v.clone());
        }
    }
    serde_json::from_value(Value::Object(map)).map_err(|e| format!("the settings file has a bad value: {e}"))
}

/// The options that differ between `current` and `next`, the lists counted on their own.
pub fn preview(current: &AppSettings, next: &AppSettings) -> ImportPreview {
    let (Value::Object(a), Value::Object(b)) = (serde_json::to_value(current).unwrap(), serde_json::to_value(next).unwrap()) else {
        unreachable!("settings are objects")
    };
    let options = b
        .iter()
        .filter(|(k, v)| !matches!(k.as_str(), "categories" | "siteSettings") && a.get(*k) != Some(*v))
        .map(|(k, _)| k.clone())
        .collect();
    ImportPreview {
        options,
        categories: (current.categories != next.categories).then_some(next.categories.len() as u32),
        site_settings: (current.site_settings != next.site_settings).then_some(next.site_settings.len() as u32),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computers_settings_stay_out_of_the_file_and_are_kept_on_import() {
        let here = AppSettings {
            thread_count: 4,
            network_adapter: "Ethernet".into(),
            update_last_check: Some("2026-12-01T00:00:00Z".into()),
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&export(&here, vec!["socks5://u:p@h:1080".into()], vec!["me/market".into()])).unwrap();
        assert!(json.contains(r#""format":"zoo-downloader-settings""#));
        assert!(!json.contains("Ethernet") && !json.contains("updateLastCheck"));

        let there = AppSettings { network_adapter: "Wi-Fi".into(), ..AppSettings::default() };
        let file = parse(&json).unwrap();
        let merged = merge(&there, &file).unwrap();
        assert_eq!(merged.thread_count, 4);
        assert_eq!(merged.network_adapter, "Wi-Fi");
        assert_eq!((file.proxies.len(), file.module_sources.len()), (1, 1));
    }

    #[test]
    fn the_preview_names_what_changes() {
        let current = AppSettings::default();
        let mut next = current.clone();
        next.thread_count = 2;
        next.categories = vec![serde_json::from_value(serde_json::json!({ "id": "a", "name": "A", "match": "any", "rules": [] })).unwrap()];
        let p = preview(&current, &next);
        assert_eq!(p.options, ["threadCount"]);
        assert_eq!((p.categories, p.site_settings), (Some(1), None));
        assert_eq!(serde_json::to_value(&p).unwrap()["siteSettings"], Value::Null);
    }

    #[test]
    fn older_files_still_import() {
        // Earlier versions exported the settings object itself, and had fewer options.
        let mut old = serde_json::to_value(AppSettings { thread_count: 3, ..AppSettings::default() }).unwrap();
        old.as_object_mut().unwrap().remove("deleteToTrash");
        let file = parse(&old.to_string()).unwrap();
        let current = AppSettings { delete_to_trash: false, ..AppSettings::default() };
        let merged = merge(&current, &file).unwrap();
        assert_eq!((merged.thread_count, merged.delete_to_trash), (3, false));
    }

    #[test]
    fn other_files_are_refused() {
        assert!(parse(r#"{"format":"zoo-downloader-downloads","version":1,"downloads":[]}"#).is_err());
        assert!(parse(r#"{"hello":1}"#).is_err());
        assert!(parse("not json").is_err());
        let bad = format!(r#"{{"format":"{FORMAT}","version":1,"settings":{{"threadCount":"many"}}}}"#);
        assert!(merge(&AppSettings::default(), &parse(&bad).unwrap()).is_err());
    }
}
