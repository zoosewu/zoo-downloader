//! `zoo-downloader-cli mcp`: a Model Context Protocol server on stdin/stdout (JSON-RPC 2.0,
//! one message per line). Its tools list, add, pause, resume and remove downloads; nothing
//! here changes settings. Each tool call is one request to the app.

use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use zoo_native_host::{AddDownload, Removal, Request, Response, Targets};

/// Protocol versions this server speaks, newest first. The tools use nothing that differs
/// between them.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Serve until stdin closes. `call` sends one request to the app.
pub fn serve(input: impl BufRead, mut output: impl Write, call: impl Fn(Request) -> Response) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = reply(&line, &call) {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// The answer to one message; none for a notification.
fn reply(line: &str, call: &impl Fn(Request) -> Response) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(message) => message,
        Err(e) => return Some(error(Value::Null, -32700, &format!("parse error: {e}"))),
    };
    let id = message.get("id")?.clone();
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match message.get("method").and_then(Value::as_str) {
        Some("initialize") => Ok(initialize(&params)),
        Some("ping") => Ok(json!({})),
        Some("tools/list") => Ok(json!({ "tools": tools() })),
        Some("tools/call") => call_tool(&params, call),
        Some(method) => Err((-32601, format!("unknown method: {method}"))),
        None => Err((-32600, "no method".to_string())),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => error(id, code, &message),
    })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked.filter(|v| VERSIONS.contains(v)).unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "zoo-downloader", "version": env!("CARGO_PKG_VERSION") },
        "instructions": "Controls the downloads of Zoo Downloader, a download manager running on this computer. \
            Downloads are identified by the ids list_downloads returns.",
    })
}

fn tools() -> Value {
    let ids = json!({ "type": "array", "items": { "type": "string" }, "description": "Download ids from list_downloads." });
    let targets = json!({
        "type": "object",
        "properties": { "ids": ids, "all": { "type": "boolean", "description": "Every download instead of ids." } },
    });
    json!([
        {
            "name": "list_downloads",
            "description": "List every download: id, name, url, state (scheduled, queued, running, paused, completed, failed, cancelled), bytes downloaded, total size, speed in bytes per second, file path and error.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "add_download",
            "description": "Download a URL. One file starts at once; a shared folder opens the app's add window for the user to pick its files.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "filename": { "type": "string", "description": "Save as this name instead of the one the site gives." },
                    "dir": { "type": "string", "description": "Full path of the folder to save in; the app's download folder if left out." },
                    "ask": { "type": "boolean", "description": "Open the add window so the user checks it first." },
                },
                "required": ["url"],
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false },
        },
        {
            "name": "pause_downloads",
            "description": "Pause downloads.",
            "inputSchema": targets,
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true },
        },
        {
            "name": "resume_downloads",
            "description": "Resume paused or failed downloads.",
            "inputSchema": targets,
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true },
        },
        {
            "name": "remove_downloads",
            "description": "Remove downloads from the list. With delete_file the finished files are deleted too (to the recycle bin unless the app is set otherwise).",
            "inputSchema": {
                "type": "object",
                "properties": { "ids": ids, "delete_file": { "type": "boolean" } },
                "required": ["ids"],
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": true },
        },
    ])
}

fn call_tool(params: &Value, call: &impl Fn(Request) -> Response) -> Result<Value, (i64, String)> {
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let text = |key: &str| args.get(key).and_then(Value::as_str).map(str::to_string);
    let flag = |key: &str| args.get(key).and_then(Value::as_bool).unwrap_or(false);
    let ids = || -> Vec<String> {
        args.get("ids").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
    };
    let request = match params.get("name").and_then(Value::as_str) {
        Some("list_downloads") => Request::List,
        Some("add_download") => {
            let url = text("url").ok_or((-32602, "url is required".to_string()))?;
            let ask = flag("ask");
            Request::Add(AddDownload { url, filename: text("filename"), dir: text("dir"), ask, direct: !ask, ..Default::default() })
        }
        Some("pause_downloads") => Request::Pause(Targets { ids: ids(), all: flag("all") }),
        Some("resume_downloads") => Request::Resume(Targets { ids: ids(), all: flag("all") }),
        Some("remove_downloads") => Request::Remove(Removal { ids: ids(), delete_file: flag("delete_file") }),
        name => return Err((-32602, format!("unknown tool: {}", name.unwrap_or("(none)")))),
    };
    let added = matches!(request, Request::Add(_));
    let answer = call(request);
    let content = if !answer.ok {
        answer.message.clone().unwrap_or_else(|| "failed".into())
    } else if added {
        match (&answer.id, &answer.name) {
            (Some(id), Some(name)) => format!("Started {name} (id {id})."),
            _ => "Opened the add window in Zoo Downloader; the user picks the files there.".into(),
        }
    } else {
        serde_json::to_string(&answer.downloads.unwrap_or_default()).expect("downloads always serialize")
    };
    Ok(json!({ "content": [{ "type": "text", "text": content }], "isError": !answer.ok }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use zoo_native_host::{Download, ErrorCode};

    fn download() -> Download {
        Download {
            id: "1".into(),
            name: "a.zip".into(),
            url: "https://a/a.zip".into(),
            state: "paused".into(),
            downloaded: 1,
            total: Some(2),
            speed: 0,
            path: "D:/a.zip".into(),
            error: None,
        }
    }

    /// Run `messages` through the server; returns its answers and the requests the app got.
    fn session(messages: &[Value], answer: impl Fn(&Request) -> Response) -> (Vec<Value>, Vec<Request>) {
        let input = messages.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
        let seen = RefCell::new(Vec::new());
        let mut output = Vec::new();
        serve(input.as_bytes(), &mut output, |req| {
            let reply = answer(&req);
            seen.borrow_mut().push(req);
            reply
        })
        .unwrap();
        let answers = String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        (answers, seen.into_inner())
    }

    fn call(id: u64, name: &str, arguments: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
    }

    #[test]
    fn handshake_and_tool_list() {
        let (answers, seen) = session(
            &[
                json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } }),
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
                json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" }),
            ],
            |_| unreachable!("no tool was called"),
        );
        assert!(seen.is_empty());
        assert_eq!(answers.len(), 3, "the notification gets no answer");
        assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(answers[0]["result"]["capabilities"], json!({ "tools": {} }));
        let names: Vec<&str> = answers[1]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["list_downloads", "add_download", "pause_downloads", "resume_downloads", "remove_downloads"]);
        assert_eq!(answers[2], json!({ "jsonrpc": "2.0", "id": 3, "result": {} }));
    }

    #[test]
    fn an_unknown_protocol_version_gets_the_newest() {
        let (answers, _) = session(&[json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "1999-01-01" } })], |_| unreachable!());
        assert_eq!(answers[0]["result"]["protocolVersion"], VERSIONS[0]);
    }

    #[test]
    fn tools_become_requests() {
        let (answers, seen) = session(
            &[
                call(1, "list_downloads", json!({})),
                call(2, "add_download", json!({ "url": "https://a/a.zip", "dir": "D:\\dl" })),
                call(3, "add_download", json!({ "url": "https://a/s/1", "ask": true })),
                call(4, "pause_downloads", json!({ "all": true })),
                call(5, "remove_downloads", json!({ "ids": ["1"], "delete_file": true })),
            ],
            |req| match req {
                Request::List | Request::Pause(_) => Response::downloads(vec![download()]),
                Request::Add(AddDownload { ask: false, .. }) => Response { id: Some("1".into()), ..Response::ok(Some("a.zip".into())) },
                _ => Response::ok(None),
            },
        );
        assert_eq!(
            seen,
            [
                Request::List,
                Request::Add(AddDownload { url: "https://a/a.zip".into(), dir: Some("D:\\dl".into()), direct: true, ..Default::default() }),
                Request::Add(AddDownload { url: "https://a/s/1".into(), ask: true, ..Default::default() }),
                Request::Pause(Targets { ids: vec![], all: true }),
                Request::Remove(Removal { ids: vec!["1".into()], delete_file: true }),
            ]
        );
        let text = |i: usize| answers[i]["result"]["content"][0]["text"].as_str().unwrap().to_string();
        let listed: Vec<Download> = serde_json::from_str(&text(0)).unwrap();
        assert_eq!(listed, [download()]);
        assert_eq!(text(1), "Started a.zip (id 1).");
        assert!(text(2).contains("add window"));
        assert!(answers.iter().all(|a| a["result"]["isError"] == false));
    }

    #[test]
    fn failures_are_tool_errors_and_bad_calls_are_protocol_errors() {
        let (answers, _) = session(
            &[
                call(1, "resume_downloads", json!({ "ids": ["x"] })),
                call(2, "rename_download", json!({})),
                call(3, "add_download", json!({})),
                json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/list" }),
            ],
            |_| Response::error(ErrorCode::NotFound, "x: task not found"),
        );
        assert_eq!(answers[0]["result"]["isError"], true);
        assert_eq!(answers[0]["result"]["content"][0]["text"], "x: task not found");
        assert_eq!(answers[1]["error"]["code"], -32602);
        assert_eq!(answers[2]["error"]["code"], -32602);
        assert_eq!(answers[3]["error"]["code"], -32601);
    }

    #[test]
    fn a_broken_line_is_a_parse_error() {
        let mut output = Vec::new();
        serve("not json\n".as_bytes(), &mut output, |_| unreachable!()).unwrap();
        let answer: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(answer["error"]["code"], -32700);
        assert_eq!(answer["id"], Value::Null);
    }
}
