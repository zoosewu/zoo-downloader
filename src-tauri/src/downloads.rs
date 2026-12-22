//! Shell side of the download core: owns the `DownloadManager` and proxy pool, applies settings to them, and relays core events to the frontend and to system
//! notifications.

use crate::models::settings::AppSettings;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::broadcast::error::RecvError;
use zoo_core::connection::{ConnectionSource, Direct, Network};
use zoo_core::proxy_pool::ProxyPool;
use zoo_core::{CoreError, DownloadManager, Event, Phase, Task};
use zoo_core::Resolver;

/// Frontend event carrying a `zoo_core::Event`.
pub const DOWNLOAD_EVENT: &str = "download-event";
/// Frontend event asking for a full `downloads_list` refetch (events were dropped).
pub const RESYNC_EVENT: &str = "downloads-resync";
/// Frontend event: the proxies changed (list, status or counters); `proxies_list` has them.
pub const PROXIES_EVENT: &str = "proxies-changed";
/// Proxy counters change with every request; tell the frontend at most this often.
const PROXIES_EVENT_GAP: std::time::Duration = std::time::Duration::from_millis(500);

pub struct Downloads {
    pub manager: DownloadManager,
    pub pool: Arc<ProxyPool>,
    direct: Arc<Direct>,
    /// The adapter every connection leaves from (`network`), site modules' too.
    pub network: Arc<Network>,
}

impl Downloads {
    /// Load tasks and proxies from `data_dir` and start the manager on the current runtime.
    /// `modules` resolves share pages (see `site_modules`).
    pub fn start(data_dir: &Path, settings: &AppSettings, modules: Arc<dyn Resolver>, network: Arc<Network>) -> Result<Self, CoreError> {
        let pool = Arc::new(ProxyPool::open(data_dir.join("proxies.json"))?.on(network.clone()));
        let direct = Arc::new(Direct::on(network.clone()));
        let manager = DownloadManager::start_with(settings.engine_config(), data_dir, direct.clone(), modules)?;
        manager.set_sources(direct.clone(), pool.clone());
        let downloads = Self { manager, pool, direct, network };
        downloads.apply(settings);
        Ok(downloads)
    }

    /// Make the engine follow `settings`; takes effect for running downloads' next requests.
    pub fn apply(&self, settings: &AppSettings) {
        self.manager.update_config(settings.engine_config());
        self.pool.set_fallback_direct(settings.proxy_fallback_direct);
        crate::network::apply(self, &settings.network_adapter);
        let source: Arc<dyn ConnectionSource> = if settings.enable_proxy {
            self.pool.clone()
        } else {
            self.direct.clone()
        };
        self.manager.set_connection_source(source);
    }

    pub async fn shutdown(&self) {
        self.manager.shutdown().await;
        self.pool.persist();
    }
}

/// Relay every core event to the frontend, and to `notifications` (a finished download — the core
/// says when, so editing a finished one never notifies again — and a started one).
pub fn forward_events(app: AppHandle) {
    let mut rx = app.state::<Downloads>().manager.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    crate::when_done::on_event(&app, &event);
                    match &event {
                        Event::Finished(task) => crate::notifications::finished(&app, task).await,
                        Event::Upserted(task) => crate::notifications::upserted(&app, task),
                        _ => {}
                    }
                    if let Event::Upserted(Task { phase: Some(Phase::Resolving { module: Some(key) }), .. }) = &event {
                        crate::site_modules::check_update_on_use(&app, key);
                    }
                    if let Err(e) = app.emit(DOWNLOAD_EVENT, &event) {
                        log::warn!("failed to emit {DOWNLOAD_EVENT}: {e}");
                    }
                }
                Err(RecvError::Lagged(missed)) => {
                    log::warn!("download events lagged by {missed}; asking the frontend to resync");
                    let _ = app.emit(RESYNC_EVENT, ());
                }
                Err(RecvError::Closed) => return,
            }
        }
    });
}

/// Tell the frontend when the proxies change, at most every `PROXIES_EVENT_GAP`.
pub fn forward_proxy_changes(app: AppHandle) {
    let mut changes = app.state::<Downloads>().pool.subscribe();
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            let _ = app.emit(PROXIES_EVENT, ());
            tokio::time::sleep(PROXIES_EVENT_GAP).await;
        }
    });
}

