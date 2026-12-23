//! Proxy pool: the second `ConnectionSource` adapter.
//!
//! Each `acquire` hands out the next usable proxy in turn, so the segments of one download
//! spread across proxies. A failure pushes a proxy behind the healthy ones; a success
//! restores it. Only `failure_limit` consecutive failures blacklist it (until `reset_failed`).
//! With no usable proxy left, requests go direct if `fallback_direct` is on, else fail.
//! HTTP and SOCKS5 proxies, with or without a user name and password.

use crate::connection::{ConnectionSource, Direct, Lease, Network, Outcome};
use crate::error::CoreError;
use crate::store::JsonStore;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProxyInfo {
    pub id: Uuid,
    pub host: String,
    pub port: u16,
    pub proxy_type: ProxyType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Kept in the pool's file; never in `ProxyPool::list`, so never shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(skip)]
    pub password: Option<String>,
    pub status: ProxyStatus,
    pub avg_latency_ms: f64,
    pub successful_requests: u64,
    pub failed_requests: u64,
    #[serde(default)]
    pub consecutive_failures: u32,
    pub last_verified: DateTime<Utc>,
    pub last_used: DateTime<Utc>,
    /// 0.0 - 1.0
    pub health_score: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProxyType {
    Http,
    /// Names are resolved on this computer.
    Socks5,
    /// Names are resolved by the proxy.
    Socks5h,
}

impl ProxyType {
    fn scheme(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Socks5 => "socks5",
            Self::Socks5h => "socks5h",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProxyStatus {
    Unknown,
    Verifying,
    Active,
    Failed,
    Blacklisted,
}

impl ProxyInfo {
    pub fn new(host: String, port: u16) -> Self {
        Self {
            id: Uuid::new_v4(),
            host,
            port,
            proxy_type: ProxyType::Http,
            username: None,
            password: None,
            status: ProxyStatus::Unknown,
            avg_latency_ms: 0.0,
            successful_requests: 0,
            failed_requests: 0,
            consecutive_failures: 0,
            last_verified: Utc::now(),
            last_used: Utc::now(),
            health_score: 0.0,
        }
    }

    pub fn calculate_health_score(&self) -> f64 {
        let total = self.successful_requests + self.failed_requests;
        if total == 0 {
            return 0.0;
        }
        let success_rate = self.successful_requests as f64 / total as f64;
        let latency_score = 1.0 - (self.avg_latency_ms / 5000.0).min(1.0);
        let recent = Utc::now().signed_duration_since(self.last_used).num_seconds() < 3600;
        success_rate * 0.7 + latency_score * 0.2 + if recent { 0.1 } else { 0.0 }
    }

    /// The proxy URL for reqwest, with the user name and password (percent-encoded).
    fn url(&self) -> Result<url::Url, String> {
        let mut url = url::Url::parse(&format!("{}://{}:{}", self.proxy_type.scheme(), self.host, self.port))
            .map_err(|e| format!("bad proxy address {}:{}: {e}", self.host, self.port))?;
        if let Some(user) = &self.username {
            url.set_username(user).map_err(|()| "bad proxy user name".to_string())?;
            url.set_password(self.password.as_deref()).map_err(|()| "bad proxy password".to_string())?;
        }
        Ok(url)
    }

    /// The same proxy: one is not imported twice.
    fn same(&self, other: &Self) -> bool {
        self.proxy_type == other.proxy_type && self.host.eq_ignore_ascii_case(&other.host) && self.port == other.port && self.username == other.username
    }
}

const PROXY_FORMATS: &str = "expected host:port, host:port:user:password, or http:// socks5:// socks5h:// with an optional user:password@";

/// Parse one proxy line: `host:port`, `host:port:user:password`, or a URL —
/// `http://`, `socks5://`, `socks5h://`, optionally with `user:password@`.
pub fn parse_proxy_line(line: &str) -> Result<ProxyInfo, String> {
    let trimmed = line.trim();
    let invalid = || format!("invalid format '{trimmed}', {PROXY_FORMATS}");
    let (proxy_type, rest) = match trimmed.split_once("://") {
        Some((scheme, rest)) => match scheme.to_ascii_lowercase().as_str() {
            "http" => (ProxyType::Http, rest),
            "socks5" => (ProxyType::Socks5, rest),
            "socks5h" => (ProxyType::Socks5h, rest),
            _ => return Err(format!("unsupported proxy type '{scheme}', {PROXY_FORMATS}")),
        },
        None => (ProxyType::Http, trimmed),
    };
    let rest = rest.trim_end_matches('/');
    // `user:password@host:port`; the password may contain `@` and `:`, the host may not.
    let (credentials, addr) = match rest.rsplit_once('@') {
        Some((credentials, addr)) => (Some(credentials), addr),
        None => (None, rest),
    };
    let parts: Vec<&str> = addr.split(':').collect();
    let (host, port, credentials) = match (&parts[..], credentials) {
        ([host, port], credentials) => (host, port, credentials.map(|c| c.split_once(':').unwrap_or((c, "")))),
        // The common list form without a scheme.
        ([host, port, user, password], None) if !trimmed.contains("://") => (host, port, Some((*user, *password))),
        _ => return Err(invalid()),
    };
    let host = host.trim();
    if host.is_empty() {
        return Err("empty host".into());
    }
    let port = port.trim().parse().map_err(|_| format!("invalid port number: {port}"))?;
    let decode = |s: &str| percent_encoding::percent_decode_str(s).decode_utf8_lossy().into_owned();
    let mut proxy = ProxyInfo::new(host.to_string(), port);
    proxy.proxy_type = proxy_type;
    if let Some((user, password)) = credentials.filter(|(user, _)| !user.is_empty()) {
        proxy.username = Some(decode(user));
        proxy.password = Some(decode(password)).filter(|p| !p.is_empty());
    }
    Ok(proxy)
}

#[derive(Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub added: usize,
    pub duplicates: usize,
    /// `(line number, reason)` for every line that could not be parsed.
    pub invalid: Vec<(usize, String)>,
}

pub struct ProxyPool {
    state: Mutex<State>,
    store: JsonStore<Vec<ProxyInfo>>,
    /// The local address connections to the proxies leave from.
    network: Arc<Network>,
    direct: Direct,
    fallback_direct: AtomicBool,
    failure_limit: u32,
    /// Bumped on every change (list, status, counters); see `subscribe`.
    changes: tokio::sync::watch::Sender<u64>,
}

struct State {
    proxies: Vec<ProxyInfo>,
    /// Built for `generation` of the network.
    clients: HashMap<Uuid, reqwest::Client>,
    generation: u64,
    cursor: usize,
}

impl ProxyPool {
    /// Open the pool persisted at `path` (empty if the file does not exist yet).
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, CoreError> {
        let store = JsonStore::new(path);
        let proxies = store.load()?.unwrap_or_default();
        let network = Arc::new(Network::default());
        Ok(Self {
            state: Mutex::new(State { proxies, clients: HashMap::new(), generation: 0, cursor: 0 }),
            store,
            direct: Direct::on(network.clone()),
            network,
            fallback_direct: AtomicBool::new(true),
            failure_limit: 5,
            changes: tokio::sync::watch::Sender::new(0),
        })
    }

    /// Wakes when the proxies change. Changes that come faster than the receiver looks are
    /// seen as one, so a busy pool cannot flood whoever shows it.
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.changes.subscribe()
    }

    fn changed(&self) {
        self.changes.send_modify(|n| *n += 1);
    }

    /// Consecutive failures that blacklist a proxy.
    pub fn with_failure_limit(mut self, limit: u32) -> Self {
        self.failure_limit = limit.max(1);
        self
    }

    /// Connect from the address `network` says (also when falling back to direct).
    pub fn on(mut self, network: Arc<Network>) -> Self {
        self.direct = Direct::on(network.clone());
        self.network = network;
        self
    }

    pub fn set_fallback_direct(&self, on: bool) {
        self.fallback_direct.store(on, Ordering::Relaxed);
    }

    /// Add proxies from lines `parse_proxy_line` reads; `#` comments and blank lines are ignored.
    pub fn import(&self, text: &str) -> ImportResult {
        let mut result = ImportResult::default();
        let mut st = self.state.lock().unwrap();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            match parse_proxy_line(line) {
                Ok(p) if st.proxies.iter().any(|q| q.same(&p)) => result.duplicates += 1,
                Ok(p) => {
                    st.proxies.push(p);
                    result.added += 1;
                }
                Err(e) => result.invalid.push((i + 1, e)),
            }
        }
        self.save(&st);
        result
    }

    /// Every proxy as a line `import` reads back, passwords included (for the settings file).
    pub fn export(&self) -> Vec<String> {
        let st = self.state.lock().unwrap();
        st.proxies.iter().filter_map(|p| p.url().ok()).map(|u| u.as_str().trim_end_matches('/').to_string()).collect()
    }

    /// How many of `lines` `import` would add.
    pub fn count_new(&self, lines: &[String]) -> usize {
        let st = self.state.lock().unwrap();
        let mut seen: Vec<ProxyInfo> = Vec::new();
        for p in lines.iter().filter_map(|l| parse_proxy_line(l).ok()) {
            if !st.proxies.iter().chain(&seen).any(|q| q.same(&p)) {
                seen.push(p);
            }
        }
        seen.len()
    }

    /// The proxies as shown: without their passwords.
    pub fn list(&self) -> Vec<ProxyInfo> {
        let mut proxies = self.state.lock().unwrap().proxies.clone();
        proxies.iter_mut().for_each(|p| p.password = None);
        proxies
    }

    pub fn remove(&self, id: Uuid) -> Result<(), CoreError> {
        let mut st = self.state.lock().unwrap();
        let before = st.proxies.len();
        st.proxies.retain(|p| p.id != id);
        if st.proxies.len() == before {
            return Err(CoreError::NotFound);
        }
        st.clients.remove(&id);
        self.save(&st);
        Ok(())
    }

    pub fn clear(&self) {
        let mut st = self.state.lock().unwrap();
        st.proxies.clear();
        st.clients.clear();
        self.save(&st);
    }

    /// Give failed and blacklisted proxies another chance.
    pub fn reset_failed(&self) {
        let mut st = self.state.lock().unwrap();
        for p in &mut st.proxies {
            if matches!(p.status, ProxyStatus::Failed | ProxyStatus::Blacklisted) {
                p.status = ProxyStatus::Unknown;
                p.consecutive_failures = 0;
            }
        }
        self.save(&st);
    }

    /// Proxies that are not blacklisted.
    pub fn usable_count(&self) -> usize {
        self.state.lock().unwrap().proxies.iter().filter(|p| p.status != ProxyStatus::Blacklisted).count()
    }

    /// Persist current statistics (call on shutdown; routine updates are kept in memory).
    pub fn persist(&self) {
        self.save(&self.state.lock().unwrap());
    }

    fn save(&self, st: &State) {
        if let Err(e) = self.store.save(&st.proxies) {
            log::error!("failed to save {}: {e}", self.store.path().display());
        }
        self.changed();
    }
}

impl ProxyPool {
    /// Requests through proxy `id` of `pool` alone (a site setting chose it), whatever its
    /// health; they fail if it is no longer in the pool.
    pub fn only(pool: &Arc<Self>, id: &str) -> Arc<dyn ConnectionSource> {
        Arc::new(OneProxy { pool: pool.clone(), id: Uuid::parse_str(id).ok() })
    }

    /// The client for the proxy at `index`, made once per network change.
    fn client(&self, st: &mut State, index: usize) -> Result<Lease, CoreError> {
        let generation = self.network.generation();
        if st.generation != generation {
            st.clients.clear();
            st.generation = generation;
        }
        let proxy = &st.proxies[index];
        let id = proxy.id;
        // Never the URL in messages: it can carry the password.
        let shown = format!("{}:{}", proxy.host, proxy.port);
        let client = match st.clients.get(&id) {
            Some(c) => c.clone(),
            None => {
                let url = proxy.url().map_err(CoreError::NoConnection)?;
                let proxy = reqwest::Proxy::all(url).map_err(|e| CoreError::NoConnection(format!("bad proxy {shown}: {e}")))?;
                let client = self
                    .network
                    .builder()?
                    .proxy(proxy)
                    .build()
                    .map_err(|e| CoreError::NoConnection(format!("cannot build client for {shown}: {e}")))?;
                st.clients.insert(id, client.clone());
                client
            }
        };
        Ok(Lease { client, proxy: Some(id.to_string()) })
    }
}

struct OneProxy {
    pool: Arc<ProxyPool>,
    id: Option<Uuid>,
}

impl ConnectionSource for OneProxy {
    fn acquire(&self) -> Result<Lease, CoreError> {
        let mut st = self.pool.state.lock().unwrap();
        let index = st.proxies.iter().position(|p| Some(p.id) == self.id);
        let index = index.ok_or_else(|| CoreError::NoConnection("the proxy chosen for this site is no longer in the proxy list".into()))?;
        self.pool.client(&mut st, index)
    }

    fn report(&self, lease: &Lease, outcome: Outcome) {
        self.pool.report(lease, outcome);
    }
}

impl ConnectionSource for ProxyPool {
    fn acquire(&self) -> Result<Lease, CoreError> {
        let mut st = self.state.lock().unwrap();
        // Healthy proxies first; failed ones only when nothing healthy is left.
        let healthy: Vec<usize> = (0..st.proxies.len())
            .filter(|&i| matches!(st.proxies[i].status, ProxyStatus::Active | ProxyStatus::Unknown))
            .collect();
        let candidates = if healthy.is_empty() {
            (0..st.proxies.len()).filter(|&i| st.proxies[i].status == ProxyStatus::Failed).collect()
        } else {
            healthy
        };
        if candidates.is_empty() {
            drop(st);
            return if self.fallback_direct.load(Ordering::Relaxed) {
                self.direct.acquire()
            } else {
                Err(CoreError::NoConnection("no usable proxy and direct fallback is off".into()))
            };
        }

        let index = candidates[st.cursor % candidates.len()];
        st.cursor = st.cursor.wrapping_add(1);
        self.client(&mut st, index)
    }

    fn report(&self, lease: &Lease, outcome: Outcome) {
        let Some(id) = lease.proxy.as_deref().and_then(|s| Uuid::parse_str(s).ok()) else { return };
        let mut st = self.state.lock().unwrap();
        let Some(p) = st.proxies.iter_mut().find(|p| p.id == id) else { return };
        p.last_used = Utc::now();
        match outcome {
            Outcome::Success { latency } => {
                let ms = latency.as_secs_f64() * 1000.0;
                p.avg_latency_ms = if p.successful_requests == 0 { ms } else { p.avg_latency_ms * 0.7 + ms * 0.3 };
                p.successful_requests += 1;
                p.consecutive_failures = 0;
                p.status = ProxyStatus::Active;
            }
            Outcome::Failure => {
                p.failed_requests += 1;
                p.consecutive_failures += 1;
                p.status = if p.consecutive_failures >= self.failure_limit {
                    ProxyStatus::Blacklisted
                } else {
                    ProxyStatus::Failed
                };
            }
        }
        p.health_score = p.calculate_health_score();
        drop(st);
        self.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn subscribers_wake_on_changes_and_see_a_burst_as_one() {
        let dir = tempfile::tempdir().unwrap();
        let p = pool(&dir);
        let mut changes = p.subscribe();
        assert!(!changes.has_changed().unwrap());
        p.import("10.0.0.1:8080\n10.0.0.2:8080");
        let id = p.list()[0].id;
        p.remove(id).unwrap();
        assert!(changes.has_changed().unwrap(), "import and remove are changes");
        changes.mark_unchanged();
        assert!(!changes.has_changed().unwrap(), "seen once, however many came");
        p.reset_failed();
        assert!(changes.has_changed().unwrap());
    }

    fn pool(dir: &tempfile::TempDir) -> ProxyPool {
        ProxyPool::open(dir.path().join("proxies.json")).unwrap()
    }

    fn lease_host(pool: &ProxyPool, lease: &Lease) -> Option<String> {
        let id = Uuid::parse_str(lease.proxy.as_deref()?).ok()?;
        pool.list().into_iter().find(|p| p.id == id).map(|p| p.host)
    }

    #[test]
    fn parses_lines() {
        let p = parse_proxy_line("  proxy.example.com : 3128  ").unwrap();
        assert_eq!((p.host.as_str(), p.port), ("proxy.example.com", 3128));
        for line in ["http://1.2.3.4:8080", "HTTP://1.2.3.4:8080/"] {
            let p = parse_proxy_line(line).unwrap();
            assert_eq!((p.host.as_str(), p.port), ("1.2.3.4", 8080), "{line}");
        }
        for bad in ["invalid", "host:notaport", ":8080", "host:port:extra", "socks4://1.2.3.4:1080", "https://1.2.3.4:443", "socks5://h:1:u:p"] {
            assert!(parse_proxy_line(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn parses_socks_and_credentials() {
        let p = parse_proxy_line("socks5h://me:p%40ss:w@rd@10.0.0.1:1080").unwrap();
        assert_eq!((p.proxy_type, p.host.as_str(), p.port), (ProxyType::Socks5h, "10.0.0.1", 1080));
        assert_eq!((p.username.as_deref(), p.password.as_deref()), (Some("me"), Some("p@ss:w@rd")));
        let p = parse_proxy_line("SOCKS5://1.2.3.4:1080").unwrap();
        assert_eq!((p.proxy_type, p.username), (ProxyType::Socks5, None));
        let p = parse_proxy_line("proxy.example:3128:user:secret").unwrap();
        assert_eq!((p.proxy_type, p.username.as_deref(), p.password.as_deref()), (ProxyType::Http, Some("user"), Some("secret")));
        // The URL reqwest gets encodes them back.
        let url = parse_proxy_line("http://a b:c/d@h:1").unwrap().url().unwrap();
        assert_eq!(url.as_str(), "http://a%20b:c%2Fd@h:1/");
    }

    #[test]
    fn passwords_are_kept_but_never_listed() {
        let dir = tempfile::tempdir().unwrap();
        let p = pool(&dir);
        p.import("socks5://u:secret@h:1\nsocks5://other:x@h:1\nsocks5://u:changed@h:1");
        assert_eq!(p.list().len(), 2, "the same user on the same proxy is a duplicate");
        assert!(p.list().iter().all(|q| q.password.is_none()));
        assert!(!serde_json::to_string(&p.list()).unwrap().contains("secret"));
        let reopened = pool(&dir);
        assert_eq!(reopened.state.lock().unwrap().proxies[0].password.as_deref(), Some("secret"));
    }

    #[test]
    fn exported_proxies_import_as_the_same_ones() {
        let dir = tempfile::tempdir().unwrap();
        let p = pool(&dir);
        p.import("h:8080\nsocks5h://me:p%40ss:w@s.example:1080");
        let lines = p.export();
        assert_eq!(lines[0], "http://h:8080");
        assert_eq!(p.count_new(&lines), 0);

        let other = tempfile::tempdir().unwrap();
        let q = pool(&other);
        assert_eq!(q.count_new(&lines), 2);
        q.import(&lines.join("\n"));
        let st = q.state.lock().unwrap();
        assert_eq!(st.proxies[1].proxy_type, ProxyType::Socks5h);
        assert_eq!((st.proxies[1].username.as_deref(), st.proxies[1].password.as_deref()), (Some("me"), Some("p@ss:w")));
    }

    #[test]
    fn a_missing_adapter_fails_requests_instead_of_using_another() {
        use crate::connection::Bind;
        let dir = tempfile::tempdir().unwrap();
        let network = Arc::new(Network::default());
        let p = pool(&dir).on(network.clone());
        p.import("h:1");
        assert!(p.acquire().is_ok());
        assert!(network.set(Bind::Missing("Wi-Fi".into())));
        assert!(matches!(p.acquire(), Err(CoreError::NoConnection(m)) if m.contains("Wi-Fi")));
        assert!(network.set(Bind::Address("127.0.0.1".parse().unwrap())));
        assert!(p.acquire().is_ok());
        assert!(!network.set(Bind::Address("127.0.0.1".parse().unwrap())), "no change");
    }

    #[test]
    fn import_skips_comments_duplicates_and_invalid_lines_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        let p = pool(&dir);
        let r = p.import("# list\n\na:1\nb:2\na:1\nbroken\nc:x\n");
        assert_eq!(r.added, 2);
        assert_eq!(r.duplicates, 1);
        assert_eq!(r.invalid.iter().map(|(line, _)| *line).collect::<Vec<_>>(), vec![6, 7]);

        let reopened = pool(&dir);
        assert_eq!(reopened.list().len(), 2);
    }

    #[test]
    fn acquire_rotates_across_proxies() {
        let dir = tempfile::tempdir().unwrap();
        let p = pool(&dir);
        p.import("a:1\nb:2\nc:3");
        let hosts: Vec<_> = (0..6).map(|_| lease_host(&p, &p.acquire().unwrap()).unwrap()).collect();
        assert_eq!(hosts, ["a", "b", "c", "a", "b", "c"]);
    }

    #[test]
    fn failures_deprioritize_success_restores_and_limit_blacklists() {
        let dir = tempfile::tempdir().unwrap();
        let p = pool(&dir).with_failure_limit(2);
        p.import("a:1\nb:2");
        let a = p.acquire().unwrap();
        p.report(&a, Outcome::Failure);
        // Only b is healthy now.
        for _ in 0..3 {
            assert_eq!(lease_host(&p, &p.acquire().unwrap()).as_deref(), Some("b"));
        }
        p.report(&a, Outcome::Success { latency: Duration::from_millis(10) });
        let hosts: Vec<_> = (0..2).map(|_| lease_host(&p, &p.acquire().unwrap()).unwrap()).collect();
        assert!(hosts.contains(&"a".to_string()), "a recovered after a success: {hosts:?}");

        p.report(&a, Outcome::Failure);
        p.report(&a, Outcome::Failure);
        let status = p.list().into_iter().find(|x| x.host == "a").unwrap().status;
        assert_eq!(status, ProxyStatus::Blacklisted);
        assert_eq!(p.usable_count(), 1);

        p.reset_failed();
        assert_eq!(p.usable_count(), 2);
    }

    #[test]
    fn no_usable_proxy_falls_back_to_direct_only_when_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let p = pool(&dir).with_failure_limit(1);
        p.import("a:1");
        let a = p.acquire().unwrap();
        p.report(&a, Outcome::Failure);

        assert_eq!(p.acquire().unwrap().proxy, None, "fallback to direct");
        p.set_fallback_direct(false);
        assert!(matches!(p.acquire(), Err(CoreError::NoConnection(_))));
    }

    #[test]
    fn empty_pool_uses_direct() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(pool(&dir).acquire().unwrap().proxy, None);
    }

    #[test]
    fn serialized_shape_is_unchanged_for_the_frontend() {
        let json = serde_json::to_value(ProxyInfo::new("h".into(), 1)).unwrap();
        for key in ["id", "host", "port", "proxyType", "status", "avgLatencyMs", "successfulRequests", "failedRequests", "lastVerified", "lastUsed", "healthScore"] {
            assert!(json.get(key).is_some(), "missing {key}");
        }
        assert_eq!(json["status"], "unknown");
    }
}
