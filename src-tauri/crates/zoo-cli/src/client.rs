//! One request to the app over its local socket (`zoo_native_host::host::Bridge`).

use serde_json::Value;
use std::io::BufReader;
use zoo_native_host::host::{next_line, Bridge};
use zoo_native_host::{ErrorCode, Request, Response, PROTOCOL_VERSION};

/// The request as one JSON value, with the protocol version.
pub fn encode(request: &Request) -> Value {
    let mut value = serde_json::to_value(request).expect("a request always serializes");
    value["v"] = PROTOCOL_VERSION.into();
    value
}

/// Send `request` and return the app's answer; a failure to reach the app is an error answer
/// too, so callers only look at `ok`.
pub fn send(bridge: &Bridge, request: &Request) -> Response {
    let line = bridge.forward(encode(request).to_string().as_bytes());
    let answer = serde_json::from_str(&line).unwrap_or_else(|e| Response::error(ErrorCode::Internal, format!("bad answer from Zoo Downloader: {e}")));
    explained(answer)
}

/// Open an `events` stream: the lines after the `ok` answer.
pub fn events(bridge: &Bridge) -> Result<impl Iterator<Item = std::io::Result<String>>, String> {
    let mut answers: BufReader<_> = bridge.open(&encode(&Request::Events)).map_err(|line| message(&line))?;
    let first = next_line(&mut answers).map_err(|e| format!("no answer from Zoo Downloader: {e}"))?;
    let answer: Response = serde_json::from_str(&first).map_err(|e| format!("bad answer from Zoo Downloader: {e}"))?;
    let answer = explained(answer);
    if !answer.ok {
        return Err(answer.message.unwrap_or_default());
    }
    Ok(std::iter::from_fn(move || match next_line(&mut answers) {
        Ok(line) => Some(Ok(line)),
        // The app quit.
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => None,
        Err(e) => Some(Err(e)),
    }))
}

fn message(line: &str) -> String {
    serde_json::from_str::<Response>(line).ok().and_then(|r| explained(r).message).unwrap_or_else(|| line.to_string())
}

/// An app older than this program answers the new requests with `unsupportedVersion`.
fn explained(mut answer: Response) -> Response {
    if answer.code == Some(ErrorCode::UnsupportedVersion) {
        answer.message = Some("Zoo Downloader is too old for this command; update the app".into());
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use zoo_native_host::Targets;

    #[test]
    fn requests_carry_the_protocol_version() {
        let value = encode(&Request::Pause(Targets { ids: vec![], all: true }));
        assert_eq!(value, serde_json::json!({ "v": PROTOCOL_VERSION, "type": "pause", "all": true }));
        assert_eq!(zoo_native_host::parse_request(&value.to_string()), Ok(Request::Pause(Targets { ids: vec![], all: true })));
    }

    #[test]
    fn an_old_app_is_named_as_the_problem() {
        let answer = explained(Response::error(ErrorCode::UnsupportedVersion, "protocol version 2 is not supported (expected 1)"));
        assert!(answer.message.unwrap().contains("too old"));
    }
}
