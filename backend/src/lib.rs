#![allow(dead_code, unused_imports, unused_variables)]

pub mod api;
pub mod calib;
pub mod chat;
pub mod db;
pub mod error;
pub mod export;
pub mod llm;
pub mod plan;
pub mod pyjson;
pub mod rng;
pub mod time;
pub mod timer;
pub mod validate;

use std::sync::Arc;
use std::time::Duration;

pub use error::{Error, Result};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ORIGINS: [&str; 2] = ["http://localhost:5173", "http://tauri.localhost"];
pub const TOKEN_HEADER: &str = "X-KabTak-Token";
pub const HEARTBEAT: Duration = Duration::from_secs(60);
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

pub struct Config {
    pub token: String,
    pub db_url: String,
    pub port: u16,
    pub clock: Arc<dyn time::Clock>,
    pub completer: Option<Arc<dyn llm::Completer>>,
    pub heartbeat: Duration,
}

impl Config {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            db_url: String::new(),
            port: 0,
            clock: Arc::new(time::SystemClock::new()),
            completer: None,
            heartbeat: HEARTBEAT,
        }
    }
}

pub struct Running {
    pub port: u16,
    shutdown: tokio::sync::oneshot::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}

impl Running {
    pub fn stop(self) {
        todo!()
    }
}

pub fn start(config: Config) -> Result<Running> {
    todo!()
}
