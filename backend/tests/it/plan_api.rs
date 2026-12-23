use kabtak_backend::plan::monte_carlo::Totals;
use kabtak_backend::plan::service::{PlanIn, PlanOut, PlanTaskIn, check_plan};
use kabtak_backend::time::Clock;
use kabtak_backend::validate::parse_value;
use serde_json::json;

use crate::service::Env;
use crate::shadow::{Done, category, finished, installed_days_ago, predictions, put};

fn task(minutes: i64, category_id: Option<&str>) -> PlanTaskIn {
    PlanTaskIn {
        estimate_min: minutes,
        category_id: category_id.map(String::from),
        tentative: false,
        low_priority: false,
    }
}

fn check(env: &Env, tasks: Vec<PlanTaskIn>, available_min: i64) -> PlanOut {
    let plan = PlanIn {
        tasks,
        available_min,
    };
    check_plan(&env.db, env.clock.now(), &plan).unwrap()
}

fn done(env: &Env, count: usize) -> String {
    let dsa = category(env, "DSA");
    for _ in 0..count {
        finished(env, &dsa, Done::default());
    }
    dsa
}

#[test]
fn counts_guesses_at_face_value_in_observation() {
    let env = Env::new();
    installed_days_ago(&env, 0);
    let dsa = done(&env, 5);
    let got = check(&env, vec![task(20, Some(&dsa)), task(30, None)], 60);
    assert_eq!(
        (got.median_min, got.p80_min, got.buffer_min),
        (55.0, 55.0, 5.0)
    );
    assert_eq!(got.p_fit, 1.0);
    assert_eq!(got.face_value, [0, 1]);
}

#[test]
fn calibrates_categories_in_prediction_mode() {
    let env = Env::new();
    installed_days_ago(&env, 30);
    let dsa = done(&env, 5);
    let admin = category(&env, "Admin");
    let before = predictions(&env).len();
    let got = check(&env, vec![task(10, Some(&dsa)), task(10, Some(&admin))], 30);
    assert_eq!(got.median_min.round(), 35.0);
    assert_eq!(got.face_value, [1]);
    assert_eq!(got.p_fit, 0.0);
    assert_eq!(got.drop, [0]);
    let after = Totals {
        median_min: 10.0,
        p80_min: 10.0,
        p_fit: 1.0,
    };
    assert_eq!(got.after, Some(after));
    assert_eq!(predictions(&env).len(), before);
}

#[test]
fn tentative_tasks_are_left_out() {
    let env = Env::new();
    let tentative = PlanTaskIn {
        tentative: true,
        ..task(20, None)
    };
    let got = check(&env, vec![tentative, task(30, None), task(40, None)], 60);
    assert_eq!((got.median_min, got.buffer_min), (75.0, 5.0));
    assert_eq!(got.face_value, [1, 2]);
    assert_eq!(got.drop, [2]);
}

#[test]
fn the_buffer_is_a_setting() {
    let env = Env::new();
    put(&env, "transition_buffer_min", json!(0));
    let tasks = vec![task(10, None); 3];
    assert_eq!(check(&env, tasks, 60).median_min, 30.0);
}

#[test]
fn a_guess_is_required() {
    for body in [
        json!({"tasks": [{}], "available_min": 60}),
        json!({"tasks": [{"estimate_min": 0}], "available_min": 60}),
        json!({"tasks": [], "available_min": 60}),
        json!({"tasks": [{"estimate_min": 10}], "available_min": 0}),
    ] {
        assert!(parse_value::<PlanIn>(&body, &["body"]).is_err(), "{body}");
    }
}
