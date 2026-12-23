use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{backend, shell};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const NOTICE_DELAY: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Pending {
  update: Mutex<Option<Update>>,
  shut_down: Arc<AtomicBool>,
}

async fn find(
  app: &AppHandle,
  shut_down: Arc<AtomicBool>,
) -> tauri_plugin_updater::Result<Option<Update>> {
  let handle = app.clone();
  let updater = app
    .updater_builder()
    .configure_client(|client| {
      client.connect_timeout(CONNECT_TIMEOUT).read_timeout(READ_TIMEOUT)
    })
    .on_before_exit(move || {
      shut_down.store(true, Ordering::SeqCst);
      backend::stop(&handle);
      handle.cleanup_before_exit();
    });
  updater.build()?.check().await
}

#[tauri::command]
pub async fn check_update(app: AppHandle, pending: State<'_, Pending>) -> Result<Option<String>, ()> {
  if tauri::is_dev() {
    return Ok(None);
  }
  let found = find(&app, pending.shut_down.clone()).await.unwrap_or_else(|error| {
    log::warn!("update check failed: {error}");
    None
  });
  let version = found.as_ref().map(|update| update.version.clone());
  *pending.update.lock().unwrap_or_else(PoisonError::into_inner) = found;
  Ok(version)
}

#[tauri::command]
pub async fn install_update(app: AppHandle, pending: State<'_, Pending>) -> Result<(), String> {
  let update = pending.update.lock().unwrap_or_else(PoisonError::into_inner).clone();
  let update = update.ok_or("there is no update to install")?;
  if let Err(error) = update.download_and_install(|_, _| {}, || {}).await {
    log::error!("update failed: {error}");
    if pending.shut_down.load(Ordering::SeqCst) {
      let body = format!("The update could not be installed: {error}");
      if let Err(error) = shell::send(&app, "Kab Tak is restarting", &body) {
        log::error!("could not show the update failure: {error}");
      }
      std::thread::sleep(NOTICE_DELAY);
      app.restart()
    }
    return Err(format!("The update could not be installed: {error}"));
  }
  app.restart()
}
