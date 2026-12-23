use std::sync::{Mutex, PoisonError};

use kabtak_backend::{Config, Running};
use tauri::{AppHandle, Manager};

#[derive(Clone, serde::Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
  External,
  Starting,
  Ready { port: u16, token: String },
  Failed { message: String },
}

pub struct Backend {
  state: Mutex<State>,
  running: Mutex<Option<Running>>,
}

impl Backend {
  pub fn new() -> Self {
    Self {
      state: Mutex::new(if tauri::is_dev() { State::External } else { State::Starting }),
      running: Mutex::new(None),
    }
  }

  fn set(&self, state: State) {
    *self.state.lock().unwrap() = state;
  }
}

#[tauri::command]
pub fn get_backend_info(backend: tauri::State<'_, Backend>) -> State {
  backend.state.lock().unwrap().clone()
}

fn new_token() -> String {
  let mut bytes = [0u8; 32];
  getrandom::fill(&mut bytes).expect("the system has no randomness");
  bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn config(token: &str, db_url: Option<String>) -> Config {
  let mut config = Config::new(token);
  config.db_url = db_url.unwrap_or_default();
  config
}

fn failed(error: kabtak_backend::Error) -> State {
  log::error!("could not start the backend: {error}");
  State::Failed {
    message: format!(
      "The backend could not start: {error}. Quit Kab Tak from the tray and open it again."
    ),
  }
}

pub fn start(app: &AppHandle) {
  if tauri::is_dev() {
    return;
  }
  let app = app.clone();
  std::thread::spawn(move || {
    let backend = app.state::<Backend>();
    let token = new_token();
    let mut running = backend.running.lock().unwrap_or_else(PoisonError::into_inner);
    match kabtak_backend::start(config(&token, std::env::var("KABTAK_DB_URL").ok())) {
      Ok(started) => {
        log::info!("backend ready on port {}", started.port);
        backend.set(State::Ready { port: started.port, token });
        *running = Some(started);
      }
      Err(error) => backend.set(failed(error)),
    }
  });
}

pub fn stop(app: &AppHandle) {
  let backend = app.state::<Backend>();
  let running = backend.running.lock().unwrap_or_else(PoisonError::into_inner).take();
  if let Some(running) = running {
    running.stop();
    log::info!("backend stopped");
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn each_run_gets_its_own_token() {
    let token = new_token();
    assert_eq!(token.len(), 64);
    assert!(token.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(token, new_token());
  }

  #[test]
  fn the_server_gets_the_token_and_an_optional_database() {
    let plain = config("t", None);
    assert_eq!((plain.token.as_str(), plain.db_url.as_str(), plain.port), ("t", "", 0));
    assert!(plain.completer.is_none());
    assert_eq!(config("t", Some("sqlite:///C:/x.db".into())).db_url, "sqlite:///C:/x.db");
  }

  #[test]
  fn a_startup_failure_is_shown_to_the_user() {
    let State::Failed { message } = failed(kabtak_backend::Error::Internal("no disk".into()))
    else {
      panic!("not failed");
    };
    assert!(message.contains("no disk"), "{message}");
  }

  #[test]
  fn state_matches_what_the_ui_expects() {
    let json = |state: State| serde_json::to_value(state).unwrap();
    assert_eq!(json(State::External), serde_json::json!({"state": "external"}));
    assert_eq!(json(State::Starting), serde_json::json!({"state": "starting"}));
    assert_eq!(
      json(State::Ready { port: 5, token: "t".into() }),
      serde_json::json!({"state": "ready", "port": 5, "token": "t"})
    );
    assert_eq!(
      json(State::Failed { message: "m".into() }),
      serde_json::json!({"state": "failed", "message": "m"})
    );
  }
}
