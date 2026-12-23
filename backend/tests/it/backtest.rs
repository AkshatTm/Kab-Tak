use std::collections::HashMap;
use std::f64::consts::LN_2;
use std::path::Path;
use std::process::Command;

use chrono::{DateTime, Utc};
use kabtak_backend::calib::backtest::{
    NOTHING, evaluate, metrics, real, report, synthetic, true_rates,
};
use kabtak_backend::calib::level_b::fit;
use kabtak_backend::calib::level_c::{History, part_sample};
use kabtak_backend::db::rows::Task;
use serde_json::Value;

use crate::level_a::{f, golden};
use crate::level_b::read_parts;
use crate::service::Env;
use crate::shadow::{Done, category, finished, predictions};

fn close(got: f64, want: f64, tolerance: f64) {
    assert!((got - want).abs() <= tolerance, "got {got}, want {want}");
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (values[(n - 1) / 2] + values[n / 2]) / 2.0
}

#[test]
fn metrics_of_a_known_table() {
    let actual = [10.0, 20.0, 40.0];
    let guess = [5.0, 10.0, 10.0];
    let points = [10.0 / 2f64.sqrt(), 20.0 / 2f64.sqrt(), 40.0];
    let ranges = [(5.0, 10.0), (15.0, 25.0), (50.0, 60.0)];
    let gut = metrics(&actual, &guess, &guess, None);
    let model = metrics(&actual, &guess, &points, Some(&ranges));
    assert_eq!(gut.count, 3);
    close(gut.median_error, LN_2, 1e-9);
    close(gut.bias, LN_2, 1e-9);
    assert_eq!(gut.coverage, None);
    close(model.median_error, LN_2 / 2.0, 1e-9);
    close(model.bias, LN_2 / 2.0, 1e-9);
    close(model.coverage.unwrap(), 2.0 / 3.0, 1e-9);
    close(model.improvement.unwrap(), 0.5, 1e-9);
    assert_eq!(metrics(&[10.0], &[10.0], &[20.0], None).improvement, None);
}

#[test]
fn noiseless_synthetic_data_gives_back_the_true_rates() {
    let samples: Vec<_> = synthetic(7, 120, 0.0)
        .iter()
        .map(|h| part_sample(h, h.stopped_at))
        .collect();
    let rates = fit(&samples, 21.0).unwrap();
    let want = true_rates();
    close(rates.setup_min, 5.0, 1e-6);
    assert_eq!(rates.per_unit.len(), want.per_unit.len());
    for (key, rate) in &want.per_unit {
        close(rates.per_unit[key], *rate, 1e-6);
    }
}

#[test]
fn on_synthetic_data_the_levels_beat_the_gut() {
    for seed in [1, 2, 3, 7, 11] {
        let history = synthetic(seed, 120, 0.25);
        let rows: Vec<_> = evaluate(&history, 3.0, 21.0)
            .into_iter()
            .filter(|(_, s)| s.b.is_some())
            .collect();
        let error = |points: Vec<f64>| {
            median(
                rows.iter()
                    .zip(points)
                    .map(|((h, _), p)| (h.actual_min / p).ln().abs())
                    .collect(),
            )
        };
        let gut = error(rows.iter().map(|(h, _)| h.estimate_min).collect());
        let a = error(rows.iter().map(|(_, s)| s.a.point_min).collect());
        let c = error(rows.iter().map(|(_, s)| s.c.point_min).collect());
        let inside = rows
            .iter()
            .filter(|(h, s)| s.c.low_min <= h.actual_min && h.actual_min <= s.c.high_min)
            .count();
        let covered = inside as f64 / rows.len() as f64;
        assert!(c < a && a < gut, "seed {seed}: {c} {a} {gut}");
        assert!((0.70..=0.90).contains(&covered), "seed {seed}: {covered}");
    }
}

fn read_history(value: &Value) -> Vec<History> {
    let time = |v: &Value| v.as_str().unwrap().parse::<DateTime<Utc>>().unwrap();
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|h| History {
            category_id: h["category_id"].as_str().map(String::from),
            estimate_min: f(&h["estimate_min"]),
            created_at: time(&h["created_at"]),
            planned: read_parts(&h["planned"]),
            stopped_at: time(&h["stopped_at"]),
            actual_min: f(&h["actual_min"]),
            did: read_parts(&h["did"]),
            partly: h["partly"].as_bool().unwrap(),
            retro: h["retro"].as_bool().unwrap(),
        })
        .collect()
}

#[test]
fn the_report_matches_the_python_text() {
    let data = golden();
    for (seed, case) in data["synthetic"].as_object().unwrap() {
        let history = read_history(&case["history"]);
        let got = report(
            &history,
            f(&case["k"]),
            f(&case["half_life"]),
            &HashMap::new(),
            Some(&true_rates()),
        );
        assert_eq!(got, case["report"].as_str().unwrap(), "seed {seed}");
    }
}

#[test]
fn a_report_of_nothing_says_so() {
    assert_eq!(report(&[], 3.0, 21.0, &HashMap::new(), None), NOTHING);
}

#[test]
fn real_data_is_only_read_and_never_named() {
    let env = Env::new();
    let dsa = category(&env, "DSA");
    finished(
        &env,
        &dsa,
        Done {
            title: "secret title",
            ..Default::default()
        },
    );
    let path: String = env
        .db
        .lock()
        .query_row("PRAGMA database_list", [], |row| row.get(2))
        .unwrap();
    let counts = || {
        let tasks = env.db.read(|c| Task::select(c, "", [])).unwrap().len();
        (tasks, predictions(&env).len())
    };
    let before = counts();
    let out = real(Path::new(&path)).unwrap();
    assert!(out.contains("All evaluated tasks"), "{out}");
    assert!(!out.contains("secret title"));
    assert_eq!(counts(), before);
}

#[test]
fn a_missing_database_is_not_created() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nowhere").join("data.db");
    assert_eq!(real(&path).unwrap(), NOTHING);
    assert!(!path.parent().unwrap().exists());
}

#[test]
fn a_database_without_tables_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.db");
    std::fs::write(&path, b"").unwrap();
    assert_eq!(real(&path).unwrap(), NOTHING);
}

fn run(db: &Path, args: &[&str]) -> String {
    let url = format!("sqlite:///{}", db.display().to_string().replace('\\', "/"));
    let out = Command::new(env!("CARGO_BIN_EXE_backtest"))
        .args(args)
        .env("KABTAK_DB_URL", url)
        .current_dir(db.parent().unwrap())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_command_prints_both_kinds_of_report() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("empty.db");
    std::fs::write(&db, b"").unwrap();
    let out = run(&db, &["--data", "synthetic", "--seed", "7"]);
    for text in [
        "All evaluated tasks",
        "Level B was active",
        "- true:",
        "video_watch",
    ] {
        assert!(out.contains(text), "{text}: {out}");
    }
    assert_eq!(out, run(&db, &["--data", "synthetic"]));
    assert_eq!(run(&db, &["--data=real"]).trim(), NOTHING);
}
