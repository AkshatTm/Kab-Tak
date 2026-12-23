use std::net::TcpStream;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};

use kabtak_backend::db::rows::{Prediction, get_setting};
use kabtak_backend::llm::config::ProviderKeys;
use kabtak_backend::llm::vault::{Credential, CredentialStore};
use kabtak_backend::llm::{Check, Completer, Message};
use kabtak_backend::time::{Clock, to_iso};
use kabtak_backend::{Result, TOKEN_HEADER, start};
use serde_json::{Value, json};

use crate::common::{FakeClock, temp_db};
use crate::server::{Server, TOKEN, config, send};

fn last_seen(server: &Server) -> Option<Value> {
    server.db.read(|c| get_setting(c, "last_seen_at")).unwrap()
}

#[test]
fn start_serves_a_migrated_database_and_stop_closes_the_port() {
    let mut server = Server::new();
    let port = server.port();
    assert_ne!(port, 0);
    assert_eq!(server.get("/api/categories").as_array().unwrap().len(), 5);
    server.stop();
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}

#[test]
fn start_fails_instead_of_panicking() {
    let (dir, _db, _) = temp_db();
    let blocker = dir.path().join("a-file");
    std::fs::write(&blocker, "x").unwrap();
    let unusable = format!("sqlite:///{}", blocker.join("x.db").display());
    for url in [unusable.as_str(), "postgres://nope"] {
        assert!(start(config(url, FakeClock::new())).is_err(), "{url}");
    }
    let server = Server::new();
    let mut taken = config(&server.url, server.clock.clone());
    taken.port = server.port();
    assert!(start(taken).is_err());
}

#[test]
fn shutdown_writes_a_last_heartbeat() {
    let mut server = Server::new();
    server.clock.advance(7.0);
    server.stop();
    assert_eq!(last_seen(&server), Some(to_iso(server.clock.now()).into()));
}

#[test]
fn the_heartbeat_survives_failing_beats() {
    let server = Server::with(
        Arc::new(crate::chat_outcome::fake::FakeLlm),
        Duration::from_millis(20),
    );
    server
        .db
        .lock()
        .execute_batch(
            "CREATE TRIGGER no_insert BEFORE INSERT ON settings \
             WHEN NEW.key = 'last_seen_at' BEGIN SELECT RAISE(ABORT, 'broken'); END;
             CREATE TRIGGER no_update BEFORE UPDATE ON settings \
             WHEN NEW.key = 'last_seen_at' BEGIN SELECT RAISE(ABORT, 'broken'); END;",
        )
        .unwrap();
    let before = last_seen(&server);
    server.clock.advance(1.0);
    sleep(Duration::from_millis(150));
    assert_eq!(last_seen(&server), before);
    server
        .db
        .lock()
        .execute_batch("DROP TRIGGER no_insert; DROP TRIGGER no_update")
        .unwrap();
    let want = Some(Value::from(to_iso(server.clock.now())));
    let deadline = Instant::now() + Duration::from_secs(10);
    while last_seen(&server) != want {
        assert!(Instant::now() < deadline, "the heartbeat never came back");
        sleep(Duration::from_millis(20));
    }
}

struct Slow(Mutex<Sender<()>>);

impl Completer for Slow {
    fn complete_raw(
        &self,
        _: &'static str,
        _: &[Message],
        _: &mut Check<'_>,
    ) -> Result<Option<String>> {
        let _ = self.0.lock().unwrap().send(());
        sleep(Duration::from_secs(8));
        Ok(None)
    }
}

#[test]
fn stop_does_not_wait_for_a_slow_request() {
    let (asked, waiting) = channel();
    let mut server = Server::with(Arc::new(Slow(Mutex::new(asked))), Duration::from_secs(3600));
    let port = server.port();
    let client = std::thread::spawn(move || {
        let _ = std::panic::catch_unwind(|| {
            let token = [(TOKEN_HEADER, TOKEN)];
            send(
                port,
                "POST",
                "/api/chat",
                &token,
                Some(r#"{"text":"slow"}"#),
            )
        });
    });
    waiting.recv_timeout(Duration::from_secs(10)).unwrap();
    let started = Instant::now();
    server.stop();
    assert!(started.elapsed() < Duration::from_secs(5));
    client.join().unwrap();
}

struct NoVault;

impl CredentialStore for NoVault {
    fn read(&self, _: &str) -> std::result::Result<Option<Credential>, u32> {
        Ok(None)
    }
}

#[test]
fn without_a_completer_the_real_provider_chain_is_used() {
    let (_dir, _db, path) = temp_db();
    let url = format!("sqlite:///{}", path.display());
    let mut config = config(&url, FakeClock::new());
    config.keys = Some(ProviderKeys::new(Default::default(), Box::new(NoVault)));
    let running = start(config).unwrap();
    let token = [(TOKEN_HEADER, TOKEN)];
    let body = r#"{"text":"graph problems 40 min"}"#;
    let reply = send(running.port, "POST", "/api/chat", &token, Some(body));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.json()["parsed"], false);
    let said = reply.json()["reply"].as_str().unwrap().to_owned();
    assert!(said.contains("no API key is configured"), "{said}");
    running.stop();
}

#[test]
fn every_level_is_computed_by_the_running_backend() {
    let server = Server::new();
    let dsa = server.get("/api/categories")[2]["id"].clone();
    let kind = server.get("/api/part-types")[0]["id"].clone();
    let body = json!({
        "title": "t",
        "estimate_min": 10,
        "category_id": dsa,
        "parts": [{"part_type_id": kind, "planned_qty": 1}],
    });
    for _ in 0..3 {
        let made = server.post("/api/tasks", body.clone(), 201);
        let id = made["id"].as_str().unwrap();
        server.post(&format!("/api/tasks/{id}/start"), json!({}), 200);
        server.work(2);
        server.post(
            &format!("/api/tasks/{id}/stop"),
            json!({"outcome": "done"}),
            200,
        );
    }
    let last = server.post("/api/tasks", body, 201);
    let id = last["id"].as_str().unwrap();
    let found = server
        .db
        .read(|c| Prediction::select(c, "WHERE task_id = ?1 ORDER BY model_level", [id]))
        .unwrap();
    let levels: Vec<&str> = found.iter().map(|p| p.model_level.as_str()).collect();
    assert_eq!(levels, ["A", "B", "C"]);
    for prediction in found {
        assert!((prediction.point_min - 2.0).abs() < 1e-6);
    }
}
