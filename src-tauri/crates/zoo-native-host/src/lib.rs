//! What the browser extension, `zoo-native-host`, `zoo-downloader-cli` and the app say to each
//! other over the app's local socket: one JSON line per request, one JSON line back (`events`
//! keeps sending lines). The extension's messages go through `zoo-native-host`. See
//! docs/architecture/browser-extension.md and docs/architecture/local-api.md.

pub mod host;

use interprocess::local_socket::Name;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;

/// The app's folder name, also the stem of its socket name. Dev (debug) builds use their own,
/// so a dev build runs beside the installed app without touching its downloads, settings or
/// browser bridge.
pub const APP_DIR: &str = if cfg!(debug_assertions) { "zoo-downloader-dev" } else { "zoo-downloader" };

/// The native messaging host name the extension asks the browser for.
pub const HOST_NAME: &str = "com.zoo.downloader";

/// The extensions allowed to start the host: the copy loaded from the app's folder (ID fixed by
/// the `key` in its manifest) and the Edge Add-ons listing.
pub const EXTENSION_IDS: [&str; 2] = ["oibblcgobgdenncecbfgdcpeegliejcj", "bhgmngdlfelamchfhlahkkclffhpgfma"];

/// `chrome-extension://<id>/` of each allowed extension, as browsers name the caller.
pub fn extension_origins() -> impl Iterator<Item = String> {
    EXTENSION_IDS.iter().map(|id| format!("chrome-extension://{id}/"))
}

/// The newest protocol version. Version 2 added `list`, `pause`, `resume`, `remove` and
/// `events`; the app still answers version 1 requests (the extension sends those).
pub const PROTOCOL_VERSION: u64 = 2;

/// Longest request line either side accepts (cookies can be long, but not this long).
pub const MAX_LINE: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Request {
    Ping,
    Add(AddDownload),
    /// Every download, in queue order.
    List,
    Pause(Targets),
    Resume(Targets),
    Remove(Removal),
    /// Answers `ok`, then one `EventLine` per change for as long as the connection stays open.
    Events,
}

/// The downloads a `pause` or `resume` acts on: `ids`, or every one with `all`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Targets {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Removal {
    pub ids: Vec<String>,
    /// Delete the finished file too (to the recycle bin unless the settings say otherwise).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delete_file: bool,
}

/// A download as the local API shows it: no headers (they carry cookies).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    pub name: String,
    pub url: String,
    /// `scheduled`, `queued`, `running`, `paused`, `completed`, `failed` or `cancelled`.
    pub state: String,
    pub downloaded: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// Bytes per second; zero unless running.
    pub speed: u64,
    /// Where the file is, or will be, saved.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One line of an `events` stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum EventLine {
    /// Added, or changed state.
    Changed { download: Download },
    Removed { id: String },
    /// Counters of running downloads, a few times a second.
    Progress { downloads: Vec<Progress> },
    /// Completed, or failed with no automatic retry left.
    Finished { download: Download },
    /// Events were dropped: `list` again.
    Lagged,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub id: String,
    pub downloaded: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    pub speed: u64,
}

impl EventLine {
    /// One line, as sent over the socket.
    pub fn to_line(&self) -> String {
        let mut line = serde_json::to_string(self).expect("an event always serializes");
        line.push('\n');
        line
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDownload {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cookie: Option<String>,
    /// The file's size in bytes, when the browser knows it. An older app ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// The user asked where to save it: always to the add window, even when downloads from the
    /// browser start at once. An older app ignores it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ask: bool,
    /// The user opened this page and a module's `urlPatterns` matched it in the extension: add
    /// it only if a module handles it (`unhandled` otherwise), so a page is never downloaded
    /// as a file. An older app ignores it, but it never sends patterns, so it never gets one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub page: bool,
    /// The folder to save in (a full path); the default download folder otherwise. Not used
    /// when the download goes to the add window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Asked for explicitly (the CLI): start at once whatever the "start downloads from the
    /// browser" switch and the module's auto-start say. A shared folder still goes to the add
    /// window.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub direct: bool,
}

impl AddDownload {
    /// The request headers the download is made with; empty values are left out.
    pub fn headers(&self) -> Vec<(String, String)> {
        [("Referer", &self.referer), ("User-Agent", &self.user_agent), ("Cookie", &self.cookie)]
            .into_iter()
            .filter_map(|(name, value)| {
                let value = value.as_deref()?.trim();
                (!value.is_empty()).then(|| (name.to_string(), value.to_string()))
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The request was understood but refused (bad URL, filename or header).
    Invalid,
    /// The app is not installed, or did not start in time.
    AppNotRunning,
    UnsupportedVersion,
    Internal,
    /// A `page` add that no module handles (its `urlRegex` did not match).
    Unhandled,
    /// No download has that id.
    NotFound,
    /// The file could not go to the recycle bin; nothing was removed.
    NoTrash,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub ok: bool,
    /// The file name the app chose (`add` only; none when it went to the add window).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The id of the download `add` started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// `list`: every download. `pause`, `resume`: the ones that changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<Vec<Download>>,
    /// The `urlPatterns` of the enabled modules (`ping` only): pages the extension may send
    /// as `page` adds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patterns: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<ErrorCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Response {
    pub fn ok(name: Option<String>) -> Self {
        Self { ok: true, name, id: None, patterns: None, downloads: None, code: None, message: None }
    }

    pub fn downloads(downloads: Vec<Download>) -> Self {
        Self { downloads: Some(downloads), ..Self::ok(None) }
    }

    /// The answer to a `ping`.
    pub fn pong(patterns: Vec<String>) -> Self {
        Self { patterns: Some(patterns), ..Self::ok(None) }
    }

    pub fn error(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code: Some(code), message: Some(message.into()), ok: false, ..Self::ok(None) }
    }

    /// One line, as sent over the socket.
    pub fn to_line(&self) -> String {
        let mut line = serde_json::to_string(self).expect("a response always serializes");
        line.push('\n');
        line
    }
}

/// Parse a request, checking the version before anything else so an extension newer than
/// the app gets `unsupportedVersion` rather than a parse error.
// Once per request; boxing the answer would buy nothing.
#[allow(clippy::result_large_err)]
pub fn parse_request(json: &str) -> Result<Request, Response> {
    let value: Value = serde_json::from_str(json).map_err(|e| Response::error(ErrorCode::Internal, format!("bad request: {e}")))?;
    match value.get("v").and_then(Value::as_u64) {
        Some(1..=PROTOCOL_VERSION) => {}
        v => {
            return Err(Response::error(
                ErrorCode::UnsupportedVersion,
                format!("protocol version {} is not supported (up to {PROTOCOL_VERSION})", v.map_or("missing".into(), |v| v.to_string())),
            ))
        }
    }
    serde_json::from_value(value).map_err(|e| Response::error(ErrorCode::Internal, format!("bad request: {e}")))
}

/// The app's socket. Per user: a named pipe with the user name in it on Windows, a socket file
/// in the user's own app folder elsewhere.
pub fn socket_name() -> io::Result<Name<'static>> {
    #[cfg(windows)]
    {
        use interprocess::local_socket::{GenericNamespaced, ToNsName};
        let user: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(char::is_ascii_alphanumeric).collect();
        format!("{APP_DIR}-bridge-{user}").to_ns_name::<GenericNamespaced>().map(Name::into_owned)
    }
    #[cfg(unix)]
    {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        socket_dir()?.join("bridge.sock").to_fs_name::<GenericFilePath>().map(Name::into_owned)
    }
}

/// The folder of the app's socket file: the app's own folder. Only the user may enter it, which
/// is what keeps others off the socket (macOS cannot set a socket file's mode).
#[cfg(unix)]
pub fn socket_dir() -> io::Result<std::path::PathBuf> {
    let dir = dirs::config_dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no config directory"))?;
    Ok(dir.join(APP_DIR))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_ping_and_add_in_camel_case() {
        assert_eq!(parse_request(r#"{"v":1,"type":"ping"}"#), Ok(Request::Ping));
        let add = parse_request(r#"{"v":1,"type":"add","url":"https://a/b.zip","filename":"b.zip","userAgent":"UA","cookie":"a=1","size":42}"#);
        assert_eq!(
            add,
            Ok(Request::Add(AddDownload {
                url: "https://a/b.zip".into(),
                filename: Some("b.zip".into()),
                user_agent: Some("UA".into()),
                cookie: Some("a=1".into()),
                size: Some(42),
                referer: None,
                ask: false,
                page: false,
                dir: None,
                direct: false,
            }))
        );
        let ask = parse_request(r#"{"v":1,"type":"add","url":"https://a/b.zip","ask":true}"#);
        assert!(matches!(ask, Ok(Request::Add(AddDownload { ask: true, page: false, .. }))));
        let page = parse_request(r#"{"v":1,"type":"add","url":"https://a/s/1","page":true}"#);
        assert!(matches!(page, Ok(Request::Add(AddDownload { page: true, .. }))));
    }

    #[test]
    fn checks_the_version_first() {
        for json in [r#"{"v":3,"type":"teleport"}"#, r#"{"type":"ping"}"#] {
            assert_eq!(parse_request(json).unwrap_err().code, Some(ErrorCode::UnsupportedVersion));
        }
    }

    #[test]
    fn rejects_malformed_requests() {
        for json in ["not json", r#"{"v":1,"type":"add"}"#, r#"{"v":1,"type":"teleport"}"#] {
            assert_eq!(parse_request(json).unwrap_err().code, Some(ErrorCode::Internal));
        }
    }

    #[test]
    fn parses_the_version_2_requests() {
        assert_eq!(parse_request(r#"{"v":2,"type":"list"}"#), Ok(Request::List));
        assert_eq!(parse_request(r#"{"v":2,"type":"events"}"#), Ok(Request::Events));
        assert_eq!(
            parse_request(r#"{"v":2,"type":"pause","ids":["a","b"]}"#),
            Ok(Request::Pause(Targets { ids: vec!["a".into(), "b".into()], all: false }))
        );
        assert_eq!(parse_request(r#"{"v":2,"type":"resume","all":true}"#), Ok(Request::Resume(Targets { ids: vec![], all: true })));
        assert_eq!(
            parse_request(r#"{"v":2,"type":"remove","ids":["a"],"deleteFile":true}"#),
            Ok(Request::Remove(Removal { ids: vec!["a".into()], delete_file: true }))
        );
        let add = parse_request(r#"{"v":2,"type":"add","url":"https://a/","dir":"D:\\dl","direct":true}"#);
        assert!(matches!(add, Ok(Request::Add(AddDownload { direct: true, dir: Some(d), .. })) if d == "D:\\dl"));
        // A version 1 client (the extension) is still answered.
        assert_eq!(parse_request(r#"{"v":1,"type":"list"}"#), Ok(Request::List));
    }

    #[test]
    fn events_are_tagged_camel_case_lines() {
        let download = Download {
            id: "1".into(),
            name: "a.zip".into(),
            url: "https://a/a.zip".into(),
            state: "running".into(),
            downloaded: 5,
            total: None,
            speed: 2,
            path: "D:/a.zip".into(),
            error: None,
        };
        let line = EventLine::Changed { download }.to_line();
        assert!(line.ends_with('\n') && line.matches('\n').count() == 1);
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["event"], "changed");
        assert_eq!(value["download"]["state"], "running");
        assert!(value["download"].get("total").is_none());
        assert_eq!(serde_json::to_value(EventLine::Lagged).unwrap(), json!({ "event": "lagged" }));
        let progress = EventLine::Progress { downloads: vec![Progress { id: "1".into(), downloaded: 1, total: Some(2), speed: 3 }] };
        assert_eq!(serde_json::to_value(progress).unwrap(), json!({ "event": "progress", "downloads": [{ "id": "1", "downloaded": 1, "total": 2, "speed": 3 }] }));
    }

    #[test]
    fn request_round_trips() {
        let req = Request::Add(AddDownload { url: "https://a/".into(), referer: Some("https://r/".into()), ..Default::default() });
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json, json!({ "type": "add", "url": "https://a/", "referer": "https://r/" }));
        assert_eq!(serde_json::from_value::<Request>(json).unwrap(), req);
    }

    #[test]
    fn responses_are_one_camel_case_line() {
        assert_eq!(Response::ok(Some("a.zip".into())).to_line(), "{\"ok\":true,\"name\":\"a.zip\"}\n");
        let err = serde_json::to_value(Response::error(ErrorCode::AppNotRunning, "x")).unwrap();
        assert_eq!(err, json!({ "ok": false, "code": "appNotRunning", "message": "x" }));
        let pong = serde_json::to_value(Response::pong(vec!["https://a/s/*".into()])).unwrap();
        assert_eq!(pong, json!({ "ok": true, "patterns": ["https://a/s/*"] }));
        assert_eq!(serde_json::to_value(ErrorCode::Unhandled).unwrap(), json!("unhandled"));
        assert_eq!(serde_json::to_value(ErrorCode::NoTrash).unwrap(), json!("noTrash"));
        let list = serde_json::to_value(Response::downloads(vec![])).unwrap();
        assert_eq!(list, json!({ "ok": true, "downloads": [] }));
    }

    #[test]
    fn headers_skip_missing_and_blank_values() {
        let add = AddDownload {
            url: "https://a/".into(),
            referer: Some("https://r/".into()),
            user_agent: Some("  ".into()),
            cookie: Some("a=1; b=2".into()),
            ..Default::default()
        };
        assert_eq!(add.headers(), vec![("Referer".into(), "https://r/".into()), ("Cookie".into(), "a=1; b=2".into())]);
    }

    #[test]
    fn socket_name_is_per_user() {
        let name = format!("{:?}", socket_name().unwrap());
        #[cfg(windows)]
        assert!(name.contains(&format!("{APP_DIR}-bridge-")), "{name}");
        #[cfg(unix)]
        assert!(name.contains("bridge.sock"), "{name}");
    }
}
