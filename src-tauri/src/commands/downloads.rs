//! Download commands: thin calls into `zoo_core::DownloadManager`.

use crate::commands::error::{CmdResult, CommandError};
use crate::commands::settings::SettingsState;
use crate::downloads::Downloads;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use zoo_core::{AddRequest, SegmentMap, StartMode, Task, TaskId, TaskUpdate};

fn task_id(id: &str) -> CmdResult<TaskId> {
    Ok(id.parse()?)
}

/// `dir` if given (a full path; created if missing), else the default download directory.
async fn target_dir(dir: Option<String>, settings: &SettingsState) -> CmdResult<PathBuf> {
    let dir = match dir.filter(|d| !d.trim().is_empty()) {
        // A relative path would land wherever the app happens to run.
        Some(d) if !Path::new(d.trim()).is_absolute() => {
            return Err(CommandError::new("invalid", format!("download folder must be a full path: {d}")));
        }
        Some(d) => PathBuf::from(d.trim()),
        None => settings.settings.lock().await.default_download_dir.clone(),
    };
    ensure_dir(&dir)?;
    Ok(dir)
}

fn ensure_dir(dir: &Path) -> CmdResult<()> {
    std::fs::create_dir_all(dir)
        .map_err(|e| CommandError::new("io", format!("cannot use download folder {}: {e}", dir.display())))
}

#[tauri::command]
pub async fn downloads_add(
    url: String,
    filename: Option<String>,
    dir: Option<String>,
    start: StartMode,
    headers: Option<Vec<(String, String)>>,
    tags: Option<Vec<String>>,
    folder: Option<String>,
    answers: Option<BTreeMap<String, String>>,
    note: Option<String>,
    page_url: Option<String>,
    downloads: State<'_, Downloads>,
    settings: State<'_, SettingsState>,
) -> CmdResult<Task> {
    // The core puts the file in its category's folder, then the share's folders (`naming::place`).
    let req = AddRequest {
        url,
        filename,
        dir: target_dir(dir, &settings).await?,
        subfolder: folder.unwrap_or_default(),
        start,
        headers: headers.unwrap_or_default(),
        tags,
        answers: answers.unwrap_or_default(),
        note: note.unwrap_or_default(),
        page_url,
    };
    Ok(downloads.manager.add(req).await?)
}

/// A download from the browser extension or the local API, started at once; `dir` as in
/// `downloads_add`.
#[allow(clippy::too_many_arguments)]
pub async fn add_now(
    downloads: &Downloads,
    settings: &SettingsState,
    url: String,
    filename: Option<String>,
    dir: Option<String>,
    headers: Vec<(String, String)>,
    answers: BTreeMap<String, String>,
    page_url: Option<String>,
) -> CmdResult<Task> {
    let dir = target_dir(dir, settings).await?;
    let req = AddRequest { url, filename, dir, subfolder: String::new(), start: StartMode::Now, headers, tags: None, answers, note: String::new(), page_url };
    Ok(downloads.manager.add(req).await?)
}

/// The categories a download would get from the rules (to pre-fill the add window).
#[tauri::command]
pub async fn categories_match(url: String, filename: Option<String>, settings: State<'_, SettingsState>) -> CmdResult<Vec<String>> {
    let categories = settings.settings.lock().await.categories.clone();
    let name = zoo_core::naming::filename_for(filename.as_deref(), &url);
    Ok(zoo_core::Classifier::new(&categories)?.tags(&url, &name))
}

#[tauri::command]
pub async fn downloads_list(downloads: State<'_, Downloads>) -> CmdResult<Vec<Task>> {
    Ok(downloads.manager.list().await?)
}

#[tauri::command]
pub async fn downloads_pause(id: String, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.pause(task_id(&id)?).await?)
}

#[tauri::command]
pub async fn downloads_resume(id: String, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.resume(task_id(&id)?).await?)
}

#[tauri::command]
pub async fn downloads_cancel(id: String, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.cancel(task_id(&id)?).await?)
}

#[tauri::command]
pub async fn downloads_retry(id: String, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.retry(task_id(&id)?).await?)
}

/// Discard the partial data and download from the start.
#[tauri::command]
pub async fn downloads_restart(id: String, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.restart(task_id(&id)?).await?)
}

/// Change the URL or headers of a task that is not running.
#[tauri::command]
pub async fn downloads_update(id: String, update: TaskUpdate, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.update(task_id(&id)?, update).await?)
}

/// The user's note, in any state; empty removes it.
#[tauri::command]
pub async fn downloads_set_note(id: String, note: String, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.set_note(task_id(&id)?, note).await?)
}

/// The download's own limit in bytes per second, besides the overall one; `None` for none.
/// `unlimited_when_away`: lifted while the user is away from the computer.
#[tauri::command]
pub async fn downloads_set_speed_limit(
    id: String,
    speed_limit: Option<u64>,
    unlimited_when_away: bool,
    downloads: State<'_, Downloads>,
) -> CmdResult<Task> {
    Ok(downloads.manager.set_speed_limit(task_id(&id)?, speed_limit, unlimited_when_away).await?)
}

#[tauri::command]
pub async fn downloads_set_tags(id: String, tags: Vec<String>, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.set_tags(task_id(&id)?, tags).await?)
}

/// Removing discards a partial download; `delete_file` also deletes a finished one's file (gone
/// already is fine): to the recycle bin unless the settings say otherwise or `permanent`. A
/// drive without a recycle bin fails with `noTrash` and removes nothing, so the user can be asked.
#[tauri::command]
pub async fn downloads_remove(
    id: String,
    delete_file: Option<bool>,
    permanent: Option<bool>,
    downloads: State<'_, Downloads>,
    settings: State<'_, SettingsState>,
) -> CmdResult<()> {
    remove(&downloads, &settings, &id, delete_file == Some(true), permanent == Some(true)).await
}

/// `downloads_remove`, also for the local API.
pub async fn remove(downloads: &Downloads, settings: &SettingsState, id: &str, delete_file: bool, permanent: bool) -> CmdResult<()> {
    let task_id = task_id(id)?;
    let task = downloads.manager.list().await?.into_iter().find(|t| t.id == task_id).ok_or(zoo_core::CoreError::NotFound)?;
    let file = task.final_path.clone().filter(|path| delete_file && path.is_file());
    if let Some(path) = &file {
        let (to_trash, categories) = {
            let s = settings.settings.lock().await;
            (s.delete_to_trash && !permanent, s.engine_config().categories)
        };
        if to_trash {
            trash::delete(path).map_err(|e| {
                CommandError::new("noTrash", format!("cannot move {} to the recycle bin: {e}", path.display()))
            })?;
        } else {
            std::fs::remove_file(path).map_err(|e| CommandError::new("io", format!("cannot delete {}: {e}", path.display())))?;
        }
        remove_empty_folders(&task, path, &categories);
    }
    downloads.manager.remove(task_id).await?;
    Ok(())
}

/// After deleting `file`: the folders the app made for it (a category's, a share's) go too
/// once empty, up to the folder the download was added with. A full category path is the
/// user's own folder: only the share's folders inside it go.
fn remove_empty_folders(task: &Task, file: &Path, categories: &zoo_core::Classifier) {
    if task.base_dir.as_os_str().is_empty() {
        return;
    }
    let Some(parent) = file.parent() else { return };
    let category_root = zoo_core::naming::place(&task.base_dir, categories.folder(&task.tags), "");
    let stop = if parent.starts_with(&task.base_dir) { task.base_dir.as_path() } else { category_root.as_path() };
    for dir in parent.ancestors().take_while(|d| *d != stop && d.starts_with(stop)) {
        // Fails, and stops, at the first folder that is not empty.
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(base: &Path, tags: &[&str]) -> Task {
        let mut t: Task = serde_json::from_value(serde_json::json!({
            "id": TaskId::new(), "url": "https://example.com/a", "name": "a", "dir": base,
            "finalPath": null, "state": "completed", "error": null, "downloaded": 0, "total": null,
            "createdAt": "2026-01-01T00:00:00Z", "startedAt": null, "finishedAt": null,
            "scheduledAt": null, "retryCount": 0, "nextRetryAt": null
        }))
        .unwrap();
        t.base_dir = base.to_path_buf();
        t.tags = tags.iter().map(|s| s.to_string()).collect();
        t
    }

    #[test]
    fn empty_folders_the_app_made_go_with_the_file() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("dl");
        let own = root.path().join("own");
        let categories = zoo_core::Classifier::new(&[
            zoo_core::Category { id: "v".into(), name: "v".into(), matching: zoo_core::category::Matching::Any, rules: vec![], folder: "Videos".into() },
            zoo_core::Category { id: "o".into(), name: "o".into(), matching: zoo_core::category::Matching::Any, rules: vec![], folder: own.to_string_lossy().into() },
        ])
        .unwrap();

        // In a category folder inside the download folder, with a share's folders.
        let deep = base.join("Videos").join("share").join("sub");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(base.join("keep.txt"), "").unwrap();
        remove_empty_folders(&task(&base, &["v"]), &deep.join("a"), &categories);
        assert!(!base.join("Videos").exists());
        assert!(base.join("keep.txt").exists(), "the download folder stays");

        // A folder with something else in it stays, and so do the ones above it.
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(base.join("Videos").join("other"), "").unwrap();
        remove_empty_folders(&task(&base, &["v"]), &deep.join("a"), &categories);
        assert!(!base.join("Videos").join("share").exists());
        assert!(base.join("Videos").join("other").exists());

        // A full category path: the user's folder stays even when empty.
        let in_own = own.join("share");
        std::fs::create_dir_all(&in_own).unwrap();
        remove_empty_folders(&task(&base, &["o"]), &in_own.join("a"), &categories);
        assert!(!in_own.exists());
        assert!(own.is_dir());
    }
}

/// Open the download's page so the user can start it in the browser again; the extension's
/// next link for the same file replaces the expired one (`refresh_link`).
#[tauri::command]
pub async fn downloads_refresh_link(
    id: String,
    app: AppHandle,
    downloads: State<'_, Downloads>,
    waiting: State<'_, crate::refresh_link::Waiting>,
) -> CmdResult<()> {
    let id = task_id(&id)?;
    let task = downloads.manager.list().await?.into_iter().find(|t| t.id == id);
    let Some(task) = task.filter(crate::refresh_link::can_refresh) else {
        return Err(CommandError::new("invalid", "this download cannot get a new link from its page"));
    };
    let page = task.page_url.clone().unwrap_or_default();
    // Only web pages: the page URL came from the browser, but is opened by the system.
    if !(page.starts_with("https://") || page.starts_with("http://")) {
        return Err(CommandError::new("invalid", "the download's page is not a web page"));
    }
    waiting.wait(&task, std::time::Instant::now());
    app.opener()
        .open_url(&page, None::<&str>)
        .map_err(|e| CommandError::new("io", format!("cannot open the page: {e}")))
}

/// Save the downloads `ids` (all of them when empty), in list order, to `path`: one link per
/// line for a `.txt` file, else the app's JSON list (`download_list`). Returns how many.
#[tauri::command]
pub async fn downloads_export(
    ids: Vec<String>,
    path: String,
    downloads: State<'_, Downloads>,
    settings: State<'_, SettingsState>,
) -> CmdResult<usize> {
    let wanted = ids.iter().map(|id| task_id(id)).collect::<CmdResult<Vec<_>>>()?;
    let mut tasks = downloads.manager.list().await?;
    if !wanted.is_empty() {
        tasks.retain(|t| wanted.contains(&t.id));
    }
    tasks.sort_by(|a, b| a.order.total_cmp(&b.order));
    let text = if Path::new(&path).extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")) {
        crate::download_list::to_text(&tasks)
    } else {
        crate::download_list::to_json(&tasks, &settings.settings.lock().await.categories)
    };
    std::fs::write(&path, text).map_err(|e| CommandError::new("io", format!("cannot write {path}: {e}")))?;
    Ok(tasks.len())
}

/// Remove finished downloads whose file is gone (moved or deleted outside the app); never
/// touches a file. Returns the removed ids.
#[tauri::command]
pub async fn downloads_remove_missing(downloads: State<'_, Downloads>) -> CmdResult<Vec<TaskId>> {
    let missing: Vec<TaskId> = downloads
        .manager
        .list()
        .await?
        .into_iter()
        .filter(|t| t.state == zoo_core::TaskState::Completed && !t.final_path.as_deref().is_some_and(Path::is_file))
        .map(|t| t.id)
        .collect();
    for id in &missing {
        downloads.manager.remove(*id).await?;
    }
    Ok(missing)
}

/// Open a finished download with its default app.
#[tauri::command]
pub async fn downloads_open_file(id: String, app: AppHandle, downloads: State<'_, Downloads>) -> CmdResult<()> {
    let path = finished_file(&downloads, &id).await?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| CommandError::new("io", format!("cannot open {}: {e}", path.display())))
}

/// Show a finished download in its folder, selected.
#[tauri::command]
pub async fn downloads_show_in_folder(id: String, app: AppHandle, downloads: State<'_, Downloads>) -> CmdResult<()> {
    let path = finished_file(&downloads, &id).await?;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| CommandError::new("io", format!("cannot show {}: {e}", path.display())))
}

/// The file a finished task wrote, if it is still there. Only these paths are opened: the page
/// never names a path itself.
async fn finished_file(downloads: &Downloads, id: &str) -> CmdResult<PathBuf> {
    let id = task_id(id)?;
    let task = downloads.manager.list().await?.into_iter().find(|t| t.id == id);
    task.and_then(|t| t.final_path)
        .filter(|path| path.is_file())
        .ok_or_else(|| CommandError::new("notFound", "the downloaded file is not there any more"))
}

/// The folder the task's category puts it in, when it is somewhere else (a finished download
/// stays put until `downloads_relocate`).
#[tauri::command]
pub async fn downloads_relocation(id: String, downloads: State<'_, Downloads>) -> CmdResult<Option<PathBuf>> {
    Ok(downloads.manager.relocation(task_id(&id)?).await?)
}

/// Move a task that is not running, with its file, to its category's folder.
#[tauri::command]
pub async fn downloads_relocate(id: String, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    Ok(downloads.manager.relocate(task_id(&id)?).await?)
}

/// Move a task in front of `before` (or to the end); queued tasks start in list order.
#[tauri::command]
pub async fn downloads_move(id: String, before: Option<String>, downloads: State<'_, Downloads>) -> CmdResult<Task> {
    let before = before.as_deref().map(task_id).transpose()?;
    Ok(downloads.manager.move_before(task_id(&id)?, before).await?)
}

#[tauri::command]
pub async fn downloads_pause_all(downloads: State<'_, Downloads>) -> CmdResult<Vec<Task>> {
    Ok(downloads.manager.pause_all().await?)
}

#[tauri::command]
pub async fn downloads_resume_all(downloads: State<'_, Downloads>) -> CmdResult<Vec<Task>> {
    Ok(downloads.manager.resume_all().await?)
}

#[tauri::command]
pub async fn downloads_clear_finished(downloads: State<'_, Downloads>) -> CmdResult<Vec<TaskId>> {
    Ok(downloads.manager.clear_finished().await?)
}

/// Done and in-flight byte ranges, for the segment view (polled while it is open).
#[tauri::command]
pub async fn downloads_segments(id: String, downloads: State<'_, Downloads>) -> CmdResult<SegmentMap> {
    Ok(downloads.manager.segments(task_id(&id)?).await?)
}


