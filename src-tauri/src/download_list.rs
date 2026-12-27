//! Download lists in and out of the app: plain links (`.txt`), the app's own JSON, and IDM's
//! `.ef2`. Imports go to the add dialog; nothing is added without the user.
//!
//! Exports leave out the user's credentials (Cookie, Authorization): a list is something
//! people pass on.

use serde::{Deserialize, Serialize};
use zoo_core::{Category, Task};

use crate::add_window::AddItem;
use crate::utils::parser::parse_url_list;

pub const FORMAT: &str = "zoo-downloader-downloads";
const VERSION: u32 = 1;

/// Headers that carry who the user is.
const PRIVATE_HEADERS: [&str; 3] = ["cookie", "authorization", "proxy-authorization"];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListFile {
    format: String,
    version: u32,
    downloads: Vec<Entry>,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    url: String,
    /// Only a name the user chose; others come from the server or module again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filename: Option<String>,
    /// Folders inside the save folder (`a/b`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    /// Category names: ids differ between computers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    categories: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    headers: Vec<(String, String)>,
}

fn public(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers.iter().filter(|(name, _)| !PRIVATE_HEADERS.contains(&name.to_ascii_lowercase().as_str())).cloned().collect()
}

fn some(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

/// One link per line.
pub fn to_text(tasks: &[Task]) -> String {
    tasks.iter().map(|t| format!("{}\n", t.url)).collect()
}

pub fn to_json(tasks: &[Task], categories: &[Category]) -> String {
    let downloads = tasks
        .iter()
        .map(|t| Entry {
            url: t.url.clone(),
            filename: t.custom_name.then(|| t.name.clone()),
            folder: some(&t.subfolder),
            note: some(&t.note),
            categories: t.tags.iter().filter_map(|id| categories.iter().find(|c| &c.id == id)).map(|c| c.name.clone()).collect(),
            page_url: t.page_url.clone(),
            headers: public(&t.headers),
        })
        .collect();
    let file = ListFile { format: FORMAT.into(), version: VERSION, downloads };
    serde_json::to_string_pretty(&file).expect("a list serializes")
}

/// The links in a list file, whichever kind it is.
pub fn read(text: &str, categories: &[Category]) -> Result<Vec<AddItem>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let items = if text.trim_start().starts_with('{') {
        from_json(text, categories)?
    } else if text.lines().any(|l| l.trim() == "<") {
        from_ef2(text)
    } else {
        parse_url_list(text).into_iter().map(AddItem::url).collect()
    };
    if items.is_empty() {
        return Err("no links found: expected one link per line, a zoo-downloader list, or an IDM .ef2 file".into());
    }
    Ok(items)
}

fn from_json(text: &str, categories: &[Category]) -> Result<Vec<AddItem>, String> {
    let file: ListFile = serde_json::from_str(text).map_err(|e| format!("not a download list: {e}"))?;
    if file.format != FORMAT {
        return Err(format!("not a download list (format {:?})", file.format));
    }
    let item = |e: Entry| {
        let tags: Vec<String> = e
            .categories
            .iter()
            .filter_map(|name| categories.iter().find(|c| c.name.eq_ignore_ascii_case(name.trim())))
            .map(|c| c.id.clone())
            .collect();
        AddItem {
            url: e.url,
            filename: e.filename.as_deref().and_then(some),
            headers: e.headers,
            page_url: e.page_url,
            folder: e.folder.as_deref().and_then(some),
            note: e.note.as_deref().and_then(some),
            // No known category: the rules decide, as for any new link.
            tags: Some(tags).filter(|t| !t.is_empty()),
            code: None,
        }
    };
    Ok(file.downloads.into_iter().filter(|e| linkable(&e.url)).map(item).collect())
}

fn linkable(url: &str) -> bool {
    !parse_url_list(url).is_empty()
}

/// IDM's export: each link in a block between `<` and `>` lines, its URL first, then
/// `name: value` lines (`referer`, `User-Agent`, `cookie`, ...). Links IDM would POST are
/// left out: a GET gets something else.
fn from_ef2(text: &str) -> Vec<AddItem> {
    let mut items = Vec::new();
    let mut block: Option<Vec<&str>> = None;
    for line in text.lines().map(str::trim) {
        match line {
            "<" => block = Some(Vec::new()),
            ">" => items.extend(block.take().and_then(|lines| ef2_item(&lines))),
            "" => {}
            _ => block.iter_mut().for_each(|b| b.push(line)),
        }
    }
    items
}

fn ef2_item(lines: &[&str]) -> Option<AddItem> {
    let (url, fields) = lines.split_first()?;
    if !linkable(url) {
        return None;
    }
    let mut item = AddItem::url(url.to_string());
    for (name, value) in fields.iter().filter_map(|f| f.split_once(':')) {
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match name.trim().to_ascii_lowercase().as_str() {
            "referer" => item.headers.push(("Referer".into(), value.into())),
            "user-agent" => item.headers.push(("User-Agent".into(), value.into())),
            "cookie" => item.headers.push(("Cookie".into(), value.into())),
            "filename" => item.filename = some(value),
            "postdata" => return None,
            _ => {}
        }
    }
    Some(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(url: &str) -> Task {
        serde_json::from_value(serde_json::json!({
            "id": zoo_core::TaskId::new(), "url": url, "name": "a.zip", "customName": false,
            "dir": "/d", "headers": [], "finalPath": null, "state": "queued", "phase": null, "error": null,
            "downloaded": 0, "total": null, "speed": 0, "createdAt": "2026-12-22T00:00:00Z",
            "startedAt": null, "finishedAt": null, "scheduledAt": null, "retryCount": 0,
            "nextRetryAt": null, "rev": 0, "order": 1.0
        }))
        .unwrap()
    }

    fn category(id: &str, name: &str) -> Category {
        serde_json::from_value(serde_json::json!({ "id": id, "name": name, "match": "any", "rules": [] })).unwrap()
    }

    #[test]
    fn a_list_goes_out_without_the_users_credentials_and_comes_back() {
        let mut t = task("https://x.example/a.zip");
        t.name = "mine.zip".into();
        t.custom_name = true;
        t.subfolder = "set/1".into();
        t.note = "for later".into();
        t.tags = vec!["c1".into(), "gone".into()];
        t.page_url = Some("https://x.example/page".into());
        t.headers = vec![
            ("Referer".into(), "https://x.example/".into()),
            ("Cookie".into(), "sid=secret".into()),
            ("authorization".into(), "Bearer secret".into()),
        ];
        let here = [category("c1", "Videos")];
        let json = to_json(&[t, task("https://x.example/b.zip")], &here);
        assert!(!json.contains("secret"));

        // Another computer: the same category under another id.
        let there = [category("other-id", "videos")];
        let items = read(&json, &there).unwrap();
        assert_eq!(
            items[0],
            AddItem {
                url: "https://x.example/a.zip".into(),
                filename: Some("mine.zip".into()),
                headers: vec![("Referer".into(), "https://x.example/".into())],
                page_url: Some("https://x.example/page".into()),
                folder: Some("set/1".into()),
                note: Some("for later".into()),
                tags: Some(vec!["other-id".into()]),
                code: None,
            }
        );
        // A name the server gave is not pinned.
        assert_eq!(items[1], AddItem::url("https://x.example/b.zip".into()));
    }

    #[test]
    fn plain_text_is_one_link_per_line() {
        let text = to_text(&[task("https://x.example/a"), task("https://x.example/b")]);
        assert_eq!(text, "https://x.example/a\nhttps://x.example/b\n");
        let urls: Vec<String> = read(&text, &[]).unwrap().into_iter().map(|i| i.url).collect();
        assert_eq!(urls, ["https://x.example/a", "https://x.example/b"]);
    }

    #[test]
    fn reads_idm_exports() {
        let ef2 = "<\r\nhttps://x.example/a.zip\r\nreferer: https://x.example/\r\nUser-Agent: Mozilla/5.0\r\n>\r\n\
                   <\r\nhttps://x.example/form\r\npostdata: q=1\r\n>\r\n\
                   <\r\nhttps://x.example/b.zip\r\ncookie: sid=1\r\n>\r\n";
        let items = read(ef2, &[]).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0].headers,
            [("Referer".to_string(), "https://x.example/".to_string()), ("User-Agent".to_string(), "Mozilla/5.0".to_string())]
        );
        assert_eq!(items[1].url, "https://x.example/b.zip");
        assert_eq!(items[1].headers, [("Cookie".to_string(), "sid=1".to_string())]);
    }

    #[test]
    fn other_files_are_refused_with_a_reason() {
        assert!(read("hello", &[]).unwrap_err().contains("no links"));
        assert!(read(r#"{"format":"zoo-downloader-settings","version":1}"#, &[]).is_err());
    }
}
