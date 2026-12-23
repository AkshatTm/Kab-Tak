use std::sync::Arc;

use kabtak_backend::{TOKEN_HEADER, start};
use serde_json::json;

use crate::common::{FakeClock, temp_db};
use crate::server::{Server, config, send};

#[test]
fn health_needs_the_right_token() {
    let server = Server::new();
    let health = server.get("/api/health");
    assert_eq!(health["status"], "ok");
    assert_eq!(health["db"], "ok");
    let wrong = [(TOKEN_HEADER, "nope")];
    let reply = send(server.port(), "GET", "/api/health", &wrong, None);
    assert_eq!(reply.status, 401);
    assert_eq!(reply.json(), json!({"detail": "invalid token"}));
}

#[test]
fn an_empty_token_rejects_everything() {
    let (_dir, _db, path) = temp_db();
    let url = format!("sqlite:///{}", path.display());
    let mut config = config(&url, FakeClock::new());
    config.token = String::new();
    config.completer = Some(Arc::new(crate::chat_outcome::fake::FakeLlm));
    let running = start(config).unwrap();
    let empty = [(TOKEN_HEADER, "")];
    assert_eq!(
        send(running.port, "GET", "/api/health", &empty, None).status,
        401
    );
    running.stop();
}

#[test]
fn only_known_origins_are_allowed() {
    let server = Server::new();
    for (origin, allowed) in [
        ("http://localhost:5173", true),
        ("http://tauri.localhost", true),
        ("http://evil.example", false),
    ] {
        let headers = [("Origin", origin)];
        let reply = send(server.port(), "GET", "/api/health", &headers, None);
        let echoed = reply.headers.get("access-control-allow-origin");
        assert_eq!(echoed.is_some_and(|got| got == origin), allowed, "{origin}");
        assert_eq!(echoed.is_some(), allowed, "{origin}");
        assert_eq!(reply.headers.get("vary").unwrap(), "Origin");
    }
}
