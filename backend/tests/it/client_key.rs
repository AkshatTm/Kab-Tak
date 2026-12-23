use kabtak_backend::Error;

use crate::service::{Env, card};

fn keyed(
    title: &str,
    estimate: Option<i64>,
    key: &str,
) -> kabtak_backend::timer::inputs::TaskCreate {
    let mut data = card(title, estimate);
    data.client_key = Some(key.into());
    data
}

#[test]
fn same_client_key_returns_the_same_task() {
    let env = Env::new();
    let data = keyed("t", Some(30), "k1");
    let a = env.svc.create_task(&data).unwrap();
    let b = env.svc.create_task(&data).unwrap();
    assert_eq!(a.task.id, b.task.id);
    assert_eq!(env.events().len(), 1);
    assert_eq!(env.svc.list_tasks(None).unwrap().len(), 1);
}

#[test]
fn different_or_missing_client_keys_make_new_tasks() {
    let env = Env::new();
    let ids: std::collections::HashSet<String> = [
        keyed("t", None, "k1"),
        keyed("t", None, "k2"),
        card("t", None),
        card("t", None),
    ]
    .iter()
    .map(|data| env.svc.create_task(data).unwrap().task.id)
    .collect();
    assert_eq!(ids.len(), 4);
}

#[test]
fn concurrent_same_client_key_makes_one_task() {
    let env = Env::new();
    let ids: std::collections::HashSet<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let svc = &env.svc;
                scope.spawn(move || svc.create_task(&keyed("t", None, "race")).unwrap().task.id)
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(ids.len(), 1);
}

#[test]
fn retry_keeps_edits_made_before_the_start() {
    let env = Env::new();
    let a = env.svc.create_task(&keyed("old", Some(30), "k")).unwrap();
    let b = env.svc.create_task(&keyed("new", Some(45), "k")).unwrap();
    assert_eq!(
        (b.task.id, b.task.title.as_str(), b.task.estimate_min),
        (a.task.id, "new", Some(45))
    );
    assert_eq!(
        env.events()[1].payload_json,
        serde_json::json!({"fields": ["estimate_min", "title"]})
    );
}

#[test]
fn retry_never_changes_a_started_task() {
    let env = Env::new();
    let data = keyed("old", Some(30), "k");
    let a = env.svc.create_task(&data).unwrap();
    env.svc.start(&a.task.id).unwrap();
    assert_eq!(env.svc.create_task(&data).unwrap().task.id, a.task.id);
    assert!(matches!(
        env.svc.create_task(&keyed("new", Some(45), "k")),
        Err(Error::InvalidTransition(_))
    ));
    let after = env.svc.get_task(&a.task.id).unwrap().task;
    assert_eq!(
        (
            after.title.as_str(),
            after.estimate_min,
            after.status.as_str()
        ),
        ("old", Some(30), "running")
    );
}
