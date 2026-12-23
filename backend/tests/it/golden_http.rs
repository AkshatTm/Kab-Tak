use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use kabtak_backend::api::{AppState, router};
use kabtak_backend::chat::service::ChatService;
use kabtak_backend::db::Db;
use kabtak_backend::db::rows::put_setting;
use kabtak_backend::llm::config::{ProviderKeys, load_config};
use kabtak_backend::llm::vault::MemoryStore;
use kabtak_backend::timer::service::TaskService;
use kabtak_backend::{TOKEN_HEADER, time::Clock};
use serde_json::Value;
use tower::ServiceExt;

use crate::chat_outcome::fake::FakeLlm;
use crate::common::{FakeClock, temp_db};
use crate::openapi::{conforms, operations, template};
use crate::server::{Server, TOKEN, send};

fn bind(want: &str, got: &str, ids: &mut HashMap<String, String>) {
    if want.starts_with("<id:") && want.ends_with('>') && want.matches('<').count() == 1 {
        ids.entry(want.to_owned()).or_insert_with(|| got.to_owned());
    }
}

fn fill(text: &str, ids: &HashMap<String, String>) -> String {
    ids.iter()
        .fold(text.to_owned(), |text, (name, id)| text.replace(name, id))
}

fn same(want: &Value, got: &Value, ids: &mut HashMap<String, String>, at: &str) -> Vec<String> {
    let differ = || vec![format!("{at}: want {want}, got {got}")];
    match (want, got) {
        (Value::Object(want_map), Value::Object(got_map)) => {
            if want_map.len() != got_map.len() || want_map.keys().any(|k| !got_map.contains_key(k))
            {
                return differ();
            }
            want_map
                .iter()
                .flat_map(|(k, v)| same(v, &got_map[k], ids, &format!("{at}.{k}")))
                .collect()
        }
        (Value::Array(want_list), Value::Array(got_list)) => {
            if want_list.len() != got_list.len() {
                return differ();
            }
            want_list
                .iter()
                .zip(got_list)
                .enumerate()
                .flat_map(|(i, (w, g))| same(w, g, ids, &format!("{at}[{i}]")))
                .collect()
        }
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            if (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0) {
                Vec::new()
            } else {
                differ()
            }
        }
        (Value::String(w), Value::String(g)) => {
            bind(w, g, ids);
            if fill(w, ids) == *g {
                Vec::new()
            } else {
                differ()
            }
        }
        _ if want == got => Vec::new(),
        _ => differ(),
    }
}

#[test]
fn golden_session_replays() {
    let golden: Value = serde_json::from_str(include_str!("../golden/http.json")).unwrap();
    let mut server = Server::new();
    let mut ids = HashMap::new();
    let mut hit = HashSet::new();
    let mut wrong = Vec::new();
    for (index, step) in golden["steps"].as_array().unwrap().iter().enumerate() {
        match step["action"].as_str() {
            Some("advance") => {
                server.clock.advance(step["minutes"].as_f64().unwrap());
            }
            Some("work") => server.work(step["minutes"].as_u64().unwrap() as u32),
            Some("restart") => {
                server.stop();
                server.boot();
            }
            Some("set_setting") => {
                let key = step["key"].as_str().unwrap();
                server
                    .db
                    .write(|tx| put_setting(tx, key, &step["value"]))
                    .unwrap();
            }
            Some("note") => {}
            Some(other) => panic!("unknown action {other}"),
            None => {
                let clock = step["clock"].as_str().unwrap();
                assert_eq!(
                    Some(server.clock.now()),
                    kabtak_backend::time::from_iso(clock)
                );
                let request = &step["request"];
                let method = request["method"].as_str().unwrap();
                let path = fill(request["path"].as_str().unwrap(), &ids);
                let mut headers: Vec<(&str, &str)> = request["headers"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str().unwrap()))
                    .collect();
                if let Some(token) = request["token"].as_str() {
                    headers.push((TOKEN_HEADER, token));
                }
                let body = match &request["body"] {
                    Value::Null => None,
                    Value::String(text) => Some(fill(text, &ids)),
                    other => Some(fill(&other.to_string(), &ids)),
                };
                let reply = send(server.port(), method, &path, &headers, body.as_deref());
                if reply.status < 300 {
                    hit.extend(template(method, &path).map(|t| (method.to_owned(), t)));
                }
                let at = format!("step {index} {method} {path}");
                if step["status"] != reply.status {
                    let text = String::from_utf8_lossy(&reply.body);
                    wrong.push(format!("{at}: status {} {text}", reply.status));
                    continue;
                }
                let mut got_headers: Vec<(String, String)> = reply
                    .headers
                    .iter()
                    .map(|(k, v)| (k.as_str().to_owned(), v.to_str().unwrap().to_owned()))
                    .filter(|(k, _)| {
                        k == "content-type"
                            || k == "content-disposition"
                            || k == "vary"
                            || k.starts_with("access-control-")
                    })
                    .collect();
                let mut want_headers: Vec<(String, String)> = step["headers"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                    .collect();
                got_headers.sort();
                want_headers.sort();
                if got_headers != want_headers {
                    wrong.push(format!("{at}: headers {got_headers:?}"));
                }
                let want = &step["response"];
                if want == "<binary>" {
                    assert!(!reply.body.is_empty());
                    continue;
                }
                let got = serde_json::from_slice(&reply.body).unwrap_or_else(|_| {
                    Value::String(String::from_utf8_lossy(&reply.body).into_owned())
                });
                if step["rng_dependent"] == true {
                    for key in ["buffer_min", "face_value", "drop", "p_fit"] {
                        wrong.extend(same(&want[key], &got[key], &mut ids, &at));
                    }
                } else {
                    wrong.extend(same(want, &got, &mut ids, &at));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}\n{} wrong",
        wrong.join("\n"),
        wrong.len()
    );
    let missed: Vec<_> = operations()
        .into_iter()
        .filter(|operation| !hit.contains(operation) && operation.1 != "/api/insights")
        .collect();
    assert!(missed.is_empty(), "never replayed: {missed:?}");
}

fn app(db: Arc<Db>) -> Router {
    let clock = FakeClock::new();
    let tasks = Arc::new(TaskService::new(db.clone(), clock));
    let chat = Arc::new(ChatService::new(
        db.clone(),
        Arc::new(FakeLlm),
        tasks.clone(),
    ));
    router(AppState {
        db,
        tasks,
        chat,
        token: TOKEN.into(),
        keys: ProviderKeys::new(Default::default(), Box::new(MemoryStore::default())),
        providers: load_config().unwrap().providers.into(),
    })
}

fn template_db() -> (tempfile::TempDir, PathBuf, [(&'static str, String); 4]) {
    let (dir, db, path) = temp_db();
    let tasks = TaskService::new(db.clone(), FakeClock::new());
    let category = tasks.categories().unwrap()[0].id.clone();
    let part = tasks.part_types().unwrap()[0].id.clone();
    let body = format!(
        r#"{{"title":"t","estimate_min":30,"parts":[{{"part_type_id":"{part}","planned_qty":2}}]}}"#
    );
    let data = kabtak_backend::validate::parse_body(body.as_bytes()).unwrap();
    let made = tasks.create_task(&data).unwrap();
    let ids = [
        ("{taskpart}", made.parts[0].id.clone()),
        ("{task}", made.task.id),
        ("{cat}", category),
        ("{part}", part),
    ];
    db.lock()
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    (dir, path, ids)
}

#[tokio::test]
async fn golden_validation_statuses_and_details_match_over_http() {
    let golden: Value = serde_json::from_str(include_str!("../golden/validation.json")).unwrap();
    let (dir, template, ids) = template_db();
    let fill = |text: &str| {
        ids.iter()
            .fold(text.to_owned(), |text, (name, id)| text.replace(name, id))
    };
    let mut wrong = Vec::new();
    for (index, case) in golden["http"].as_array().unwrap().iter().enumerate() {
        let path = dir.path().join(format!("case{index}.db"));
        std::fs::copy(&template, &path).unwrap();
        let method = case["method"].as_str().unwrap();
        let uri = fill(case["path"].as_str().unwrap());
        let body = case["body"].as_str().map(fill);
        let request = Request::builder()
            .method(method)
            .uri(&uri)
            .header(TOKEN_HEADER, TOKEN)
            .header("content-type", "application/json")
            .body(body.clone().map_or_else(Body::empty, Body::from))
            .unwrap();
        let response = app(Arc::new(Db::open(&path).unwrap()))
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        conforms(method, &uri, status, &bytes);
        let at = format!("{method} {uri} {body:?}");
        if case["status"] != status {
            let text = String::from_utf8_lossy(&bytes);
            wrong.push(format!(
                "{at}: want {}, got {status} {text}",
                case["status"]
            ));
        } else if status >= 400 {
            let got: Value = serde_json::from_slice(&bytes).unwrap();
            let want: Value = serde_json::from_str(&fill(&case["response"].to_string())).unwrap();
            if got != want {
                wrong.push(format!("{at}: want {want}, got {got}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}\n{} wrong",
        wrong.join("\n"),
        wrong.len()
    );
}
