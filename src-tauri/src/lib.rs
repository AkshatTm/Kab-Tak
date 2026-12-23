mod backend;
mod export;
mod idle;
mod shell;
mod update;

use tauri_plugin_log::{Target, TargetKind};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  let mut builder = tauri::Builder::default();
  if !tauri::is_dev() {
    builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
      shell::show(app, "main")
    }));
  }
  builder
    .plugin(
      tauri_plugin_log::Builder::default()
        .level(log::LevelFilter::Info)
        .targets([
          Target::new(TargetKind::LogDir { file_name: None }),
          Target::new(TargetKind::Stdout),
        ])
        .build(),
    )
    .plugin(tauri_plugin_notification::init())
    .plugin(tauri_plugin_updater::Builder::new().build())
    .manage(update::Pending::default())
    .manage(backend::Backend::new())
    .manage(idle::Threshold::default())
    .invoke_handler(tauri::generate_handler![
      backend::get_backend_info,
      shell::show_main,
      shell::notify,
      idle::set_idle_threshold,
      export::save_export,
      update::check_update,
      update::install_update
    ])
    .on_window_event(shell::on_window_event)
    .setup(|app| {
      shell::setup(app.handle())?;
      backend::start(app.handle());
      idle::start(app.handle());
      Ok(())
    })
    .build(tauri::generate_context!())
    .expect("error while building tauri application")
    .run(|app, event| {
      if let tauri::RunEvent::Exit = event {
        backend::stop(app);
      }
    });
}
