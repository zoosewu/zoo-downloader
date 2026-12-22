//! 「重新取得下載連結」(docs/architecture/features-2026-12.md): a download whose link expired
//! gets a fresh one from its page. The app opens the page; the user starts the download in the
//! browser again, and the extension's next link with the same file name or size replaces the
//! task's link instead of becoming a new download.

use crate::downloads::Downloads;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use zoo_core::{CoreError, Task, TaskId, TaskState, TaskUpdate};

/// How long a task waits for its new link; after that, links from the browser are new downloads.
const WAIT: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct Waiting(Mutex<Vec<Wait>>);

struct Wait {
    id: TaskId,
    name: String,
    total: Option<u64>,
    until: Instant,
}

impl Waiting {
    pub fn wait(&self, task: &Task, now: Instant) {
        let mut all = self.0.lock().unwrap();
        all.retain(|w| w.id != task.id);
        all.push(Wait { id: task.id, name: task.name.clone(), total: task.total, until: now + WAIT });
    }

    /// The task waiting for a file named `name` or of `size` bytes, no longer waiting.
    pub fn take(&self, name: Option<&str>, size: Option<u64>, now: Instant) -> Option<TaskId> {
        let mut all = self.0.lock().unwrap();
        all.retain(|w| w.until > now);
        let same_name = |w: &Wait| name.is_some_and(|n| n.eq_ignore_ascii_case(&w.name));
        let same_size = |w: &Wait| size.is_some() && size == w.total;
        let at = all.iter().position(|w| same_name(w) || same_size(w))?;
        Some(all.remove(at).id)
    }
}

/// Whether the user can ask for a new link: the page is known, no module makes the links
/// (it gets fresh ones itself), and the task is neither done nor running.
pub fn can_refresh(task: &Task) -> bool {
    task.page_url.is_some()
        && task.module.is_none()
        && !matches!(task.state, TaskState::Completed | TaskState::Running)
}

/// Give task `id` the browser's new link and headers, and start it again.
pub async fn apply(downloads: &Downloads, id: TaskId, url: String, headers: Vec<(String, String)>) -> Result<Task, CoreError> {
    let manager = &downloads.manager;
    let task = manager.update(id, TaskUpdate { url: Some(url), headers: Some(headers) }).await?;
    match task.state {
        TaskState::Paused => manager.resume(id).await,
        TaskState::Failed | TaskState::Cancelled => manager.retry(id).await,
        _ => Ok(task),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(name: &str, total: Option<u64>) -> Task {
        let mut task: Task = serde_json::from_value(serde_json::json!({
            "id": TaskId::new(), "url": "https://example.com/f", "name": name, "customName": false,
            "dir": "/d", "headers": [], "finalPath": null, "state": "failed", "phase": null, "error": null,
            "downloaded": 0, "total": null, "speed": 0, "createdAt": "2026-12-22T00:00:00Z",
            "startedAt": null, "finishedAt": null, "scheduledAt": null, "retryCount": 0,
            "nextRetryAt": null, "rev": 0, "order": 1.0
        }))
        .unwrap();
        task.total = total;
        task
    }

    #[test]
    fn a_link_with_the_same_name_or_size_goes_to_the_waiting_task_once() {
        let (waiting, now) = (Waiting::default(), Instant::now());
        let (a, b) = (task("Movie.mkv", Some(100)), task("other.zip", Some(200)));
        waiting.wait(&a, now);
        waiting.wait(&b, now);
        assert_eq!(waiting.take(Some("unrelated.bin"), Some(1), now), None);
        assert_eq!(waiting.take(Some("movie.MKV"), None, now), Some(a.id));
        assert_eq!(waiting.take(Some("movie.mkv"), None, now), None, "taken once");
        // A renamed file (the site added a suffix) still matches by size.
        assert_eq!(waiting.take(Some("other (1).zip"), Some(200), now), Some(b.id));
    }

    #[test]
    fn stops_waiting_after_two_minutes() {
        let (waiting, now) = (Waiting::default(), Instant::now());
        let a = task("a.bin", None);
        waiting.wait(&a, now);
        assert_eq!(waiting.take(Some("a.bin"), None, now + WAIT), None);
    }

    #[test]
    fn an_unknown_size_never_matches_by_size() {
        let (waiting, now) = (Waiting::default(), Instant::now());
        waiting.wait(&task("a.bin", None), now);
        assert_eq!(waiting.take(Some("b.bin"), None, now), None);
    }
}
