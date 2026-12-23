use chrono::TimeDelta;
use kabtak_backend::calib::level_a::{Forecast, forecast};
use kabtak_backend::calib::service::{self as calib, HALF_LIFE, K, Mode};
use kabtak_backend::db::rows::{PartType, Prediction, Task, TaskPart, put_setting};
use kabtak_backend::time::{Clock, to_iso};
use kabtak_backend::timer::inputs::{CompletedPart, PartIn, RetroIn, TaskCreate, TaskPatch};
use serde_json::{Value, json};

use crate::common::utc;
use crate::service::{Env, card, stop_as};

pub fn category(env: &Env, name: &str) -> String {
    env.svc
        .categories()
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
        .id
}

pub fn predictions(env: &Env) -> Vec<Prediction> {
    env.db
        .read(|c| Prediction::select(c, "ORDER BY created_at, rowid", []))
        .unwrap()
}

pub fn put(env: &Env, key: &str, value: Value) {
    env.db.write(|c| put_setting(c, key, &value)).unwrap();
}

pub fn sql(env: &Env, script: &str) {
    env.db.lock().execute_batch(script).unwrap();
}

pub fn installed_days_ago(env: &Env, days: i64) {
    let at = env.clock.now() - TimeDelta::days(days);
    put(env, "installed_at", to_iso(at).into());
}

pub fn part(env: &Env, key: &str, qty: f64) -> PartIn {
    let found: PartType = env
        .svc
        .part_types()
        .unwrap()
        .into_iter()
        .find(|p| p.key == key)
        .unwrap();
    PartIn {
        part_type_id: found.id,
        planned_qty: qty,
    }
}

fn problems(env: &Env, qty: f64) -> PartIn {
    part(env, "practice_problem", qty)
}

pub fn guess(title: &str, estimate: i64, category_id: &str) -> TaskCreate {
    TaskCreate {
        category_id: Some(category_id.into()),
        ..card(title, Some(estimate))
    }
}

pub struct Done<'a> {
    pub title: &'a str,
    pub minutes: f64,
    pub outcome: &'a str,
    pub source: &'a str,
    pub parts: Vec<PartIn>,
    pub completed: Vec<Option<f64>>,
}

impl Default for Done<'_> {
    fn default() -> Self {
        Self {
            title: "t",
            minutes: 20.0,
            outcome: "done",
            source: "manual",
            parts: Vec::new(),
            completed: Vec::new(),
        }
    }
}

pub fn finished(env: &Env, category_id: &str, done: Done) -> String {
    let data = TaskCreate {
        source: done.source.into(),
        parts: done.parts,
        ..guess(done.title, 10, category_id)
    };
    let view = env.svc.create_task(&data).unwrap();
    let id = view.task.id;
    env.svc.start(&id).unwrap();
    env.clock.advance(done.minutes);
    let mut stop = stop_as(done.outcome);
    stop.completed_parts = view
        .parts
        .iter()
        .zip(done.completed)
        .filter_map(|(p, qty)| {
            qty.map(|completed_qty| CompletedPart {
                part_id: p.id.clone(),
                completed_qty,
            })
        })
        .collect();
    env.svc.stop(&id, &stop).unwrap();
    id
}

fn minutes(minutes: f64) -> Done<'static> {
    Done {
        minutes,
        ..Default::default()
    }
}

fn samples(env: &Env) -> Vec<kabtak_backend::calib::level_a::Sample> {
    env.db.read(|c| calib::samples(c, env.clock.now())).unwrap()
}

#[test]
fn mode_needs_both_enough_days_and_enough_tasks() {
    let now = utc(2026, 3, 1, 12, 0);
    for (age, done, want) in [
        (
            TimeDelta::days(7) - TimeDelta::seconds(1),
            5,
            Mode::Observation,
        ),
        (TimeDelta::days(7), 5, Mode::Prediction),
        (TimeDelta::days(30), 4, Mode::Observation),
    ] {
        assert_eq!(calib::mode(done, Some(now - age), now, 7.0, 5.0), want);
    }
    assert_eq!(calib::mode(99, None, now, 7.0, 5.0), Mode::Observation);
}

#[test]
fn settings_override_the_defaults() {
    let env = Env::new();
    put(&env, "observation_min_done", json!(2));
    let read = |key, default| env.db.read(|c| calib::setting(c, key, default)).unwrap();
    assert_eq!(read("observation_min_done", 5.0), 2.0);
    assert_eq!(read("observation_days", 7.0), 7.0);
}

#[test]
fn only_finished_guessed_work_trains() {
    let env = Env::new();
    let dsa = category(&env, "DSA");
    finished(&env, &dsa, minutes(20.0));
    finished(
        &env,
        &dsa,
        Done {
            source: "retro",
            ..minutes(30.0)
        },
    );
    for (outcome, spent) in [("stuck", 40.0), ("partly", 50.0), ("done", 0.0)] {
        finished(
            &env,
            &dsa,
            Done {
                outcome,
                ..minutes(spent)
            },
        );
    }
    let guessless = finished(&env, &dsa, minutes(60.0));
    env.db
        .write(|c| {
            let mut task = Task::get(c, &guessless)?.unwrap();
            task.estimate_min = None;
            task.update(c)
        })
        .unwrap();
    env.svc.start(&env.mk("open", Some(10))).unwrap();
    env.clock.advance(24.0 * 60.0);
    let mut got = samples(&env);
    got.sort_by(|a, b| a.actual_min.total_cmp(&b.actual_min));
    let seen: Vec<_> = got
        .iter()
        .map(|x| (x.actual_min, x.retro, x.category_id.clone()))
        .collect();
    assert_eq!(
        seen,
        [(20.0, false, Some(dsa.clone())), (30.0, true, Some(dsa))]
    );
    assert!((got[1].age_days - (24.0 * 60.0 + 150.0) / (24.0 * 60.0)).abs() < 1e-9);
}

#[test]
fn a_retro_log_trains_as_retro() {
    let env = Env::new();
    let dsa = category(&env, "DSA");
    env.svc
        .log_retro(&RetroIn {
            title: "earlier".into(),
            raw_text: None,
            category_id: Some(dsa.clone()),
            estimate_min: Some(10),
            active_min: 25,
            outcome: "done".into(),
            parts: Vec::new(),
            client_key: None,
        })
        .unwrap();
    env.clock.advance(24.0 * 60.0);
    let got = samples(&env);
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].estimate_min, got[0].actual_min, got[0].retro),
        (10.0, 25.0, true)
    );
    assert_eq!(got[0].category_id, Some(dsa));
    assert!((got[0].age_days - 1.0).abs() < 1e-9);
    assert!(predictions(&env).is_empty());
}

#[test]
fn a_new_task_gets_a_hidden_prediction() {
    let env = Env::new();
    let dsa = category(&env, "DSA");
    finished(&env, &dsa, minutes(20.0));
    let before = predictions(&env).len();
    let now = env.clock.advance(1.0);
    let id = env.svc.create_task(&guess("n", 30, &dsa)).unwrap().task.id;
    let added = predictions(&env).split_off(before);
    assert_eq!(added.len(), 1);
    let row = &added[0];
    let want = forecast(30.0, Some(&dsa), &samples(&env), K, HALF_LIFE);
    assert_eq!(
        (&row.task_id, &*row.model_level, &*row.model_version),
        (&id, "A", "levelA-v2")
    );
    assert!(!row.shown);
    assert_eq!(row.created_at, now);
    let got = Forecast {
        point_min: row.point_min,
        low_min: row.low_min,
        high_min: row.high_min,
    };
    assert_eq!(got, want);
}

#[test]
fn settings_reach_the_formula() {
    let env = Env::new();
    let (dsa, admin) = (category(&env, "DSA"), category(&env, "Admin"));
    finished(&env, &dsa, minutes(20.0));
    finished(&env, &admin, minutes(10.0));
    put(&env, "shrinkage_k", json!(0));
    let before = predictions(&env).len();
    env.svc.create_task(&guess("n", 30, &dsa)).unwrap();
    assert!((predictions(&env)[before].point_min - 60.0).abs() < 1e-9);
}

#[test]
fn a_guess_added_later_gets_the_first_prediction() {
    let env = Env::new();
    let id = env.mk("t", None);
    assert!(predictions(&env).is_empty());
    let patch = TaskPatch {
        estimate_min: Some(Some(30)),
        ..Default::default()
    };
    env.svc.update_task(&id, &patch).unwrap();
    let got = predictions(&env);
    assert_eq!(got.len(), 1);
    assert!((got[0].point_min - 45.0).abs() < 1e-9);
}

#[test]
fn only_a_changed_guess_or_category_predicts_again() {
    let env = Env::new();
    let id = env.mk("t", Some(30));
    let estimate = |e| TaskPatch {
        estimate_min: Some(Some(e)),
        ..Default::default()
    };
    let renamed = TaskPatch {
        title: Some(Some("new name".into())),
        ..Default::default()
    };
    let moved = TaskPatch {
        category_id: Some(Some(category(&env, "DSA"))),
        ..Default::default()
    };
    for (patch, total) in [
        (renamed, 1),
        (estimate(30), 1),
        (estimate(40), 2),
        (moved, 3),
    ] {
        env.clock.advance(1.0);
        env.svc.update_task(&id, &patch).unwrap();
        assert_eq!(predictions(&env).len(), total, "{patch:?}");
    }
}

#[test]
fn a_category_change_after_the_start_predicts_nothing() {
    let env = Env::new();
    let id = env.mk("t", Some(30));
    env.svc.start(&id).unwrap();
    let patch = TaskPatch {
        category_id: Some(Some(category(&env, "DSA"))),
        ..Default::default()
    };
    env.svc.update_task(&id, &patch).unwrap();
    assert_eq!(predictions(&env).len(), 1);
}

#[test]
fn a_retried_save_predicts_again_only_when_changed() {
    let env = Env::new();
    let mut data = TaskCreate {
        client_key: Some("k".into()),
        ..card("t", Some(30))
    };
    env.svc.create_task(&data).unwrap();
    env.clock.advance(1.0);
    env.svc.create_task(&data).unwrap();
    assert_eq!(predictions(&env).len(), 1);
    data.title = "renamed".into();
    env.svc.create_task(&data).unwrap();
    assert_eq!(predictions(&env).len(), 1);
    data.estimate_min = Some(50);
    env.svc.create_task(&data).unwrap();
    assert_eq!(predictions(&env).len(), 2);
}

#[test]
fn a_retro_task_is_not_predicted() {
    let env = Env::new();
    let data = TaskCreate {
        source: "retro".into(),
        ..card("t", Some(30))
    };
    env.svc.create_task(&data).unwrap();
    assert!(predictions(&env).is_empty());
}

#[test]
fn only_a_task_past_the_threshold_is_shown() {
    let env = Env::new();
    installed_days_ago(&env, 30);
    let dsa = category(&env, "DSA");
    for _ in 0..6 {
        finished(&env, &dsa, Done::default());
    }
    let shown: Vec<bool> = predictions(&env).iter().map(|r| r.shown).collect();
    assert_eq!(shown, [false, false, false, false, false, true]);
}

#[test]
fn a_failed_prediction_never_blocks_a_save() {
    let env = Env::new();
    sql(
        &env,
        "CREATE TRIGGER broken BEFORE INSERT ON predictions
         BEGIN SELECT RAISE(ABORT, 'forecast broke'); END",
    );
    let id = env.mk("kept", Some(30));
    let patch = TaskPatch {
        estimate_min: Some(Some(40)),
        ..Default::default()
    };
    env.svc.update_task(&id, &patch).unwrap();
    let saved = env.restarted().get_task(&id).unwrap().task;
    assert_eq!(
        (&*saved.title, saved.estimate_min, &*saved.status),
        ("kept", Some(40), "ready")
    );
    assert!(predictions(&env).is_empty());
}

#[test]
fn an_infinite_forecast_is_not_stored() {
    let env = Env::new();
    let dsa = category(&env, "DSA");
    finished(&env, &dsa, minutes(50.0));
    put(&env, "shrinkage_k", json!(1.7e308));
    let before = predictions(&env).len();
    let view = env.svc.create_task(&guess("kept", 30, &dsa)).unwrap();
    assert_eq!(view.reveal, None);
    assert_eq!(env.svc.get_task(&view.task.id).unwrap().task.title, "kept");
    assert_eq!(predictions(&env).len(), before);
}

fn line(env: &Env) -> String {
    let dsa = category(env, "DSA");
    for (qty, spent) in [(1.0, 10.0), (2.0, 15.0), (3.0, 20.0)] {
        finished(
            env,
            &dsa,
            Done {
                parts: vec![problems(env, qty)],
                ..minutes(spent)
            },
        );
    }
    env.clock.advance(1.0);
    dsa
}

#[test]
fn every_available_level_is_stored() {
    let env = Env::new();
    let dsa = line(&env);
    let before = predictions(&env).len();
    let data = TaskCreate {
        parts: vec![problems(&env, 4.0)],
        ..guess("n", 20, &dsa)
    };
    env.svc.create_task(&data).unwrap();
    let got = predictions(&env).split_off(before);
    let levels: Vec<_> = got
        .iter()
        .map(|r| (&*r.model_level, &*r.model_version))
        .collect();
    assert_eq!(
        levels,
        [("A", "levelA-v2"), ("B", "levelB-v1"), ("C", "levelC-v1")]
    );
    assert!(got.iter().all(|r| r.created_at == got[0].created_at));
    assert!((got[1].point_min - 25.0).abs() < 1e-9);
    assert!(!got.iter().any(|r| r.shown));
}

#[test]
fn only_one_row_of_a_save_is_shown() {
    for (with_parts, shown) in [(true, "C"), (false, "A")] {
        let env = Env::new();
        installed_days_ago(&env, 30);
        put(&env, "observation_min_done", json!(3));
        let dsa = line(&env);
        let before = predictions(&env).len();
        let parts = if with_parts {
            vec![problems(&env, 4.0)]
        } else {
            Vec::new()
        };
        let data = TaskCreate {
            parts,
            ..guess("n", 20, &dsa)
        };
        let view = env.svc.create_task(&data).unwrap();
        let got: Vec<Prediction> = predictions(&env)
            .split_off(before)
            .into_iter()
            .filter(|r| r.shown)
            .collect();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].model_level, shown);
        let reveal = view.reveal.unwrap();
        assert_eq!(reveal.model_level, shown);
        assert_eq!(reveal.point_min, got[0].point_min);
        assert_eq!(env.svc.reveal(&view.task.id), Some(reveal));
    }
}

#[test]
fn partly_trains_b_only_when_every_quantity_is_known() {
    for (completed, trains) in [
        (vec![Some(1.0), Some(2.0)], true),
        (vec![Some(1.0), None], false),
        (Vec::new(), false),
    ] {
        let env = Env::new();
        let dsa = category(&env, "DSA");
        let parts = vec![problems(&env, 2.0), part(&env, "video_watch", 3.0)];
        finished(
            &env,
            &dsa,
            Done {
                outcome: "partly",
                parts,
                completed,
                ..minutes(30.0)
            },
        );
        env.clock.advance(1.0);
        let got = env.db.read(calib::history).unwrap();
        assert!(samples(&env).is_empty());
        let progress = env.svc.calibration().unwrap();
        assert!(progress.categories.iter().all(|c| c.done_count == 0));
        let seen: Vec<_> = got
            .iter()
            .map(|h| {
                let mut did: Vec<f64> = h.did.values().copied().collect();
                did.sort_by(f64::total_cmp);
                (h.partly, did)
            })
            .collect();
        let want = if trains {
            vec![(true, vec![1.0, 2.0])]
        } else {
            Vec::new()
        };
        assert_eq!(seen, want);
    }
}

#[test]
fn history_adds_up_parts_of_one_type() {
    let env = Env::new();
    let dsa = category(&env, "DSA");
    let parts = vec![problems(&env, 2.0), problems(&env, 3.0)];
    finished(
        &env,
        &dsa,
        Done {
            parts,
            completed: vec![Some(1.0), None],
            ..Default::default()
        },
    );
    let got = env.db.read(calib::history).unwrap();
    assert_eq!(got.len(), 1);
    let stored = env.db.read(|c| TaskPart::select(c, "", [])).unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(got[0].planned.values().collect::<Vec<_>>(), [&5.0]);
    assert_eq!(got[0].did.values().collect::<Vec<_>>(), [&4.0]);
}

#[test]
fn new_quantities_predict_again() {
    let env = Env::new();
    let mut data = TaskCreate {
        client_key: Some("k".into()),
        parts: vec![problems(&env, 2.0)],
        ..card("t", Some(30))
    };
    let id = env.svc.create_task(&data).unwrap().task.id;
    for (qty, total) in [(2.0, 1), (3.0, 2)] {
        env.clock.advance(1.0);
        let patch = TaskPatch {
            parts: Some(vec![problems(&env, qty)]),
            ..Default::default()
        };
        env.svc.update_task(&id, &patch).unwrap();
        assert_eq!(predictions(&env).len(), total);
    }
    env.clock.advance(1.0);
    for (qty, total) in [(3.0, 2), (5.0, 3)] {
        data.parts = vec![problems(&env, qty)];
        env.svc.create_task(&data).unwrap();
        assert_eq!(predictions(&env).len(), total);
    }
}
