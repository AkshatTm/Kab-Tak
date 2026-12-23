use kabtak_backend::db::rows::{Session, get_setting, put_setting};
use kabtak_backend::time::{Clock, to_api, to_iso};
use serde_json::{Value, json};

use crate::server::Server;

const QUESTION: &str = "answer \"Were you still working?\" first";

fn slept(server: &Server) -> String {
    let id = server.task("t");
    server.post(&format!("/api/tasks/{id}/start"), json!({}), 200);
    server.clock.advance(480.0);
    id
}

#[test]
fn a_refused_pause_over_http_names_the_question() {
    let server = Server::new();
    let id = slept(&server);
    let refused = server.post(&format!("/api/tasks/{id}/pause"), json!({}), 422);
    assert_eq!(refused["detail"], QUESTION);
    let said = server.post("/api/chat", json!({"text": "break"}), 422);
    assert_eq!(said["detail"], QUESTION);
}

#[test]
fn keep_going_over_http_can_leave_the_question() {
    let server = Server::new();
    let id = slept(&server);
    server.svc.heartbeat().unwrap();
    let keep = format!("/api/tasks/{id}/keep-going");
    server.post(&keep, json!({"answers_recovery": false}), 200);
    assert_ne!(server.get("/api/tasks/recovery"), Value::Null);
    server.post(&keep, json!({"answers_recovery": true}), 200);
    assert_eq!(server.get("/api/tasks/recovery"), Value::Null);
}

#[test]
fn recovery_routes_after_a_restart() {
    let mut server = Server::new();
    let id = server.task("G");
    server.post(&format!("/api/tasks/{id}/start"), json!({}), 200);
    server.clock.advance(2.0);
    server.stop();
    let shut_down = server.clock.now();
    server.clock.advance(600.0);
    server.boot();
    let found = server.get("/api/tasks/recovery");
    assert_eq!(found["task"]["id"], id.as_str());
    assert_eq!(found["reason"], "last_seen");
    assert_eq!(found["long_gap"], true);
    assert_eq!(found["suggested_at"], to_api(shut_down));
    assert_eq!(found["gap_end"], to_api(server.clock.now()));
}

#[test]
fn a_second_post_with_one_client_key_is_one_task() {
    let server = Server::new();
    let body = json!({"title": "t", "estimate_min": 60, "client_key": "abc"});
    let first = server.post("/api/tasks", body.clone(), 201);
    let second = server.post("/api/tasks", body, 201);
    assert_eq!(first["id"], second["id"]);
    assert_eq!(server.get("/api/tasks").as_array().unwrap().len(), 1);
    for bad in [String::new(), "x".repeat(65)] {
        server.post("/api/tasks", json!({"title": "t", "client_key": bad}), 422);
    }
}

#[test]
fn the_task_reply_never_carries_a_prediction() {
    let server = Server::new();
    let made = server.post("/api/tasks", json!({"title": "t", "estimate_min": 30}), 201);
    let id = made["id"].as_str().unwrap();
    let read = server.get(&format!("/api/tasks/{id}"));
    for key in ["prediction", "predictions", "point_min", "reveal"] {
        assert!(read.get(key).is_none(), "{key}");
    }
    for key in ["prediction", "predictions", "point_min"] {
        assert!(made.get(key).is_none(), "{key}");
    }
}

#[test]
fn a_failed_prediction_is_not_an_http_error() {
    let server = Server::new();
    server
        .db
        .lock()
        .execute_batch(
            "CREATE TRIGGER no_predictions BEFORE INSERT ON predictions \
             BEGIN SELECT RAISE(ABORT, 'broken'); END",
        )
        .unwrap();
    let made = server.post(
        "/api/tasks",
        json!({"title": "kept", "estimate_min": 30}),
        201,
    );
    assert_eq!(made["reveal"], Value::Null);
    let id = made["id"].as_str().unwrap();
    assert_eq!(server.get(&format!("/api/tasks/{id}"))["title"], "kept");
}

#[test]
fn an_idle_pause_over_http_is_recorded_as_idle() {
    let server = Server::new();
    assert_eq!(server.get("/api/settings"), json!({"idle_after_min": 10}));
    server
        .db
        .write(|tx| put_setting(tx, "idle_after_min", &3.into()))
        .unwrap();
    assert_eq!(server.get("/api/settings"), json!({"idle_after_min": 3}));
    let id = server.task("x");
    let started = server.post(&format!("/api/tasks/{id}/start"), json!({}), 200);
    let body = json!({"at": started["open_session_start"], "idle": true});
    let paused = server.post(&format!("/api/tasks/{id}/pause"), body, 200);
    assert_eq!(paused["status"], "paused");
    let sessions = server.db.read(|c| Session::select(c, "", [])).unwrap();
    assert_eq!(sessions[0].end_reason.as_deref(), Some("idle"));
    let seen = server.db.read(|c| get_setting(c, "last_seen_at")).unwrap();
    assert_eq!(seen, Some(to_iso(server.clock.now()).into()));
}
