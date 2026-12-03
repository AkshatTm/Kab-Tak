use std::path::Path;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Window, WindowEvent};
use tauri_plugin_notification::NotificationExt;

const NOTICE_TITLE: &str = "Kab Tak is still running";
const NOTICE_BODY: &str =
  "It's in the tray, and a running timer keeps counting. Quit from the tray menu.";

pub fn show(app: &AppHandle, label: &str) {
  let Some(window) = app.get_webview_window(label) else {
    log::error!("there is no window called {label}");
    return;
  };
  for result in [window.unminimize(), window.show(), window.set_focus()] {
    if let Err(error) = result {
      log::error!("could not show {label}: {error}");
    }
  }
}

fn toggle(app: &AppHandle, label: &str) {
  match app.get_webview_window(label) {
    Some(window) if window.is_visible().unwrap_or(false) => {
      if let Err(error) = window.hide() {
        log::error!("could not hide {label}: {error}");
      }
    }
    _ => show(app, label),
  }
}

fn send(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
  let toast = app.notification().builder().title(title).body(body);
  toast.show().map_err(|error| error.to_string())
}

fn notice_once(marker: &Path, show: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
  if marker.exists() {
    return Ok(());
  }
  show()?;
  if let Some(folder) = marker.parent() {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
  }
  std::fs::write(marker, b"").map_err(|error| error.to_string())
}

fn tray_notice(app: &AppHandle) {
  if tauri::is_dev() {
    return;
  }
  let result = app
    .path()
    .app_local_data_dir()
    .map_err(|error| error.to_string())
    .and_then(|folder| {
      notice_once(&folder.join("tray-notice-shown"), || send(app, NOTICE_TITLE, NOTICE_BODY))
    });
  if let Err(error) = result {
    log::error!("tray notice: {error}");
  }
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
  let WindowEvent::CloseRequested { api, .. } = event else {
    return;
  };
  api.prevent_close();
  if let Err(error) = window.hide() {
    log::error!("could not hide {}: {error}", window.label());
    return;
  }
  if window.label() == "main" {
    tray_notice(window.app_handle());
  }
}

pub fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
  let open = MenuItem::with_id(app, "show", "Show Kab Tak", true, None::<&str>)?;
  let mini = MenuItem::with_id(app, "mini", "Mini timer", true, None::<&str>)?;
  let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
  let menu = Menu::with_items(app, &[&open, &mini, &quit])?;
  let mut tray = TrayIconBuilder::new()
    .tooltip("Kab Tak")
    .menu(&menu)
    .show_menu_on_left_click(false)
    .on_menu_event(|app, event| match event.id.as_ref() {
      "show" => show(app, "main"),
      "mini" => toggle(app, "mini"),
      "quit" => app.exit(0),
      _ => {}
    })
    .on_tray_icon_event(|tray, event| {
      if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
      } = event
      {
        show(tray.app_handle(), "main");
      }
    });
  if let Some(icon) = app.default_window_icon() {
    tray = tray.icon(icon.clone());
  }
  tray.build(app)?;
  let handle = app.clone();
  app.notification().on_action(move |_| show(&handle, "main"))?;
  Ok(())
}

#[tauri::command]
pub fn show_main(app: AppHandle) {
  show(&app, "main");
}

#[tauri::command]
pub fn notify(app: AppHandle, title: String, body: String) -> Result<(), String> {
  send(&app, &title, &body)
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::path::PathBuf;

  fn marker(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("kabtak-notice-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder.join("tray-notice-shown")
  }

  #[test]
  fn shows_the_tray_notice_once_and_creates_the_folder() {
    let marker = marker("once");
    let mut shown = 0;
    for _ in 0..3 {
      notice_once(&marker, || {
        shown += 1;
        Ok(())
      })
      .unwrap();
    }
    assert_eq!(shown, 1);
    assert!(marker.is_file());
    std::fs::remove_dir_all(marker.parent().unwrap()).unwrap();
  }

  #[test]
  fn a_failed_toast_is_tried_again() {
    let marker = marker("retry");
    assert_eq!(notice_once(&marker, || Err("no toast".into())), Err("no toast".to_string()));
    assert!(!marker.exists());
  }
}
