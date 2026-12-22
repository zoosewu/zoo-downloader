//! Site settings: how downloads from a site are made (User-Agent, headers, connections, request
//! size, proxy, speed). The first setting whose site matches the task's URL applies; blank fields
//! keep the global settings. With a site module, the module's User-Agent and headers win and the
//! setting only adds what it leaves out; connections and request size take the smaller value;
//! proxy and speed come from the setting (docs/architecture/features-2026-12.md).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::CoreError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SiteSetting {
    pub id: String,
    /// `example.com` (with its subdomains), `*.example.com` (subdomains only); either may
    /// start with `https://` or `http://` to match that protocol only.
    pub site: String,
    /// Empty: the global one.
    #[serde(default)]
    pub user_agent: String,
    /// Added to requests that do not set them.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub connections: Option<usize>,
    /// The most bytes one request asks for (sites that refuse long ranges).
    #[serde(default)]
    pub max_request: Option<u64>,
    #[serde(default)]
    pub proxy: SiteProxy,
    /// Bytes per second for each download from the site.
    #[serde(default)]
    pub speed_limit: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum SiteProxy {
    /// As the global setting says.
    #[default]
    Default,
    /// Never through a proxy.
    Direct,
    /// Through the proxy pool, even when the global setting does not use it.
    Pool,
    /// Through this proxy of the pool only.
    Only { id: String },
}

/// Checked site settings, ready to match URLs.
#[derive(Debug, Clone, Default)]
pub struct SiteSettings(Vec<(Pattern, SiteSetting)>);

#[derive(Debug, Clone, PartialEq)]
struct Pattern {
    scheme: Option<String>,
    host: String,
    subdomains_only: bool,
}

impl Pattern {
    fn parse(site: &str) -> Option<Self> {
        let site = site.trim().to_ascii_lowercase();
        let (scheme, rest) = match site.split_once("://") {
            Some((scheme @ ("http" | "https"), rest)) => (Some(scheme.to_string()), rest),
            Some(_) => return None,
            None => (None, site.as_str()),
        };
        let rest = rest.trim_end_matches('/');
        let (subdomains_only, host) = match rest.strip_prefix("*.") {
            Some(host) => (true, host),
            None => (false, rest),
        };
        let valid = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
        valid.then(|| Self { scheme, host: host.trim_end_matches('.').to_string(), subdomains_only })
    }

    fn matches(&self, url: &url::Url) -> bool {
        let Some(host) = url.host_str().map(|h| h.trim_end_matches('.').to_ascii_lowercase()) else { return false };
        let sub = host.strip_suffix(&self.host).is_some_and(|rest| rest.ends_with('.'));
        self.scheme.as_deref().is_none_or(|s| s == url.scheme()) && (sub || (!self.subdomains_only && host == self.host))
    }
}

impl SiteSettings {
    /// Checks the settings; errors say what to fix.
    pub fn new(settings: &[SiteSetting]) -> Result<Self, CoreError> {
        let mut seen = std::collections::HashSet::new();
        let mut compiled = Vec::new();
        for s in settings {
            let invalid = |why: &str| CoreError::Invalid(format!("site setting {:?}: {why}", s.site));
            if s.id.is_empty() || !seen.insert(s.id.as_str()) {
                return Err(invalid("missing or duplicate id"));
            }
            let pattern = Pattern::parse(&s.site).ok_or_else(|| invalid("write the site as example.com or *.example.com"))?;
            if s.connections == Some(0) || s.max_request == Some(0) || s.speed_limit == Some(0) {
                return Err(invalid("numbers must be above zero; leave them blank to keep the global setting"));
            }
            crate::manager::check_headers(&s.headers).map_err(|e| invalid(&e.to_string()))?;
            compiled.push((pattern, s.clone()));
        }
        Ok(Self(compiled))
    }

    /// The setting for downloads from `url`: the first that matches.
    pub fn find(&self, url: &str) -> Option<&SiteSetting> {
        let url = url::Url::parse(url).ok()?;
        self.0.iter().find(|(pattern, _)| pattern.matches(&url)).map(|(_, s)| s)
    }
}

/// Whether `url` goes to the same host as `origin`: the site the user's cookies and credentials
/// came from. Only then do they go along.
pub fn same_site(url: &str, origin: &str) -> bool {
    let host = |u: &str| url::Url::parse(u).ok().and_then(|u| Some((u.host_str()?.to_ascii_lowercase(), u.port_or_known_default())));
    host(url).is_some_and(|h| Some(h) == host(origin))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(id: &str, site: &str) -> SiteSetting {
        SiteSetting {
            id: id.into(),
            site: site.into(),
            user_agent: String::new(),
            headers: vec![],
            connections: None,
            max_request: None,
            proxy: SiteProxy::Default,
            speed_limit: None,
        }
    }

    fn found(settings: &SiteSettings, url: &str) -> Option<String> {
        settings.find(url).map(|s| s.id.clone())
    }

    #[test]
    fn a_domain_covers_its_subdomains_and_a_star_only_them() {
        let s = SiteSettings::new(&[setting("sub", "*.cdn.example"), setting("all", "Example.com")]).unwrap();
        assert_eq!(found(&s, "https://example.com/a"), Some("all".into()));
        assert_eq!(found(&s, "https://dl.EXAMPLE.com/a"), Some("all".into()));
        assert_eq!(found(&s, "https://notexample.com/a"), None);
        assert_eq!(found(&s, "https://a.cdn.example/f"), Some("sub".into()));
        assert_eq!(found(&s, "https://cdn.example/f"), None);
    }

    #[test]
    fn the_first_match_wins_and_a_protocol_narrows_it() {
        let s = SiteSettings::new(&[setting("plain", "http://example.com"), setting("any", "example.com/")]).unwrap();
        assert_eq!(found(&s, "http://example.com/a"), Some("plain".into()));
        assert_eq!(found(&s, "https://example.com/a"), Some("any".into()));
    }

    #[test]
    fn bad_settings_say_what_is_wrong() {
        for site in ["", "ftp://example.com", "example.com/path", "*."] {
            assert!(SiteSettings::new(&[setting("a", site)]).is_err(), "{site:?}");
        }
        assert!(SiteSettings::new(&[setting("a", "a.com"), setting("a", "b.com")]).is_err());
        let zero = SiteSetting { connections: Some(0), ..setting("a", "a.com") };
        assert!(SiteSettings::new(&[zero]).is_err());
        let header = SiteSetting { headers: vec![("Range".into(), "bytes=0-".into())], ..setting("a", "a.com") };
        assert!(SiteSettings::new(&[header]).is_err());
    }

    #[test]
    fn credentials_stay_with_their_host() {
        assert!(same_site("https://pan.example/f?x", "https://PAN.example/s/1"));
        assert!(!same_site("https://cdn.example/f", "https://pan.example/s/1"));
        assert!(!same_site("https://pan.example:8443/f", "https://pan.example/s/1"));
    }

    #[test]
    fn serializes_in_camel_case() {
        let s = SiteSetting { proxy: SiteProxy::Only { id: "p1".into() }, max_request: Some(1), ..setting("a", "a.com") };
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["proxy"], serde_json::json!({ "mode": "only", "id": "p1" }));
        assert!(json.get("maxRequest").is_some() && json.get("userAgent").is_some());
        let back: SiteSetting = serde_json::from_value(serde_json::json!({ "id": "a", "site": "a.com" })).unwrap();
        assert_eq!(back, setting("a", "a.com"));
    }
}
