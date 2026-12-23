use std::sync::Arc;
use std::time::Duration;

use kabtak_backend::db::Db;
use kabtak_backend::llm::Completer;
use kabtak_backend::llm::config::ProviderKeys;
use kabtak_backend::llm::vault::MemoryStore;
use kabtak_backend::timer::service::TaskService;
use kabtak_backend::{Config, Running, TOKEN_HEADER, start};
use serde_json::{Value, json};
use tempfile::TempDir;
use ureq::Agent;
use ureq::http::{HeaderMap, Request};

use crate::chat_outcome::fake::FakeLlm;
use crate::common::{FakeClock, temp_db};
use crate::openapi::conforms;

pub const TOKEN: &str = "t0k";

pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

pub struct Server {
    _dir: TempDir,
    pub url: String,
    pub db: Arc<Db>,
    pub clock: Arc<FakeClock>,
    pub svc: TaskService,
    pub vault: MemoryStore,
    completer: Arc<dyn Completer>,
    heartbeat: Duration,
    running: Option<Running>,
}

pub fn config(url: &str, clock: Arc<FakeClock>) -> Config {
    let mut config = Config::new(TOKEN);
    config.db_url = url.to_owned();
    config.clock = clock;
    config
}

pub fn send(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Reply {
    let agent: Agent = Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .allow_non_standard_methods(true)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut request = Request::builder()
        .method(method)
        .uri(format!("http://127.0.0.1:{port}{path}"));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = match body {
        Some(body) => {
            let request = request.header("content-type", "application/json");
            agent.run(request.body(body.as_bytes().to_vec()).unwrap())
        }
        None => agent.run(request.body(()).unwrap()),
    }
    .unwrap();
    let reply = Reply {
        status: response.status().as_u16(),
        headers: response.headers().clone(),
        body: response.body_mut().read_to_vec().unwrap(),
    };
    conforms(method, path, reply.status, &reply.body);
    reply
}

impl Server {
    pub fn new() -> Self {
        Self::with(Arc::new(FakeLlm), Duration::from_secs(3600))
    }

    pub fn with(completer: Arc<dyn Completer>, heartbeat: Duration) -> Self {
        let (dir, db, path) = temp_db();
        let clock = FakeClock::new();
        let url = format!("sqlite:///{}", path.display()).replace('\\', "/");
        let svc = TaskService::new(db.clone(), clock.clone());
        let mut server = Self {
            _dir: dir,
            url,
            db,
            clock,
            svc,
            vault: MemoryStore::default(),
            completer,
            heartbeat,
            running: None,
        };
        server.boot();
        server
    }

    pub fn boot(&mut self) {
        let mut config = config(&self.url, self.clock.clone());
        config.completer = Some(self.completer.clone());
        config.heartbeat = self.heartbeat;
        let vault = Box::new(self.vault.clone());
        config.keys = Some(ProviderKeys::new(Default::default(), vault));
        self.running = Some(start(config).unwrap());
    }

    pub fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop();
        }
    }

    pub fn port(&self) -> u16 {
        self.running.as_ref().unwrap().port
    }

    pub fn call(&self, method: &str, path: &str, body: Option<Value>) -> Reply {
        let body = body.map(|body| body.to_string());
        let token = [(TOKEN_HEADER, TOKEN)];
        send(self.port(), method, path, &token, body.as_deref())
    }

    pub fn get(&self, path: &str) -> Value {
        let reply = self.call("GET", path, None);
        assert_eq!(reply.status, 200, "{path}");
        reply.json()
    }

    pub fn post(&self, path: &str, body: Value, status: u16) -> Value {
        let reply = self.call("POST", path, Some(body));
        let text = String::from_utf8_lossy(&reply.body);
        assert_eq!(reply.status, status, "{path}: {text}");
        reply.json()
    }

    pub fn task(&self, title: &str) -> String {
        let body = json!({"title": title, "estimate_min": 40});
        let made = self.post("/api/tasks", body, 201);
        made["id"].as_str().unwrap().to_owned()
    }

    pub fn work(&self, minutes: u32) {
        for _ in 0..minutes {
            self.clock.advance(1.0);
            self.svc.heartbeat().unwrap();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}
