use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::backend;

#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

async fn find(app: &AppHandle) -> tauri_plugin_updater::Result<Option<Update>> {
  let handle = app.clone();
  let updater = app.updater_builder().on_before_exit(move || {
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
  let found = find(&app).await.unwrap_or_else(|error| {
    log::warn!("update check failed: {error}");
    None
  });
  let version = found.as_ref().map(|update| update.version.clone());
  *pending.0.lock().unwrap_or_else(PoisonError::into_inner) = found;
  Ok(version)
}

#[tauri::command]
pub async fn install_update(app: AppHandle, pending: State<'_, Pending>) -> Result<(), String> {
  let update = pending.0.lock().unwrap_or_else(PoisonError::into_inner).clone();
  let update = update.ok_or("there is no update to install")?;
  if let Err(error) = update.download_and_install(|_, _| {}, || {}).await {
    log::error!("update failed: {error}");
    return Err(format!("The update could not be installed: {error}"));
  }
  app.restart()
}
