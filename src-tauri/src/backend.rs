use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tauri_plugin_shell::ShellExt;
use tauri_plugin_shell::process::{CommandChild, CommandEvent};

const SIDECAR: &str = "kabtak-backend/kabtak-backend";
const STABLE: Duration = Duration::from_secs(60);
const QUIT_WAIT: Duration = Duration::from_secs(5);
const GAVE_UP: &str =
  "The backend keeps stopping. Quit Kab Tak from the tray and open it again.";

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
  child: Mutex<Option<CommandChild>>,
  alive: AtomicBool,
  stopping: AtomicBool,
}

impl Backend {
  pub fn new() -> Self {
    Self {
      state: Mutex::new(if tauri::is_dev() { State::External } else { State::Starting }),
      child: Mutex::new(None),
      alive: AtomicBool::new(false),
      stopping: AtomicBool::new(false),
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

fn parse_ready(line: &[u8]) -> Option<u16> {
  let text = String::from_utf8_lossy(line);
  let port = text.trim().strip_prefix("KABTAK_READY port=")?;
  port.parse().ok().filter(|port| *port > 0)
}

fn restart_delay(failures: u32) -> Option<Duration> {
  match failures {
    1..=3 => Some(Duration::from_secs(1 << (failures - 1))),
    _ => None,
  }
}

fn new_token() -> String {
  let mut bytes = [0u8; 32];
  getrandom::fill(&mut bytes).expect("the system has no randomness");
  bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn start(app: &AppHandle) {
  if tauri::is_dev() {
    return;
  }
  let app = app.clone();
  tauri::async_runtime::spawn(async move { supervise(app).await });
}

async fn supervise(app: AppHandle) {
  let backend = app.state::<Backend>();
  let token = new_token();
  let mut failures = 0;
  loop {
    if backend.stopping.load(SeqCst) {
      return;
    }
    let ready_at = run_once(&app, &backend, &token).await;
    if backend.stopping.load(SeqCst) {
      return;
    }
    let was_stable = ready_at.is_some_and(|at| at.elapsed() >= STABLE);
    failures = if was_stable { 1 } else { failures + 1 };
    let Some(delay) = restart_delay(failures) else {
      log::error!("{GAVE_UP}");
      backend.set(State::Failed { message: GAVE_UP.into() });
      return;
    };
    backend.set(State::Starting);
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(delay)).await;
  }
}

async fn run_once(app: &AppHandle, backend: &Backend, token: &str) -> Option<Instant> {
  let spawned = app
    .shell()
    .sidecar(SIDECAR)
    .and_then(|command| command.env("KABTAK_TOKEN", token).spawn());
  let (mut events, child) = match spawned {
    Ok(pair) => pair,
    Err(error) => {
      log::error!("could not start the backend: {error}");
      return None;
    }
  };
  log::info!("backend started, pid {}", child.pid());
  backend.alive.store(true, SeqCst);
  *backend.child.lock().unwrap() = Some(child);
  if backend.stopping.load(SeqCst) {
    backend.child.lock().unwrap().take();
    return None;
  }
  let mut ready_at = None;
  while let Some(event) = events.recv().await {
    match event {
      CommandEvent::Stdout(line) => {
        if let Some(port) = parse_ready(&line) {
          log::info!("backend ready on port {port}");
          backend.set(State::Ready { port, token: token.into() });
          ready_at = Some(Instant::now());
        }
      }
      CommandEvent::Stderr(line) => {
        log::warn!("backend: {}", String::from_utf8_lossy(&line).trim_end());
      }
      CommandEvent::Terminated(exit) => {
        log::warn!("backend exited with code {:?}", exit.code);
        backend.alive.store(false, SeqCst);
      }
      CommandEvent::Error(error) => log::warn!("backend output: {error}"),
      _ => {}
    }
  }
  backend.alive.store(false, SeqCst);
  ready_at
}

pub fn stop(app: &AppHandle) {
  let backend = app.state::<Backend>();
  backend.stopping.store(true, SeqCst);
  let child = backend.child.lock().unwrap().take();
  let Some(mut child) = child else { return };
  if !matches!(*backend.state.lock().unwrap(), State::Ready { .. }) {
    return;
  }
  let _ = child.write(b"quit\n");
  let deadline = Instant::now() + QUIT_WAIT;
  while backend.alive.load(SeqCst) && Instant::now() < deadline {
    std::thread::sleep(Duration::from_millis(50));
  }
  if backend.alive.load(SeqCst) {
    log::warn!("backend did not quit, killing it");
    let _ = child.kill();
  } else {
    log::info!("backend stopped");
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn reads_the_port_from_the_ready_line() {
    assert_eq!(parse_ready(b"KABTAK_READY port=51234\r\n"), Some(51234));
    assert_eq!(parse_ready(b"KABTAK_READY port=8"), Some(8));
  }

  #[test]
  fn ignores_other_output() {
    for line in [
      &b""[..],
      b"INFO: started",
      b"x KABTAK_READY port=80",
      b"KABTAK_READY port=",
      b"KABTAK_READY port=0",
      b"KABTAK_READY port=99999",
      b"KABTAK_READY port=80 extra",
      b"\xff\xfe",
    ] {
      assert_eq!(parse_ready(line), None, "{line:?}");
    }
  }

  #[test]
  fn restarts_three_times_then_gives_up() {
    let delays: Vec<_> = (0..6).map(|n| restart_delay(n).map(|d| d.as_secs())).collect();
    assert_eq!(delays, [None, Some(1), Some(2), Some(4), None, None]);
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
