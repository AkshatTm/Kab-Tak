use std::sync::{Arc, Barrier};

use chrono::{NaiveDate, TimeDelta};
use kabtak_backend::Error;
use kabtak_backend::db::Db;
use kabtak_backend::db::rows::{Event, Session};
use kabtak_backend::time::{At, Clock};
use kabtak_backend::timer::inputs::{
    CompletedPart, PartIn, PauseIn, StopIn, TaskCreate, TaskPatch,
};
use kabtak_backend::timer::service::TaskService;
use tempfile::TempDir;

use crate::common::{FakeClock, temp_db};

pub struct Env {
    _dir: TempDir,
    pub db: Arc<Db>,
    pub clock: Arc<FakeClock>,
    pub svc: TaskService,
}

impl Env {
    pub fn new() -> Self {
        let (dir, db, _) = temp_db();
        let clock = FakeClock::new();
        let svc = TaskService::new(db.clone(), clock.clone());
        Self {
            _dir: dir,
            db,
            clock,
            svc,
        }
    }

    pub fn restarted(&self) -> TaskService {
        TaskService::new(self.db.clone(), self.clock.clone())
    }

    pub fn mk(&self, title: &str, estimate: Option<i64>) -> String {
        self.svc
            .create_task(&card(title, estimate))
            .unwrap()
            .task
            .id
    }

    pub fn events(&self) -> Vec<Event> {
        self.db
            .read(|c| Event::select(c, "ORDER BY rowid", []))
            .unwrap()
    }

    pub fn sessions(&self) -> Vec<Session> {
        self.db
            .read(|c| Session::select(c, "ORDER BY start_at", []))
            .unwrap()
    }

    pub fn first_part_type(&self) -> String {
        self.svc.part_types().unwrap()[0].id.clone()
    }
}

pub fn card(title: &str, estimate: Option<i64>) -> TaskCreate {
    TaskCreate {
        title: title.into(),
        raw_text: None,
        category_id: None,
        estimate_min: estimate,
        tentative: false,
        familiarity: None,
        source: "manual".into(),
        parts: Vec::new(),
        client_key: None,
    }
}

pub fn stop_as(outcome: &str) -> StopIn {
    StopIn {
        outcome: outcome.into(),
        completed_parts: Vec::new(),
        at: None,
        recovered: false,
    }
}

pub fn pause_at(at: At) -> PauseIn {
    PauseIn {
        at: Some(at),
        idle: false,
    }
}

#[test]
fn lifecycle_numbers() {
    let env = Env::new();
    let id = env.mk("t", Some(60));
    assert_eq!(env.svc.get_task(&id).unwrap().task.status, "ready");
    env.svc.start(&id).unwrap();
    env.clock.advance(10.0);
    env.svc.pause(&id, &PauseIn::default()).unwrap();
    env.clock.advance(5.0);
    env.svc.resume(&id).unwrap();
    env.clock.advance(10.0);
    let done = env.svc.stop(&id, &stop_as("done")).unwrap().task;
    assert_eq!(
        (done.status.as_str(), done.active_min, done.wall_min),
        ("stopped", Some(20.0), Some(25.0))
    );
    assert_eq!(done.outcome.as_deref(), Some("done"));
    assert!(done.started_at.is_some() && done.stopped_at.is_some());
}

#[test]
fn draft_cannot_start_and_estimate_flips_to_ready() {
    let env = Env::new();
    let id = env.mk("t", None);
    assert_eq!(env.svc.get_task(&id).unwrap().task.status, "draft");
    assert!(matches!(
        env.svc.start(&id),
        Err(Error::InvalidTransition(_))
    ));
    let patch = TaskPatch {
        estimate_min: Some(Some(30)),
        ..Default::default()
    };
    assert_eq!(
        env.svc.update_task(&id, &patch).unwrap().task.status,
        "ready"
    );
    env.svc.start(&id).unwrap();
}

#[test]
fn patch_rules() {
    let env = Env::new();
    let id = env.mk("t", Some(30));
    for patch in [
        TaskPatch {
            title: Some(None),
            ..Default::default()
        },
        TaskPatch {
            tentative: Some(None),
            ..Default::default()
        },
        TaskPatch {
            category_id: Some(Some("nope".into())),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            env.svc.update_task(&id, &patch),
            Err(Error::BadInput(_))
        ));
    }
    let kept = TaskPatch {
        estimate_min: Some(None),
        ..Default::default()
    };
    assert_eq!(
        env.svc.update_task(&id, &kept).unwrap().task.estimate_min,
        Some(30)
    );
    assert_eq!(env.events().len(), 1);
    let patch = TaskPatch {
        title: Some(Some("new".into())),
        familiarity: Some(Some("new".into())),
        parts: Some(vec![PartIn {
            part_type_id: env.first_part_type(),
            planned_qty: 2.0,
        }]),
        ..Default::default()
    };
    let view = env.svc.update_task(&id, &patch).unwrap();
    assert_eq!((view.task.title.as_str(), view.parts.len()), ("new", 1));
    assert_eq!(
        env.events()[1].payload_json,
        serde_json::json!({"fields": ["familiarity", "title", "parts"]})
    );
    env.svc.start(&id).unwrap();
    let late = TaskPatch {
        estimate_min: Some(Some(45)),
        ..Default::default()
    };
    assert!(matches!(
        env.svc.update_task(&id, &late),
        Err(Error::InvalidTransition(_))
    ));
}

#[test]
fn second_start_conflicts() {
    let env = Env::new();
    let (a, b) = (env.mk("a", Some(60)), env.mk("b", Some(60)));
    env.svc.start(&a).unwrap();
    assert!(matches!(env.svc.start(&b), Err(Error::AlreadyRunning(other)) if other == a));
    env.svc.pause(&a, &PauseIn::default()).unwrap();
    env.svc.start(&b).unwrap();
    assert!(matches!(env.svc.resume(&a), Err(Error::AlreadyRunning(_))));
}

#[test]
fn events_match_transitions() {
    let env = Env::new();
    let id = env.mk("t", Some(60));
    env.svc.start(&id).unwrap();
    env.clock.advance(1.0);
    env.svc.pause(&id, &PauseIn::default()).unwrap();
    env.svc.resume(&id).unwrap();
    env.svc.stop(&id, &stop_as("partly")).unwrap();
    let events = env.events();
    let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "task_created",
            "task_started",
            "task_paused",
            "task_resumed",
            "task_stopped"
        ]
    );
    assert_eq!(
        events[1].payload_json,
        serde_json::json!({"at": "2026-01-01T12:00:00+00:00"})
    );
}

#[test]
fn at_validation_and_stop_from_paused() {
    let env = Env::new();
    let id = env.mk("t", Some(60));
    let t0 = env.clock.now();
    env.svc.start(&id).unwrap();
    env.clock.advance(10.0);
    for at in [
        t0 - TimeDelta::minutes(1),
        env.clock.now() + TimeDelta::minutes(1),
    ] {
        assert!(matches!(
            env.svc.pause(&id, &pause_at(At::Aware(at))),
            Err(Error::InvalidAt(_))
        ));
    }
    assert!(matches!(
        env.svc.pause(&id, &pause_at(At::Naive(t0.naive_utc()))),
        Err(Error::BadInput(_))
    ));
    env.svc
        .pause(&id, &pause_at(At::Aware(t0 + TimeDelta::minutes(8))))
        .unwrap();
    env.clock.advance(30.0);
    let done = env.svc.stop(&id, &stop_as("done")).unwrap().task;
    assert_eq!((done.active_min, done.wall_min), (Some(8.0), Some(40.0)));
}

#[test]
fn parts_and_completed_parts() {
    let env = Env::new();
    let mut data = card("p", Some(30));
    data.parts = vec![PartIn {
        part_type_id: env.first_part_type(),
        planned_qty: 5.0,
    }];
    let view = env.svc.create_task(&data).unwrap();
    env.svc.start(&view.task.id).unwrap();
    let mut body = stop_as("partly");
    body.completed_parts = vec![CompletedPart {
        part_id: view.parts[0].id.clone(),
        completed_qty: 3.0,
    }];
    let out = env.svc.stop(&view.task.id, &body).unwrap();
    assert_eq!(out.parts[0].completed_qty, Some(3.0));
}

#[test]
fn unknown_references_are_rejected() {
    let env = Env::new();
    let mut data = card("t", Some(30));
    data.category_id = Some("nope".into());
    assert!(matches!(
        env.svc.create_task(&data),
        Err(Error::BadInput(_))
    ));
    data.category_id = None;
    data.parts = vec![PartIn {
        part_type_id: "nope".into(),
        planned_qty: 1.0,
    }];
    assert!(matches!(
        env.svc.create_task(&data),
        Err(Error::BadInput(_))
    ));
    let id = env.mk("t", Some(60));
    env.svc.start(&id).unwrap();
    let mut body = stop_as("done");
    body.completed_parts = vec![CompletedPart {
        part_id: "nope".into(),
        completed_qty: 1.0,
    }];
    assert!(matches!(env.svc.stop(&id, &body), Err(Error::BadInput(_))));
    assert_eq!(env.svc.get_task(&id).unwrap().task.status, "running");
}

#[test]
fn running_and_list_by_study_day() {
    let env = Env::new();
    assert!(env.svc.running_task().unwrap().is_none());
    env.mk("afternoon", Some(60));
    env.clock.advance(7.0 * 60.0);
    let night = env.mk("night", Some(60));
    env.svc.start(&night).unwrap();
    let running = env.svc.running_task().unwrap().unwrap();
    assert_eq!(running.task.id, night);
    assert!(running.open_session_start.is_some());
    env.clock.advance(3.5 * 60.0);
    env.mk("morning", Some(60));
    let titles = |day: Option<u32>| -> Vec<String> {
        let day = day.map(|d| NaiveDate::from_ymd_opt(2026, 1, d).unwrap());
        env.svc
            .list_tasks(day)
            .unwrap()
            .into_iter()
            .map(|v| v.task.title)
            .collect()
    };
    assert_eq!(titles(Some(1)), ["afternoon", "night"]);
    assert_eq!(titles(Some(2)), ["morning"]);
    assert_eq!(titles(None), ["morning"]);
}

#[test]
fn unknown_id() {
    let env = Env::new();
    assert!(matches!(env.svc.get_task("nope"), Err(Error::NotFound(id)) if id == "nope"));
}

#[test]
fn seeded_reads_are_ordered_and_idle_has_a_default() {
    let env = Env::new();
    let names: Vec<String> = env
        .svc
        .categories()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(
        names,
        [
            "Admin",
            "Assignment",
            "DSA",
            "Project coding",
            "Theory subject"
        ]
    );
    assert_eq!(env.svc.part_types().unwrap()[0].key, "assignment");
    assert_eq!(env.svc.idle_after_min().unwrap(), 10);
    for stored in [serde_json::json!(3), serde_json::json!("3")] {
        env.db
            .write(|tx| kabtak_backend::db::rows::put_setting(tx, "idle_after_min", &stored))
            .unwrap();
        assert_eq!(env.svc.idle_after_min().unwrap(), 3);
    }
}

#[test]
fn concurrent_start_exactly_one_wins() {
    let env = Env::new();
    let ids = [env.mk("a", Some(60)), env.mk("b", Some(60))];
    let barrier = Barrier::new(2);
    let won: Vec<bool> = std::thread::scope(|scope| {
        let threads: Vec<_> = ids
            .iter()
            .map(|id| {
                let (barrier, svc) = (&barrier, &env.svc);
                scope.spawn(move || {
                    barrier.wait();
                    match svc.start(id) {
                        Ok(_) => true,
                        Err(Error::AlreadyRunning(_)) => false,
                        Err(other) => panic!("{other}"),
                    }
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(won.iter().filter(|w| **w).count(), 1);
    assert_eq!(
        env.sessions().iter().filter(|s| s.end_at.is_none()).count(),
        1
    );
}
