//! Clipboard monitoring, pushed instead of polled: the OS reports each clipboard change
//! (WM_CLIPBOARDUPDATE on Windows) and a copied link reaches the frontend as one event.
//! The clipboard is read only while monitoring is enabled in settings, and only a single
//! http(s) link is ever sent.

use std::time::{Duration, Instant};

use crate::commands::settings::SettingsState;
use clipboard_rs::{Clipboard, ClipboardContext, ClipboardHandler, ClipboardWatcher, ClipboardWatcherContext, ContentFormat};
use tauri::{AppHandle, Emitter, Manager};

pub const CLIPBOARD_LINK_EVENT: &str = "clipboard-link";

/// What the app itself last put on the clipboard (`clipboard_copy`): not a link to offer.
#[derive(Default)]
pub struct OwnCopy(pub std::sync::Mutex<Option<String>>);

/// One copy often changes the clipboard more than once: a site's copy button that writes it
/// twice, clipboard history, a remote desktop or another device syncing it back.
const SAME_COPY: Duration = Duration::from_secs(2);

/// The last copied link and when it was last seen.
#[derive(Default)]
struct LastLink(Option<(String, Instant)>);

impl LastLink {
    /// Whether `link` is a new copy, not the one just seen again.
    fn is_new(&mut self, link: &str, now: Instant) -> bool {
        let same = self.0.as_ref().is_some_and(|(last, at)| last == link && now.duration_since(*at) < SAME_COPY);
        self.0 = Some((link.to_string(), now));
        !same
    }
}

struct Forward {
    app: AppHandle,
    clipboard: ClipboardContext,
    last: LastLink,
}

impl ClipboardHandler for Forward {
    fn on_clipboard_change(&mut self) {
        // Runs on the watcher's own thread, outside the async runtime.
        if !self.app.state::<SettingsState>().settings.blocking_lock().enable_clipboard_monitoring {
            return;
        }
        let Some(text) = self.read_text() else { return };
        let own = self.app.state::<OwnCopy>().0.lock().unwrap().take().is_some_and(|own| own == text);
        let Some(link) = link(&text) else { return };
        // Own copies count as seen too: they can be reported twice as well.
        if !self.last.is_new(&link, Instant::now()) || own {
            return;
        }
        if let Err(e) = self.app.emit(CLIPBOARD_LINK_EVENT, link) {
            log::warn!("failed to emit {CLIPBOARD_LINK_EVENT}: {e}");
        }
    }
}

impl Forward {
    /// The clipboard's text. Right after a change other programs (clipboard history, other
    /// watchers) often have the clipboard open, and a read then fails; retry briefly so a
    /// copied link is not missed.
    fn read_text(&self) -> Option<String> {
        for attempt in 0..10 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(30));
            }
            match self.clipboard.get_text() {
                Ok(text) => return Some(text),
                // No text on the clipboard (an image, files): nothing to retry.
                Err(_) if !self.clipboard.has(ContentFormat::Text) && attempt > 0 => return None,
                Err(_) => {}
            }
        }
        log::warn!("clipboard changed but its text could not be read");
        None
    }
}

pub fn start(app: AppHandle) {
    let spawned = std::thread::Builder::new().name("clipboard-watch".into()).spawn(move || {
        let (clipboard, mut watcher) = match (ClipboardContext::new(), ClipboardWatcherContext::new()) {
            (Ok(c), Ok(w)) => (c, w),
            (Err(e), _) | (_, Err(e)) => {
                log::warn!("clipboard monitoring unavailable: {e}");
                return;
            }
        };
        // Dropping the shutdown handle would stop the watch; keep it for the thread's life.
        let _shutdown = watcher.add_handler(Forward { app, clipboard, last: LastLink::default() }).get_shutdown_channel();
        watcher.start_watch();
    });
    if let Err(e) = spawned {
        log::warn!("clipboard monitoring not started: {e}");
    }
}

/// `text` if it is exactly one http(s) URL (surrounding whitespace ignored).
fn link(text: &str) -> Option<String> {
    let text = text.trim();
    let is_url = text.len() <= 8192
        && !text.contains(char::is_whitespace)
        && ["http://", "https://"].iter().any(|scheme| text.get(..scheme.len()).is_some_and(|p| p.eq_ignore_ascii_case(scheme)));
    is_url.then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_copy_reported_twice_is_one_link() {
        let (mut last, start) = (LastLink::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        assert!(last.is_new("https://a/1", at(0)));
        assert!(!last.is_new("https://a/1", at(5)));
        assert!(!last.is_new("https://a/1", at(1500)));
        assert!(last.is_new("https://a/2", at(1600)), "another link");
        assert!(last.is_new("https://a/1", at(1700)));
        assert!(last.is_new("https://a/1", at(4000)), "copied again later");
    }

    #[test]
    fn only_a_single_http_link_is_sent() {
        assert_eq!(link("  https://a.example/f.zip\n").as_deref(), Some("https://a.example/f.zip"));
        assert_eq!(link("HTTP://A/x").as_deref(), Some("HTTP://A/x"));
        for not in ["", "hello", "ftp://a/x", "see https://a/x", "https://a/x https://b/y", "file:///C:/x"] {
            assert_eq!(link(not), None, "{not:?}");
        }
        assert_eq!(link(&format!("https://a/{}", "x".repeat(9000))), None);
    }
}
