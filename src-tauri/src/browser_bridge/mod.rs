//! The app's local socket (docs/architecture/browser-extension.md, local-api.md): answers the
//! browser extension (through `zoo-native-host`) and `zoo-downloader-cli` on a per-user local
//! socket, and registers the native messaging host with the browsers.

pub mod install;
mod register;

use crate::add_window::{self, AddItem};
use crate::commands::{downloads, error::CommandError, settings::SettingsState, urls};
use crate::site_modules::SiteModules;
use crate::downloads::Downloads;
use interprocess::local_socket::{tokio::Listener, traits::tokio::Listener as _, ListenerOptions, Name};
use std::future::Future;
use std::io;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::broadcast::{self, error::RecvError};
use zoo_core::{Event, Task, TaskId};
use zoo_native_host::{parse_request, AddDownload, Download, ErrorCode, EventLine, Progress, Removal, Request, Response, Targets, MAX_LINE};

pub fn start(app: AppHandle) {
    register::register();
    // The listener needs the Tokio runtime, which Tauri's setup does not run in.
    tauri::async_runtime::spawn(async move {
        #[cfg(unix)]
        let ready = zoo_native_host::socket_dir().and_then(|dir| private_dir(&dir));
        #[cfg(windows)]
        let ready = Ok(());
        let listener = match ready.and_then(|()| zoo_native_host::socket_name()).and_then(listen) {
            Ok(l) => l,
            Err(e) => {
                // Most likely another instance already listens; that one serves the extension.
                log::warn!("browser extension bridge not started: {e}");
                return;
            }
        };
        loop {
            match listener.accept().await {
                Ok(conn) => {
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) = answer(conn, |req| handle(&app, req)).await {
                            log::warn!("browser extension bridge: {e}");
                        }
                    });
                }
                Err(e) => log::warn!("browser extension bridge: accept failed: {e}"),
            }
        }
    });
}

/// Only the current user may connect. On Windows the pipe is also local-only and must be the
/// first instance of its name (interprocess defaults); the host checks who owns it.
fn listen(name: Name<'static>) -> io::Result<Listener> {
    match create(name.clone(), false) {
        // A socket file left by a crashed app would block the name forever; one that still
        // answers belongs to a running app and is left alone.
        #[cfg(unix)]
        Err(e) if e.kind() == io::ErrorKind::AddrInUse && !answers(name.clone()) => create(name, true),
        result => result,
    }
}

fn create(name: Name<'static>, overwrite: bool) -> io::Result<Listener> {
    let options = ListenerOptions::new().name(name);
    #[cfg(windows)]
    let options = {
        use interprocess::os::windows::{local_socket::ListenerOptionsExt, security_descriptor::SecurityDescriptor};
        // Protected DACL: full access for the pipe's owner (this user) and SYSTEM, nobody else.
        options.security_descriptor(SecurityDescriptor::deserialize(widestring::u16cstr!("D:P(A;;GA;;;OW)(A;;GA;;;SY)"))?)
    };
    // Unix: the socket's folder is the user's alone (`private_dir`); a socket file's own mode
    // cannot be set on macOS (fchmod fails, and the bridge would never listen).
    let options = options.try_overwrite(overwrite);
    options.create_tokio()
}

#[cfg(unix)]
fn answers(name: Name<'static>) -> bool {
    use interprocess::local_socket::{traits::Stream as _, Stream};
    Stream::connect(name).is_ok()
}

/// Make `dir` (created if missing) accessible to its owner only.
#[cfg(unix)]
fn private_dir(dir: &std::path::Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// What a request gets back: one line, or (`events`) a line per event until the client leaves.
enum Reply {
    Once(Response),
    Events(broadcast::Receiver<Event>),
}

/// Read one request line, then write its answer.
async fn answer<S, F, Fut>(conn: S, handle: F) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite,
    F: FnOnce(Request) -> Fut,
    Fut: Future<Output = Reply>,
{
    let (recv, mut send) = tokio::io::split(conn);
    let mut recv = BufReader::new(recv.take(MAX_LINE));
    let mut line = String::new();
    // Closed without a request: another app instance checking whether we still listen.
    if recv.read_line(&mut line).await? == 0 {
        return Ok(());
    }
    let reply = match parse_request(&line) {
        Ok(request) => handle(request).await,
        Err(response) => Reply::Once(response),
    };
    match reply {
        Reply::Once(response) => send.write_all(response.to_line().as_bytes()).await?,
        Reply::Events(mut events) => {
            send.write_all(Response::ok(None).to_line().as_bytes()).await?;
            loop {
                send.flush().await?;
                let mut more = [0u8; 1];
                let line = tokio::select! {
                    event = events.recv() => match event {
                        Ok(event) => event_line(event),
                        Err(RecvError::Lagged(_)) => EventLine::Lagged,
                        Err(RecvError::Closed) => return Ok(()),
                    },
                    // The client hung up; it has nothing more to say.
                    _ = recv.read(&mut more) => return Ok(()),
                };
                send.write_all(line.to_line().as_bytes()).await?;
            }
        }
    }
    send.flush().await
}

async fn handle(app: &AppHandle, request: Request) -> Reply {
    let downloads = app.state::<Downloads>();
    Reply::Once(match request {
        // Only the patterns, never module code: the extension matches pages against them itself.
        Request::Ping => Response::pong(app.state::<SiteModules>().resolver.url_patterns()),
        Request::Add(add) => add_download(app, add).await,
        Request::List => match downloads.manager.list().await {
            Ok(tasks) => Response::downloads(tasks.iter().map(download).collect()),
            Err(e) => error_response(e.into()),
        },
        Request::Pause(targets) => pause_or_resume(&downloads, targets, true).await,
        Request::Resume(targets) => pause_or_resume(&downloads, targets, false).await,
        Request::Remove(Removal { ids, delete_file }) => {
            let settings = app.state::<SettingsState>();
            let mut failed = Vec::new();
            for id in &ids {
                if let Err(e) = downloads::remove(&downloads, &settings, id, delete_file, false).await {
                    failed.push((id.as_str(), e));
                }
            }
            if ids.is_empty() { Response::error(ErrorCode::Invalid, "no downloads given") } else { done(Vec::new(), failed) }
        }
        // Subscribed before `ok` is sent: nothing that happens after it is missed.
        Request::Events => return Reply::Events(downloads.manager.subscribe()),
    })
}

async fn add_download(app: &AppHandle, add: AddDownload) -> Response {
    if add.page && app.state::<SiteModules>().resolver.module_for(&add.url).is_none() {
        return Response::error(ErrorCode::Unhandled, "no module handles this page");
    }
    // Not the URL or headers: they can carry tokens and cookies.
    log::info!("download added over the local socket");
    let headers = add.headers();
    // The Referer is the page the link is on: kept as the download's source.
    let AddDownload { url, filename, referer: page_url, ask, size, dir, direct, .. } = add;
    let (downloads, settings, modules) = (app.state::<Downloads>(), app.state::<SettingsState>(), app.state::<SiteModules>());
    // The new link of a download whose old one expired (`refresh_link`).
    let waiting = app.state::<crate::refresh_link::Waiting>().take(filename.as_deref(), size, std::time::Instant::now());
    if let Some(id) = waiting {
        return match crate::refresh_link::apply(&downloads, id, url, headers).await {
            Ok(task) => started(&task),
            Err(e) => error_response(e.into()),
        };
    }
    let at_once = match (ask, direct) {
        (true, _) => None,
        (false, true) => urls::single_file(&url, &modules).await,
        (false, false) => urls::starts_at_once(&url, &modules, &settings).await,
    };
    let Some(file) = at_once else {
        // The user checks it first, with the browser's headers kept.
        return match add_window::open(app, vec![AddItem { filename, headers, page_url, ..AddItem::url(url) }]).await {
            Ok(()) => Response::ok(None),
            Err(e) => error_response(e),
        };
    };
    // The module's link for the file, with what the user answered it while listing.
    let filename = filename.or(file.filename);
    match downloads::add_now(&downloads, &settings, file.url, filename, dir, headers, file.answers, page_url).await {
        Ok(task) => started(&task),
        Err(e) => error_response(e),
    }
}

fn started(task: &Task) -> Response {
    Response { id: Some(task.id.to_string()), ..Response::ok(Some(task.name.clone())) }
}

async fn pause_or_resume(downloads: &Downloads, Targets { ids, all }: Targets, pause: bool) -> Response {
    let manager = &downloads.manager;
    if all {
        let result = if pause { manager.pause_all().await } else { manager.resume_all().await };
        return match result {
            Ok(tasks) => Response::downloads(tasks.iter().map(download).collect()),
            Err(e) => error_response(e.into()),
        };
    }
    if ids.is_empty() {
        return Response::error(ErrorCode::Invalid, "no downloads given");
    }
    let (mut changed, mut failed) = (Vec::new(), Vec::new());
    for id in &ids {
        let result = match id.parse::<TaskId>() {
            Ok(task) if pause => manager.pause(task).await,
            Ok(task) => manager.resume(task).await,
            Err(e) => Err(e),
        };
        match result {
            Ok(task) => changed.push(download(&task)),
            Err(e) => failed.push((id.as_str(), e.into())),
        }
    }
    done(changed, failed)
}

/// The answer to a request on several downloads: the first failure's code, every failure in
/// the message; the ones that worked stay done.
fn done(changed: Vec<Download>, failed: Vec<(&str, CommandError)>) -> Response {
    let Some((_, first)) = failed.first() else { return Response::downloads(changed) };
    let message = failed.iter().map(|(id, e)| format!("{id}: {}", e.message)).collect::<Vec<_>>().join("; ");
    Response { downloads: Some(changed), ..error_response(CommandError::new(&first.code, message)) }
}

/// A task as the local API shows it.
fn download(task: &Task) -> Download {
    let state = serde_json::to_value(task.state).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    Download {
        id: task.id.to_string(),
        name: task.name.clone(),
        url: task.url.clone(),
        state,
        downloaded: task.downloaded,
        total: task.total,
        speed: task.speed,
        path: task.final_path.clone().unwrap_or_else(|| task.dir.join(&task.name)).to_string_lossy().into_owned(),
        error: task.error.as_ref().map(ToString::to_string),
    }
}

fn event_line(event: Event) -> EventLine {
    match event {
        Event::Upserted(task) => EventLine::Changed { download: download(&task) },
        Event::Removed(id) => EventLine::Removed { id: id.to_string() },
        Event::Progress(ticks) => EventLine::Progress {
            downloads: ticks
                .into_iter()
                .map(|t| Progress { id: t.id.to_string(), downloaded: t.downloaded, total: t.total, speed: t.speed })
                .collect(),
        },
        Event::Finished(task) => EventLine::Finished { download: download(&task) },
    }
}

fn error_response(e: CommandError) -> Response {
    let code = match e.code.as_str() {
        "invalid" => ErrorCode::Invalid,
        "notFound" => ErrorCode::NotFound,
        "noTrash" => ErrorCode::NoTrash,
        _ => ErrorCode::Internal,
    };
    Response::error(code, e.message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use interprocess::local_socket::{tokio::Stream, traits::tokio::Stream as _, GenericNamespaced, ToNsName};
    use zoo_core::CoreError;

    async fn exchange(request: &str) -> (String, Option<Request>) {
        let (client, server) = tokio::io::duplex(1024);
        let seen = std::sync::Mutex::new(None);
        let serving = answer(server, |req| {
            *seen.lock().unwrap() = Some(req);
            async { Reply::Once(Response::ok(Some("a.zip".into()))) }
        });
        let asking = async {
            let (recv, mut send) = tokio::io::split(client);
            send.write_all(request.as_bytes()).await.unwrap();
            let mut line = String::new();
            BufReader::new(recv).read_line(&mut line).await.unwrap();
            line
        };
        let (served, line) = tokio::join!(serving, asking);
        served.unwrap();
        (line, seen.into_inner().unwrap())
    }

    #[tokio::test]
    async fn answers_one_request_with_one_line() {
        let (line, seen) = exchange("{\"v\":1,\"type\":\"ping\"}\n").await;
        assert_eq!(line, "{\"ok\":true,\"name\":\"a.zip\"}\n");
        assert_eq!(seen, Some(Request::Ping));
    }

    #[tokio::test]
    async fn a_connection_without_a_request_is_not_an_error() {
        let (client, server) = tokio::io::duplex(64);
        drop(client);
        answer(server, |_| -> std::future::Ready<Reply> { unreachable!("no request was sent") }).await.unwrap();
    }

    #[tokio::test]
    async fn bad_requests_never_reach_the_handler() {
        let (line, seen) = exchange("{\"v\":9,\"type\":\"ping\"}\n").await;
        assert!(line.contains("\"code\":\"unsupportedVersion\""), "{line}");
        assert_eq!(seen, None);
    }

    #[test]
    fn invalid_input_is_reported_as_invalid() {
        let e = CommandError::from(CoreError::Invalid("invalid URL: x".into()));
        assert_eq!(error_response(e), Response::error(ErrorCode::Invalid, "invalid URL: x"));
        let e = CommandError::new("io", "disk gone");
        assert_eq!(error_response(e).code, Some(ErrorCode::Internal));
        assert_eq!(error_response(CoreError::NotFound.into()).code, Some(ErrorCode::NotFound));
        assert_eq!(error_response(CommandError::new("noTrash", "x")).code, Some(ErrorCode::NoTrash));
    }

    #[test]
    fn several_downloads_report_every_failure() {
        assert_eq!(done(vec![], vec![]), Response::downloads(vec![]));
        let failed = vec![("a", CoreError::NotFound.into()), ("b", CommandError::invalid("already done"))];
        let answer = done(vec![], failed);
        assert_eq!(answer.code, Some(ErrorCode::NotFound));
        assert_eq!(answer.message.as_deref(), Some("a: task not found; b: already done"));
        assert_eq!(answer.downloads, Some(vec![]));
    }

    #[test]
    fn downloads_show_no_headers_and_say_where_the_file_goes() {
        let mut task: Task = serde_json::from_value(serde_json::json!({
            "id": TaskId::new(), "url": "https://example.com/a.zip", "name": "a.zip", "dir": "/dl/sub",
            "finalPath": null, "state": "running", "error": null, "downloaded": 5, "total": 10,
            "createdAt": "2026-01-01T00:00:00Z", "startedAt": null, "finishedAt": null,
            "scheduledAt": null, "retryCount": 0, "nextRetryAt": null
        }))
        .unwrap();
        task.headers = vec![("Cookie".into(), "secret".into())];
        let shown = download(&task);
        assert_eq!(shown.state, "running");
        assert_eq!(std::path::Path::new(&shown.path), std::path::Path::new("/dl/sub").join("a.zip"));
        assert!(!serde_json::to_string(&shown).unwrap().contains("secret"));
        task.final_path = Some("/dl/sub/a (1).zip".into());
        assert_eq!(download(&task).path, "/dl/sub/a (1).zip");
    }

    #[tokio::test]
    async fn events_stream_until_the_client_leaves() {
        let (client, server) = tokio::io::duplex(4096);
        let (tx, rx) = broadcast::channel(4);
        let serving = tokio::spawn(answer(server, move |req| {
            assert_eq!(req, Request::Events);
            async move { Reply::Events(rx) }
        }));
        let (recv, mut send) = tokio::io::split(client);
        let mut recv = BufReader::new(recv);
        send.write_all(b"{\"v\":2,\"type\":\"events\"}\n").await.unwrap();
        let mut line = String::new();
        recv.read_line(&mut line).await.unwrap();
        assert_eq!(line, "{\"ok\":true}\n");

        let id = TaskId::new();
        tx.send(Event::Removed(id)).unwrap();
        line.clear();
        recv.read_line(&mut line).await.unwrap();
        assert_eq!(serde_json::from_str::<EventLine>(&line).unwrap(), EventLine::Removed { id: id.to_string() });

        // More events than the channel holds: the client is told to list again.
        for _ in 0..6 {
            tx.send(Event::Removed(id)).unwrap();
        }
        line.clear();
        recv.read_line(&mut line).await.unwrap();
        assert_eq!(serde_json::from_str::<EventLine>(&line).unwrap(), EventLine::Lagged);

        drop((recv, send));
        tokio::time::timeout(std::time::Duration::from_secs(5), serving).await.unwrap().unwrap().ok();
    }

    #[cfg(unix)]
    #[test]
    fn the_socket_folder_is_the_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("zoo-downloader");
        private_dir(&dir).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    }

    /// A socket file nobody listens on (a crashed app's) is taken over; a live one is not.
    #[cfg(unix)]
    #[tokio::test]
    async fn takes_over_only_a_dead_socket_file() {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bridge.sock");
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        assert!(path.exists());
        let name = path.as_path().to_fs_name::<GenericFilePath>().unwrap().into_owned();
        let _live = listen(name.clone()).unwrap();
        assert!(listen(name).is_err());
    }

    #[tokio::test]
    async fn serves_over_the_local_socket() {
        let name = format!("zoo-bridge-test-{}", std::process::id()).to_ns_name::<GenericNamespaced>().unwrap().into_owned();
        let listener = listen(name.clone()).unwrap();
        // The name is taken: a second app instance must not listen on it.
        assert!(listen(name.clone()).is_err());
        let server = tokio::spawn(async move {
            // On Unix the second `listen` connected to check the name is live: no request.
            let mut served = false;
            while !served {
                let conn = listener.accept().await.unwrap();
                answer(conn, |_| {
                    served = true;
                    async { Reply::Once(Response::ok(None)) }
                })
                .await
                .unwrap();
            }
        });
        let conn = Stream::connect(name).await.unwrap();
        let (recv, mut send) = tokio::io::split(conn);
        send.write_all(b"{\"v\":1,\"type\":\"ping\"}\n").await.unwrap();
        let mut line = String::new();
        BufReader::new(recv).read_line(&mut line).await.unwrap();
        assert_eq!(line, "{\"ok\":true}\n");
        server.await.unwrap();
    }
}
