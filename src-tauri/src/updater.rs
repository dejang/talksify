use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_updater::{Update, UpdaterExt};

pub(crate) struct Updater {
    pending: Mutex<Option<Box<Update>>>,
}

impl Updater {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            pending: Mutex::new(None),
        })
    }

    pub(crate) fn spawn_update_loop<R: Runtime>(self: &Arc<Self>, app: AppHandle<R>) {
        let updater = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            loop {
                updater.check_and_store(&app).await;
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    }

    async fn check_and_store<R: Runtime>(&self, app: &AppHandle<R>) {
        let Ok(client) = app.updater() else {
            log::debug!("[updater] unavailable");
            return;
        };
        match client.check().await {
            Ok(Some(update)) => {
                let version = update.version.clone();
                log::info!("[updater] update available: v{version}");
                if let Ok(mut guard) = self.pending.lock() {
                    *guard = Some(Box::new(update));
                }
                let _ = app.emit("update-available", &version);
            }
            Ok(None) => log::debug!("[updater] up to date"),
            Err(e) => log::debug!("[updater] check failed: {e}"),
        }
    }

    pub(crate) async fn install<R: Runtime>(&self, app: &AppHandle<R>) {
        let Some(update) = self.pending.lock().ok().and_then(|mut guard| guard.take()) else {
            log::debug!("[updater] no update to install");
            return;
        };
        if let Err(e) = self.download_and_install(&update).await {
            log::error!("[updater] install failed: {e}");
            if let Ok(mut guard) = self.pending.lock() {
                *guard = Some(update);
            }
            return;
        }
        app.restart();
    }

    async fn download_and_install(
        &self,
        update: &Update,
    ) -> Result<(), tauri_plugin_updater::Error> {
        let mut downloaded: u64 = 0;
        let mut last_label = String::new();
        update
            .download_and_install(
                move |chunk_len, content_len| {
                    downloaded = downloaded.saturating_add(chunk_len as u64);
                    let label = progress_label(downloaded, content_len);
                    if label != last_label {
                        log::debug!("[updater] {label}");
                        last_label = label;
                    }
                },
                move || {
                    log::debug!("[updater] installing update");
                },
            )
            .await
    }
}

pub(crate) fn progress_label(downloaded: u64, total: Option<u64>) -> String {
    if let Some(total) = total.filter(|&t| t > 0) {
        let pct = ((u128::from(downloaded) * 100) / u128::from(total)).min(100);
        format!("Downloading Update ({pct}%)…")
    } else {
        let mb = downloaded / (1024 * 1024);
        format!("Downloading Update ({mb} MB)…")
    }
}
