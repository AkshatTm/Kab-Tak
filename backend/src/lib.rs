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

use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;

use crate::api::AppState;
use crate::chat::service::ChatService;
use crate::db::Db;
use crate::llm::chain::LlmChain;
use crate::llm::config::{ProviderKeys, load_config};
use crate::timer::service::TaskService;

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
    pub keys: Option<ProviderKeys>,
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
            keys: None,
            heartbeat: HEARTBEAT,
        }
    }
}

pub struct Running {
    pub port: u16,
    shutdown: oneshot::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}

impl Running {
    pub fn stop(self) {
        let _ = self.shutdown.send(());
        if self.thread.join().is_err() {
            log::error!("the backend thread panicked");
        }
    }
}

pub fn start(config: Config) -> Result<Running> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, config.port))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let path = if config.db_url.is_empty() {
        db::default_path()
    } else {
        db::path_from_url(&config.db_url)?
    };
    let db = Arc::new(Db::open(&path)?);
    let tasks = Arc::new(TaskService::new(db.clone(), config.clock));
    let llm = load_config()?;
    let providers = llm.providers.clone().into();
    let keys = config.keys.unwrap_or_else(ProviderKeys::from_env);
    let completer: Arc<dyn llm::Completer> = match config.completer {
        Some(completer) => completer,
        None => Arc::new(LlmChain::new(llm, keys.clone(), db.clone())),
    };
    let chat = Arc::new(ChatService::new(db.clone(), completer, tasks.clone()));
    let app = api::router(AppState {
        db,
        tasks: tasks.clone(),
        chat,
        token: config.token.into(),
        keys,
        providers,
    });
    tasks.begin_run()?;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = {
        let _inside = runtime.enter();
        tokio::net::TcpListener::from_std(listener)?
    };
    let (shutdown, stopped) = oneshot::channel();
    let every = config.heartbeat;
    let thread = std::thread::Builder::new()
        .name("kabtak-backend".into())
        .spawn(move || {
            runtime.block_on(serve(listener, app, tasks, every, stopped));
            runtime.shutdown_background();
        })?;
    Ok(Running {
        port,
        shutdown,
        thread,
    })
}

async fn serve(
    listener: tokio::net::TcpListener,
    app: axum::Router,
    tasks: Arc<TaskService>,
    every: Duration,
    stopped: oneshot::Receiver<()>,
) {
    let beating = tokio::spawn(beat_forever(tasks.clone(), every));
    let (drain, draining) = oneshot::channel::<()>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async {
        let _ = draining.await;
    });
    let deadline = async {
        let _ = stopped.await;
        let _ = drain.send(());
        tokio::time::sleep(SHUTDOWN_GRACE).await;
    };
    tokio::select! {
        served = std::future::IntoFuture::into_future(server) => {
            if let Err(error) = served {
                log::error!("the server failed: {error}");
            }
        }
        () = deadline => {}
    }
    beating.abort();
    beat_once(&tasks);
}

async fn beat_forever(tasks: Arc<TaskService>, every: Duration) {
    loop {
        tokio::time::sleep(every).await;
        let tasks = tasks.clone();
        if let Err(error) = tokio::task::spawn_blocking(move || beat_once(&tasks)).await {
            log::warn!("heartbeat failed: {error}");
        }
    }
}

fn beat_once(tasks: &TaskService) {
    if let Err(error) = tasks.heartbeat() {
        log::warn!("heartbeat failed: {error}");
    }
}
