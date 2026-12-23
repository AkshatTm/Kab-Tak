use kabtak_backend::Error;
use kabtak_backend::db::rows::{Prediction, Task, TaskPart};
use kabtak_backend::timer::inputs::{PartIn, PauseIn, RetroIn};

use crate::service::Env;

fn retro(active_min: i64) -> RetroIn {
    RetroIn {
        title: "CN unit 1".into(),
        raw_text: None,
        category_id: None,
        estimate_min: Some(30),
        active_min,
        outcome: "done".into(),
        parts: Vec::new(),
        client_key: Some("k1".into()),
    }
}

#[test]
fn retro_is_stored_without_sessions_or_prediction() {
    let env = Env::new();
    let mut body = retro(45);
    body.category_id = Some(env.svc.categories().unwrap()[0].id.clone());
    body.parts = vec![PartIn {
        part_type_id: env.first_part_type(),
        planned_qty: 2.0,
    }];
    let first = env.svc.log_retro(&body).unwrap().task;
    assert_eq!(
        (
            first.source.as_str(),
            first.status.as_str(),
            first.outcome.as_deref()
        ),
        ("retro", "stopped", Some("done"))
    );
    assert_eq!((first.active_min, first.started_at), (Some(45.0), None));
    body.active_min = 50;
    let again = env.svc.log_retro(&body).unwrap().task;
    assert_eq!((again.id, again.active_min), (first.id.clone(), Some(50.0)));
    let count = |n: usize, expected: usize| assert_eq!(n, expected);
    count(env.db.read(|c| Task::select(c, "", [])).unwrap().len(), 1);
    count(
        env.db.read(|c| TaskPart::select(c, "", [])).unwrap().len(),
        1,
    );
    count(env.sessions().len(), 0);
    count(
        env.db
            .read(|c| Prediction::select(c, "", []))
            .unwrap()
            .len(),
        0,
    );
    assert_eq!(
        env.events()[0].payload_json,
        serde_json::json!({"active_min": 45})
    );
    let listed = env.svc.list_tasks(None).unwrap();
    assert_eq!((listed.len(), &listed[0].task.id), (1, &first.id));
}

#[test]
fn a_retro_cannot_overwrite_another_task_or_use_unknown_refs() {
    let env = Env::new();
    let mut data = crate::service::card("t", Some(30));
    data.client_key = Some("k1".into());
    env.svc.create_task(&data).unwrap();
    assert!(matches!(
        env.svc.log_retro(&retro(10)),
        Err(Error::InvalidTransition(_))
    ));
    let mut bad = retro(10);
    bad.category_id = Some("nope".into());
    assert!(matches!(env.svc.log_retro(&bad), Err(Error::BadInput(_))));
}

#[test]
fn an_idle_pause_is_recorded_as_idle() {
    let env = Env::new();
    let id = env.mk("x", Some(5));
    let started = env.svc.start(&id).unwrap().open_session_start.unwrap();
    let body = PauseIn {
        at: Some(kabtak_backend::time::At::Aware(started)),
        idle: true,
    };
    assert_eq!(env.svc.pause(&id, &body).unwrap().task.status, "paused");
    assert_eq!(env.sessions()[0].end_reason.as_deref(), Some("idle"));
}
