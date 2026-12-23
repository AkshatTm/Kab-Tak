use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager, State};

const POLL: Duration = Duration::from_secs(5);
const SLEPT: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct Threshold(AtomicU64);

#[tauri::command]
pub fn set_idle_threshold(minutes: u64, threshold: State<'_, Threshold>) {
  threshold.0.store(minutes.saturating_mul(60), SeqCst);
}

#[derive(Clone, serde::Serialize)]
struct Detected {
  idle_since: u64,
}

#[derive(Default)]
struct Watch {
  quiet: bool,
}

impl Watch {
  fn step(&mut self, idle: Duration, threshold: Duration, since_last_poll: Duration) -> bool {
    if since_last_poll > SLEPT {
      self.quiet = true;
      return false;
    }
    if threshold.is_zero() || idle < threshold {
      self.quiet = false;
      return false;
    }
    !std::mem::replace(&mut self.quiet, true)
  }
}

#[cfg(windows)]
fn idle_time() -> Option<Duration> {
  use windows_sys::Win32::System::SystemInformation::GetTickCount;
  use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

  let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
  if unsafe { GetLastInputInfo(&mut last) } == 0 {
    return None;
  }
  let millis = unsafe { GetTickCount() }.wrapping_sub(last.dwTime);
  Some(Duration::from_millis(millis.into()))
}

#[cfg(not(windows))]
fn idle_time() -> Option<Duration> {
  None
}

pub fn start(app: &AppHandle) {
  let app = app.clone();
  std::thread::spawn(move || {
    let mut watch = Watch::default();
    let mut polled = SystemTime::now();
    loop {
      std::thread::sleep(POLL);
      let now = SystemTime::now();
      let since_last_poll = now.duration_since(polled).unwrap_or_default();
      polled = now;
      let Some(idle) = idle_time() else { continue };
      let threshold = Duration::from_secs(app.state::<Threshold>().0.load(SeqCst));
      if !watch.step(idle, threshold, since_last_poll) {
        continue;
      }
      let Ok(since) = (now - idle).duration_since(UNIX_EPOCH) else { continue };
      let payload = Detected { idle_since: since.as_millis() as u64 };
      if let Err(error) = app.emit_to("main", "idle-detected", payload) {
        log::error!("idle event: {error}");
      }
    }
  });
}

#[cfg(test)]
mod tests {
  use super::*;

  const LIMIT: Duration = Duration::from_secs(600);

  fn step(watch: &mut Watch, idle: u64) -> bool {
    watch.step(Duration::from_secs(idle), LIMIT, POLL)
  }

  #[test]
  fn fires_once_per_idle_stretch() {
    let mut watch = Watch::default();
    let fired: Vec<bool> = [599, 600, 605, 2, 700].iter().map(|s| step(&mut watch, *s)).collect();
    assert_eq!(fired, [false, true, false, false, true]);
  }

  #[test]
  fn a_stretch_that_spans_a_sleep_is_left_to_recovery() {
    let mut watch = Watch::default();
    assert!(!watch.step(Duration::from_secs(3600), LIMIT, Duration::from_secs(3000)));
    assert!(!step(&mut watch, 3605));
    assert!(!step(&mut watch, 1));
    assert!(step(&mut watch, 600));
  }

  #[test]
  fn a_sleep_too_short_for_recovery_still_asks() {
    assert!(Watch::default().step(LIMIT, LIMIT, Duration::from_secs(200)));
  }

  #[test]
  fn zero_turns_it_off() {
    assert!(!Watch::default().step(Duration::from_secs(9999), Duration::ZERO, POLL));
  }
}
