use chrono::TimeDelta;
use kabtak_backend::Error;
use kabtak_backend::timer::inputs::PauseIn;
use kabtak_backend::timer::machine::{Status, Task, pause, resume, start, undo};
use proptest::prelude::*;

use crate::common::utc;
use crate::service::{Env, card, stop_as};

fn fresh(status: Status) -> Task {
    Task {
        status,
        estimate_min: Some(30),
        sessions: Vec::new(),
        stopped_at: None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn undo_restores_the_state_before_the_command(commands in prop::collection::vec(0..3u8, 0..12)) {
        let mut task = fresh(Status::Ready);
        let mut now = utc(2026, 1, 1, 0, 0);
        for command in commands {
            now += TimeDelta::minutes(1);
            let (name, after) = match command {
                0 => ("start", start(&task, now)),
                1 => ("pause", pause(&task, now, None)),
                _ => ("resume", resume(&task, now)),
            };
            if let Ok(after) = after {
                prop_assert_eq!(undo(&after, name).unwrap(), task);
                task = after;
            }
        }
    }
}

#[test]
fn nothing_to_undo_in_other_states() {
    for status in [Status::Draft, Status::Ready, Status::Stopped] {
        for command in ["start", "pause", "resume", "stop"] {
            assert!(matches!(
                undo(&fresh(status), command),
                Err(Error::InvalidTransition(_))
            ));
        }
    }
}

fn mk(env: &Env, title: &str) -> String {
    env.mk(title, Some(60))
}

fn nothing_to_undo(env: &Env) -> bool {
    matches!(env.svc.undo(), Err(Error::InvalidTransition(_)))
}

#[test]
fn undo_start() {
    let env = Env::new();
    let id = mk(&env, "t");
    env.svc.start(&id).unwrap();
    let view = env.svc.undo().unwrap();
    assert_eq!((view.task.id, view.task.status.as_str()), (id, "ready"));
    assert_eq!(view.task.started_at, None);
    assert!(env.sessions().is_empty());
    let undone = env.events().pop().unwrap();
    assert_eq!(undone.kind, "timer_undone");
    assert_eq!(undone.payload_json, serde_json::json!({"undid": "start"}));
}

#[test]
fn undo_pause_counts_no_gap_and_survives_a_restart() {
    let env = Env::new();
    let id = mk(&env, "t");
    env.svc.start(&id).unwrap();
    env.clock.advance(10.0);
    env.svc.pause(&id, &PauseIn::default()).unwrap();
    env.clock.advance(5.0);
    assert_eq!(env.svc.undo().unwrap().task.status, "running");
    env.clock.advance(5.0);
    let done = env.restarted().stop(&id, &stop_as("done")).unwrap();
    assert_eq!(done.task.active_min, Some(20.0));
}

#[test]
fn undo_resume() {
    let env = Env::new();
    let id = mk(&env, "t");
    env.svc.start(&id).unwrap();
    env.clock.advance(10.0);
    env.svc.pause(&id, &PauseIn::default()).unwrap();
    env.clock.advance(5.0);
    env.svc.resume(&id).unwrap();
    let view = env.svc.undo().unwrap();
    assert_eq!(
        (
            view.task.status.as_str(),
            view.closed_min,
            view.open_session_start
        ),
        ("paused", 10.0, None)
    );
    assert_eq!(env.sessions().len(), 1);
}

#[test]
fn only_one_level_and_never_an_older_task() {
    let env = Env::new();
    let (a, b) = (mk(&env, "a"), mk(&env, "b"));
    env.svc.start(&a).unwrap();
    env.svc.pause(&a, &PauseIn::default()).unwrap();
    env.svc.start(&b).unwrap();
    assert_eq!(env.svc.undo().unwrap().task.id, b);
    assert!(nothing_to_undo(&env));
    assert_eq!(env.svc.get_task(&a).unwrap().task.status, "paused");
}

#[test]
fn a_stop_cannot_be_undone() {
    let env = Env::new();
    let id = mk(&env, "t");
    assert!(nothing_to_undo(&env));
    env.svc.start(&id).unwrap();
    env.svc.stop(&id, &stop_as("done")).unwrap();
    assert!(nothing_to_undo(&env));
}

#[test]
fn current_task_and_closed_minutes() {
    let env = Env::new();
    assert!(env.svc.current_task().unwrap().is_none());
    let (a, b, c) = (mk(&env, "a"), mk(&env, "b"), mk(&env, "c"));
    for id in [&b, &c, &a] {
        env.svc.start(id).unwrap();
        env.clock.advance(1.0);
        env.svc.pause(id, &PauseIn::default()).unwrap();
    }
    assert_eq!(env.svc.current_task().unwrap().unwrap().task.id, a);
    env.svc.resume(&b).unwrap();
    env.clock.advance(2.0);
    env.svc.pause(&b, &PauseIn::default()).unwrap();
    env.svc.resume(&b).unwrap();
    env.clock.advance(7.0);
    let current = env.svc.current_task().unwrap().unwrap();
    assert_eq!((current.task.id, current.closed_min), (b, 3.0));
    assert!(current.open_session_start.is_some());
}

#[test]
fn ready_task_is_the_newest_with_a_guess() {
    let env = Env::new();
    assert!(env.svc.ready_task().unwrap().is_none());
    mk(&env, "older");
    env.clock.advance(1.0);
    let newer = mk(&env, "newer");
    env.clock.advance(1.0);
    env.svc.create_task(&card("draft", None)).unwrap();
    assert_eq!(env.svc.ready_task().unwrap().unwrap().task.id, newer);
}

#[test]
fn a_bare_start_prefers_a_firm_task_over_a_newer_maybe() {
    let env = Env::new();
    let firm = mk(&env, "firm");
    env.clock.advance(1.0);
    let mut data = card("maybe", Some(20));
    data.tentative = true;
    let maybe = env.svc.create_task(&data).unwrap().task.id;
    assert_eq!(env.svc.ready_task().unwrap().unwrap().task.id, firm);
    env.svc.start(&firm).unwrap();
    assert_eq!(env.svc.ready_task().unwrap().unwrap().task.id, maybe);
}
