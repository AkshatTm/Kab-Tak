use kabtak_backend::calib::insights::{InsightsOut, Range};
use serde_json::json;

use crate::openapi::conforms;
use crate::server::Server;
use crate::service::Env;
use crate::shadow::{Done, category, finished, installed_days_ago, sql};

fn minutes(minutes: f64) -> Done<'static> {
    Done {
        minutes,
        ..Default::default()
    }
}

fn ready(env: &Env) -> String {
    installed_days_ago(env, 30);
    category(env, "DSA")
}

fn predicted(env: &Env, id: &str, point: f64, low: f64, high: f64) {
    sql(
        env,
        &format!(
            "UPDATE predictions SET point_min = {point}, low_min = {low}, high_min = {high}
             WHERE task_id = '{id}'"
        ),
    );
}

fn read(env: &Env, range: Range) -> InsightsOut {
    env.svc.insights(range).unwrap()
}

fn close(got: Option<f64>, want: f64) {
    assert!((got.unwrap() - want).abs() < 1e-9, "{got:?} != {want}");
}

const LN2: f64 = std::f64::consts::LN_2;

#[test]
fn nothing_finished_gives_empty_insights() {
    let env = Env::new();
    let got = read(&env, Range::All);
    assert!(got.categories.is_empty() && got.trend.is_empty());
    assert_eq!(got.model.count, 0);
    assert_eq!(
        (
            got.model.coverage,
            got.model.gut_error,
            got.model.model_error,
            got.model.improvement
        ),
        (None, None, None, None)
    );
}

#[test]
fn bias_coverage_and_model_against_gut() {
    let env = Env::new();
    let dsa = ready(&env);
    for (spent, point, low, high) in [
        (10.0, 10.0, 8.0, 12.0),
        (20.0, 20.0, 15.0, 25.0),
        (20.0, 10.0, 8.0, 12.0),
        (40.0, 20.0, 15.0, 25.0),
        (5.0, 5.0, 5.0, 5.0),
    ] {
        let id = finished(&env, &dsa, minutes(spent));
        predicted(&env, &id, point, low, high);
    }
    let got = read(&env, Range::All);
    assert_eq!(got.categories.len(), 1);
    assert_eq!(
        (&*got.categories[0].name, got.categories[0].count),
        ("DSA", 5)
    );
    close(Some(got.categories[0].median_r), LN2);
    assert_eq!(got.model.count, 5);
    close(got.model.coverage, 0.6);
    close(got.model.gut_error, LN2);
    close(got.model.model_error, 0.0);
    close(got.model.improvement, 1.0);
}

#[test]
fn an_observation_category_gives_no_bias_or_model_numbers() {
    let env = Env::new();
    let dsa = ready(&env);
    for _ in 0..4 {
        finished(&env, &dsa, minutes(20.0));
    }
    let got = read(&env, Range::All);
    assert!(got.categories.is_empty());
    assert_eq!(got.model.count, 0);
    assert_eq!(got.model.coverage, None);
    assert_eq!(got.trend.len(), 4);
}

#[test]
fn retro_and_stuck_work_is_not_evaluated() {
    let env = Env::new();
    let dsa = ready(&env);
    finished(
        &env,
        &dsa,
        Done {
            source: "retro",
            ..minutes(20.0)
        },
    );
    finished(
        &env,
        &dsa,
        Done {
            outcome: "stuck",
            ..minutes(20.0)
        },
    );
    assert!(read(&env, Range::All).trend.is_empty());
}

#[test]
fn the_trend_is_a_median_of_the_last_ten_guesses() {
    let env = Env::new();
    let dsa = ready(&env);
    for spent in [40.0; 6].into_iter().chain([10.0; 6]) {
        finished(&env, &dsa, minutes(spent));
    }
    let trend = read(&env, Range::All).trend;
    assert_eq!(trend.len(), 12);
    let ln4 = 2.0 * LN2;
    for (at, want) in [(0, ln4), (9, ln4), (10, LN2), (11, 0.0)] {
        close(Some(trend[at].error), want);
    }
}

#[test]
fn a_range_keeps_recent_work_but_the_window_reaches_back() {
    let env = Env::new();
    let dsa = ready(&env);
    for _ in 0..5 {
        finished(&env, &dsa, minutes(40.0));
    }
    env.clock.advance(10.0 * 24.0 * 60.0);
    finished(&env, &dsa, minutes(10.0));
    let week = read(&env, Range::Week);
    assert_eq!(week.categories[0].count, 1);
    close(Some(week.categories[0].median_r), 0.0);
    assert_eq!(week.trend.len(), 1);
    close(Some(week.trend[0].error), 2.0 * LN2);
    assert_eq!(week.model.count, 1);
    assert_eq!(read(&env, Range::Month).trend.len(), 6);
}

#[test]
fn the_stored_row_is_the_last_one_before_the_start_and_c_beats_a() {
    let env = Env::new();
    let dsa = ready(&env);
    for _ in 0..4 {
        finished(&env, &dsa, minutes(20.0));
    }
    let id = finished(&env, &dsa, minutes(20.0));
    predicted(&env, &id, 10.0, 1.0, 2.0);
    sql(
        &env,
        &format!("DELETE FROM predictions WHERE task_id != '{id}'"),
    );
    let row = |key: &str, level: &str, at: &str, low: f64| {
        sql(
            &env,
            &format!(
                "INSERT INTO predictions SELECT '{key}', task_id, '{level}', model_version, 20.0,
                 {low}, 30.0, 0, {at} FROM predictions WHERE task_id = '{id}' AND model_level = 'A'
                 LIMIT 1"
            ),
        )
    };
    row("c", "C", "created_at", 15.0);
    row("b", "B", "created_at", 25.0);
    row("late", "C", "'2099-01-01 00:00:00.000000'", 25.0);
    let model = read(&env, Range::All).model;
    assert_eq!(model.count, 1);
    close(model.coverage, 1.0);
}

#[test]
fn over_http_it_matches_the_contract_and_rejects_a_bad_range() {
    let server = Server::new();
    finished_over_http(&server);
    for path in ["/api/insights", "/api/insights?range=7d"] {
        let reply = server.call("GET", path, None);
        assert_eq!(reply.status, 200);
        conforms("GET", path, reply.status, &reply.body);
        assert_eq!(reply.json()["trend"].as_array().unwrap().len(), 1);
    }
    assert_eq!(server.get("/api/insights")["range"], "all");
    let bad = server.call("GET", "/api/insights?range=1y", None);
    assert_eq!(bad.status, 422);
    conforms("GET", "/api/insights", bad.status, &bad.body);
}

fn finished_over_http(server: &Server) {
    let made = server.call(
        "POST",
        "/api/tasks",
        Some(json!({"title": "t", "estimate_min": 10})),
    );
    let id = made.json()["id"].as_str().unwrap().to_owned();
    server.call("POST", &format!("/api/tasks/{id}/start"), None);
    server.work(20);
    let body = Some(json!({"outcome": "done"}));
    let stopped = server.call("POST", &format!("/api/tasks/{id}/stop"), body);
    assert_eq!(stopped.status, 200);
}
