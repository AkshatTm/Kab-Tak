use chrono::TimeDelta;
use kabtak_backend::calib::service::{CalibrationOut, CategoryProgressOut, Mode, RecentOut};
use kabtak_backend::time::Clock;
use kabtak_backend::timer::inputs::{TaskCreate, TaskPatch};
use serde_json::json;

use crate::service::{Env, card};
use crate::shadow::{
    Done, category, finished, guess, installed_days_ago, part, predictions, put, sql,
};

fn installed() -> Env {
    let env = Env::new();
    installed_days_ago(&env, 0);
    env
}

fn progress(env: &Env) -> CalibrationOut {
    env.svc.calibration().unwrap()
}

fn named(body: &CalibrationOut, name: &str) -> CategoryProgressOut {
    body.categories
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .clone()
}

fn titled(env: &Env, category_id: &str, title: &str) -> String {
    finished(
        env,
        category_id,
        Done {
            title,
            ..Default::default()
        },
    )
}

fn ready(env: &Env, done: usize) -> String {
    installed_days_ago(env, 30);
    let dsa = category(env, "DSA");
    for n in 0..done {
        titled(env, &dsa, &format!("old {n}"));
    }
    dsa
}

fn keyed(category_id: &str, key: &str, estimate: i64) -> TaskCreate {
    TaskCreate {
        client_key: Some(key.into()),
        ..guess("new", estimate, category_id)
    }
}

#[test]
fn a_new_install_lists_every_category_at_zero() {
    let env = installed();
    let body = progress(&env);
    assert_eq!(body.min_done, 5);
    assert_eq!(body.observing_until, env.clock.now() + TimeDelta::days(7));
    let names: Vec<_> = body.categories.iter().map(|c| c.name.clone()).collect();
    let want: Vec<_> = env
        .svc
        .categories()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, want);
    for c in &body.categories {
        assert_eq!(
            (c.done_count, c.mode, c.multiplier, c.recent.len()),
            (0, Mode::Observation, None, 0)
        );
    }
}

#[test]
fn counts_and_the_five_newest_tasks() {
    let env = installed();
    let dsa = category(&env, "DSA");
    let done: Vec<String> = (0..6)
        .map(|i| titled(&env, &dsa, &format!("t{i}")))
        .collect();
    let got = named(&progress(&env), "DSA");
    assert_eq!(got.done_count, 6);
    let titles: Vec<_> = got.recent.iter().map(|r| &*r.title).collect();
    assert_eq!(titles, ["t5", "t4", "t3", "t2", "t1"]);
    assert_eq!(
        got.recent[0],
        RecentOut {
            task_id: done[5].clone(),
            title: "t5".into(),
            estimate_min: 10,
            active_min: 20.0,
        }
    );
    assert_eq!((got.mode, got.multiplier), (Mode::Observation, None));
}

#[test]
fn the_multiplier_appears_only_in_prediction_mode() {
    let env = installed();
    let dsa = category(&env, "DSA");
    for i in 0..5 {
        titled(&env, &dsa, &format!("t{i}"));
    }
    env.clock.advance(8.0 * 24.0 * 60.0);
    let body = progress(&env);
    let got = named(&body, "DSA");
    assert_eq!(got.mode, Mode::Prediction);
    assert!((got.multiplier.unwrap() - 2.0).abs() < 1e-9);
    assert_eq!(named(&body, "Admin").multiplier, None);
}

#[test]
fn thresholds_come_from_settings() {
    let env = installed();
    put(&env, "observation_min_done", json!(1));
    put(&env, "observation_days", json!(0));
    titled(&env, &category(&env, "DSA"), "one");
    let body = progress(&env);
    assert_eq!(
        (body.min_done, named(&body, "DSA").mode),
        (1, Mode::Prediction)
    );
}

#[test]
fn reveals_after_the_guess_in_prediction_mode() {
    let env = installed();
    let dsa = ready(&env, 5);
    let reveal = env
        .svc
        .create_task(&guess("new", 10, &dsa))
        .unwrap()
        .reveal
        .unwrap();
    assert!(reveal.low_min <= reveal.point_min && reveal.point_min <= reveal.high_min);
    assert_eq!(reveal.point_min.round(), 20.0);
    assert_eq!((reveal.done_count, &*reveal.category), (5, "DSA"));
    let titles: Vec<_> = reveal.recent.iter().map(|r| &*r.title).collect();
    assert_eq!(titles, ["old 4", "old 3", "old 2", "old 1", "old 0"]);
    let rows = predictions(&env);
    assert_eq!(rows.iter().filter(|r| r.shown).count(), 1);
    assert_eq!(rows.last().unwrap().model_version, "levelA-v2");
    assert_eq!(reveal.model_level, "A");
}

#[test]
fn stays_hidden_in_observation() {
    let env = installed();
    let dsa = ready(&env, 4);
    let view = env.svc.create_task(&guess("new", 10, &dsa)).unwrap();
    assert_eq!(view.reveal, None);
    assert!(!predictions(&env).iter().any(|r| r.shown));
}

#[test]
fn no_reveal_without_a_guess_or_a_category() {
    let env = installed();
    let dsa = ready(&env, 5);
    let guessless = TaskCreate {
        category_id: Some(dsa),
        ..card("new", None)
    };
    assert_eq!(env.svc.create_task(&guessless).unwrap().reveal, None);
    let uncategorised = card("new", Some(10));
    assert_eq!(env.svc.create_task(&uncategorised).unwrap().reveal, None);
}

#[test]
fn a_retry_returns_the_same_reveal() {
    let env = installed();
    let dsa = ready(&env, 5);
    let data = keyed(&dsa, "k1", 10);
    let first = env.svc.create_task(&data).unwrap().reveal;
    assert!(first.is_some());
    assert_eq!(env.svc.create_task(&data).unwrap().reveal, first);
}

#[test]
fn reading_a_task_never_carries_a_prediction() {
    let env = installed();
    let dsa = ready(&env, 5);
    let id = env
        .svc
        .create_task(&guess("new", 10, &dsa))
        .unwrap()
        .task
        .id;
    assert_eq!(env.svc.get_task(&id).unwrap().reveal, None);
}

#[test]
fn a_reveal_that_fails_still_saves_the_task() {
    let env = installed();
    let dsa = ready(&env, 5);
    sql(
        &env,
        "CREATE TRIGGER corrupt AFTER INSERT ON predictions
         BEGIN UPDATE predictions SET point_min = 'bad' WHERE id = NEW.id; END",
    );
    let view = env.svc.create_task(&guess("new", 10, &dsa)).unwrap();
    assert_eq!(view.reveal, None);
    assert_eq!(env.svc.get_task(&view.task.id).unwrap().task.title, "new");
}

#[test]
fn an_edit_is_predicted_but_never_marked_shown() {
    let env = installed();
    let dsa = ready(&env, 5);
    let id = env
        .svc
        .create_task(&guess("new", 10, &dsa))
        .unwrap()
        .task
        .id;
    let before = predictions(&env).len();
    env.clock.advance(1.0);
    let patch = TaskPatch {
        estimate_min: Some(Some(30)),
        ..Default::default()
    };
    env.svc.update_task(&id, &patch).unwrap();
    let rows = predictions(&env);
    assert_eq!(rows.len(), before + 1);
    assert!(!rows.last().unwrap().shown);
    assert_eq!(env.svc.reveal(&id), None);
}

#[test]
fn a_retry_never_reveals_numbers_for_the_old_guess() {
    let env = installed();
    let dsa = ready(&env, 5);
    let first = env.svc.create_task(&keyed(&dsa, "k", 10)).unwrap();
    assert!(first.reveal.is_some());
    sql(
        &env,
        "CREATE TRIGGER broken BEFORE INSERT ON predictions
         BEGIN SELECT RAISE(ABORT, 'no new row'); END",
    );
    let again = env.svc.create_task(&keyed(&dsa, "k", 30)).unwrap();
    assert_eq!(again.task.estimate_min, Some(30));
    assert_eq!(again.reveal, None);
}

fn lines(env: &Env, second: Option<&str>) {
    let dsa = category(env, "DSA");
    for (i, qty) in [1, 2, 3, 1, 2, 3].into_iter().enumerate() {
        let mut parts = vec![part(env, "practice_problem", f64::from(qty))];
        if let Some(key) = second {
            parts.push(part(env, key, (1 + i % 2 * 3) as f64));
        }
        finished(
            env,
            &dsa,
            Done {
                minutes: f64::from(5 + 5 * qty),
                parts,
                ..Default::default()
            },
        );
    }
}

#[test]
fn rates_stay_hidden_in_observation() {
    let env = installed();
    lines(&env, None);
    assert!(progress(&env).categories.iter().all(|c| c.rates.is_none()));
}

#[test]
fn rates_appear_in_prediction_mode() {
    let env = installed();
    lines(&env, None);
    env.clock.advance(8.0 * 24.0 * 60.0);
    let body = progress(&env);
    let rates = named(&body, "DSA").rates.unwrap();
    assert!((rates.setup_min.unwrap() - 5.0).abs() < 1e-6);
    assert_eq!(rates.parts.len(), 1);
    let only = &rates.parts[0];
    assert_eq!(
        (&*only.label, &*only.unit),
        ("Practice problem", "problems")
    );
    assert!((only.min_per_unit - 5.0).abs() < 1e-6);
    assert_eq!(named(&body, "Admin").rates, None);
}

#[test]
fn a_zero_rate_is_left_out() {
    let env = installed();
    lines(&env, Some("notes"));
    env.clock.advance(8.0 * 24.0 * 60.0);
    let rates = named(&progress(&env), "DSA").rates.unwrap();
    let labels: Vec<_> = rates.parts.iter().map(|p| &*p.label).collect();
    assert_eq!(labels, ["Practice problem"]);
}
