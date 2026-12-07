//! Links from web pages (docs/architecture/deep-links.md):
//! - `zoo-downloader://source/add?location=owner/repo` adds a module source;
//! - `zoo-downloader://module/install?source=owner/repo&id=baidu` installs a module, adding its
//!   source first.
//!
//! Any page can send them, so they only propose: the page shows what the link wants and the
//! user decides (installing goes through the usual consent). Only web sources (GitHub,
//! https://) are accepted, never a folder or git URL on this machine.
//!
//! Like the add dialog, links wait in `Pending` until the page takes them (`deep_link_take`), so
//! one that started the app is not lost while the page loads.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Url};
use tauri_plugin_deep_link::DeepLinkExt;
use ts_rs::TS;
use zoo_marketplace::SourceInfo;

use crate::site_modules::SiteModules;

/// Dev builds have their own, so links on the web still open the installed app.
pub const SCHEME: &str = if cfg!(debug_assertions) { "zoo-downloader-dev" } else { "zoo-downloader" };
/// Links are waiting: `deep_link_take`.
const EVENT: &str = "deep-link";

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DeepLink {
    /// `source` as the link wrote it: `owner/repo` or an https:// catalog URL.
    AddSource { source: String },
    Install { source: String, module: String },
}

impl DeepLink {
    pub fn source(&self) -> &str {
        match self {
            DeepLink::AddSource { source } | DeepLink::Install { source, .. } => source,
        }
    }
}

/// A link for the page, with the source when it is added already.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DeepLinkRequest {
    pub link: DeepLink,
    pub added: Option<SourceInfo>,
}

#[derive(Default)]
pub struct Pending(Mutex<Vec<DeepLink>>);

/// What a link asks for, if it is one of ours and well formed.
pub fn parse(url: &Url) -> Option<DeepLink> {
    if url.scheme() != SCHEME {
        return None;
    }
    let query = |key: &str| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.trim().to_string());
    let action = (url.host_str().unwrap_or_default(), url.path().trim_end_matches('/'));
    let link = match action {
        ("source", "/add") => DeepLink::AddSource { source: query("location")? },
        ("module", "/install") => DeepLink::Install { source: query("source")?, module: query("id").filter(|id| is_module_id(id))? },
        _ => return None,
    };
    zoo_marketplace::is_web_location(link.source()).then_some(link)
}

/// The manifest's rule for module ids.
fn is_module_id(id: &str) -> bool {
    id.len() <= 63
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Register the scheme (Windows and Linux: for this executable, as autostart does) and listen.
pub fn init(app: &AppHandle) {
    #[cfg(any(windows, target_os = "linux"))]
    if let Err(e) = app.deep_link().register_all() {
        log::warn!("cannot register {SCHEME}:// links: {e}");
    }
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        receive(app, urls);
    }
    let handle = app.clone();
    app.deep_link().on_open_url(move |event| receive(&handle, event.urls()));
}

fn receive(app: &AppHandle, urls: Vec<Url>) {
    let links: Vec<DeepLink> = urls
        .iter()
        .filter_map(|url| {
            let link = parse(url);
            if link.is_none() {
                log::warn!("ignored a {} link that is not one we know", url.scheme());
            }
            link
        })
        .collect();
    if links.is_empty() {
        return;
    }
    log::info!("{} link(s) from a web page", links.len());
    app.state::<Pending>().0.lock().unwrap().extend(links);
    crate::app_window::show(app);
    let _ = app.emit(EVENT, ());
}

/// The links waiting for the page; each is handed out once.
#[tauri::command]
pub fn deep_link_take(pending: State<'_, Pending>, modules: State<'_, SiteModules>) -> Vec<DeepLinkRequest> {
    std::mem::take(&mut *pending.0.lock().unwrap())
        .into_iter()
        .map(|link| DeepLinkRequest { added: modules.market.find_source(link.source()), link })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(s: &str) -> Option<DeepLink> {
        parse(&Url::parse(&s.replace("SCHEME", SCHEME)).unwrap())
    }

    #[test]
    fn reads_both_actions() {
        assert_eq!(
            link("SCHEME://source/add?location=zoosewu/zoo-downloader-marketplace"),
            Some(DeepLink::AddSource { source: "zoosewu/zoo-downloader-marketplace".into() })
        );
        assert_eq!(
            link("SCHEME://module/install/?source=https%3A%2F%2Fexample.com%2Fzoo-marketplace.json&id=baidu"),
            Some(DeepLink::Install { source: "https://example.com/zoo-marketplace.json".into(), module: "baidu".into() })
        );
    }

    #[test]
    fn refuses_what_a_page_must_not_ask_for() {
        for bad in [
            "SCHEME://source/add?location=C:%5Cmodules",
            "SCHEME://source/add?location=%2Fhome%2Fa%2Fmodules",
            "SCHEME://source/add?location=git%40github.com%3Aa%2Fb.git",
            "SCHEME://source/add?location=http%3A%2F%2F127.0.0.1%2Fc.json",
            "SCHEME://source/add",
            "SCHEME://module/install?source=a/b&id=..%2Fx",
            "SCHEME://module/install?source=a/b&id=Baidu",
            "SCHEME://module/install?source=a/b",
            "SCHEME://module/remove?source=a/b&id=x",
            "other-app://source/add?location=a/b",
        ] {
            assert_eq!(link(bad), None, "{bad}");
        }
    }

    /// The links the web buttons build (site/v1/zoo-downloader.js checks the same file).
    #[test]
    fn reads_what_the_web_buttons_send() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../test-fixtures/deep-links.json")).unwrap();
        for case in fixture["links"].as_array().unwrap() {
            let url = case["url"].as_str().unwrap().replace("zoo-downloader://", "SCHEME://");
            assert_eq!(link(&url).map(|l| serde_json::to_value(l).unwrap()), Some(case["link"].clone()), "{url}");
        }
    }

    #[test]
    fn requests_cross_the_seam_in_camel_case() {
        let request = DeepLinkRequest { link: DeepLink::Install { source: "a/b".into(), module: "x".into() }, added: None };
        assert_eq!(
            serde_json::to_value(request).unwrap(),
            serde_json::json!({ "link": { "kind": "install", "source": "a/b", "module": "x" }, "added": null })
        );
    }
}
