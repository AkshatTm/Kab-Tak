use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::{Connection, OpenFlags};

use crate::Result;
use crate::calib::level_a::{Forecast, log_ratio};
use crate::calib::level_b::{Parts, Rates, fit};
use crate::calib::level_c::{History, Step, Subject, evaluated, part_sample, walk};
use crate::calib::service::{HALF_LIFE, K, history, setting};
use crate::db::rows::{Category, PartType};
use crate::rng::SplitMix64;

pub const NOTHING: &str = "No finished tasks to test yet.";

#[derive(Debug, Clone, PartialEq)]
pub struct Metrics {
    pub count: usize,
    pub median_error: f64,
    pub bias: f64,
    pub coverage: Option<f64>,
    pub improvement: Option<f64>,
}

const START_SECONDS: i64 = 1_767_225_600;

type Pick = fn(&Step) -> Option<Forecast>;

const LEVEL_A: (&str, Pick) = ("Level A", |s| Some(s.a));
const LEVEL_B: (&str, Pick) = ("Level B", |s| s.b);
const LEVEL_C: (&str, Pick) = ("Level C", |s| Some(s.c));
const SHOWN: (&str, Pick) = ("What the app shows", |s| Some(s.c));

pub fn true_rates() -> Rates {
    Rates {
        setup_min: 5.0,
        per_unit: Parts::from([("video_watch".into(), 1.8), ("handwrite_code".into(), 15.0)]),
    }
}

pub fn synthetic(seed: u64, n: usize, noise: f64) -> Vec<History> {
    let mut rng = SplitMix64::new(seed);
    let start = DateTime::<Utc>::from_timestamp(START_SECONDS, 0).unwrap_or_default();
    let truth = true_rates();
    (0..n)
        .map(|i| {
            let video = rng.range_inclusive(10, 60) as f64;
            let problems = rng.range_inclusive(1, 4) as f64;
            let parts = Parts::from([
                ("video_watch".into(), video),
                ("handwrite_code".into(), problems),
            ]);
            let minutes: f64 = parts.iter().map(|(t, q)| truth.per_unit[t] * q).sum();
            let expected = truth.setup_min + minutes;
            let actual = expected * rng.gauss(0.0, noise).exp();
            let guess = (expected / 1.6 * rng.gauss(0.0, 0.35).exp())
                .round_ties_even()
                .max(1.0);
            let created = start + TimeDelta::hours(8 * i as i64);
            History {
                category_id: Some("synthetic".into()),
                estimate_min: guess,
                created_at: created,
                planned: parts.clone(),
                stopped_at: created + TimeDelta::microseconds((actual * 60e6).round() as i64),
                actual_min: actual,
                did: parts,
                partly: false,
                retro: false,
            }
        })
        .collect()
}

pub fn evaluate(rows: &[History], k: f64, half_life: f64) -> Vec<(&History, Step<'_>)> {
    let targets: Vec<Subject> = rows
        .iter()
        .filter(|h| evaluated(h))
        .map(Subject::Past)
        .collect();
    walk(rows, &targets, k, half_life)
        .into_iter()
        .filter_map(|step| match step.target {
            Subject::Past(history) => Some((history, step)),
            Subject::New(_) => None,
        })
        .collect()
}

pub(crate) fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (values[(n - 1) / 2] + values[n / 2]) / 2.0
}

pub fn metrics(
    actual: &[f64],
    guess: &[f64],
    points: &[f64],
    ranges: Option<&[(f64, f64)]>,
) -> Metrics {
    let errors: Vec<f64> = points
        .iter()
        .zip(actual)
        .map(|(&p, &a)| log_ratio(p, a))
        .collect();
    let error = median(errors.iter().map(|e| e.abs()).collect());
    let gut = median(
        guess
            .iter()
            .zip(actual)
            .map(|(&g, &a)| log_ratio(g, a).abs())
            .collect(),
    );
    let coverage = ranges.map(|ranges| {
        let inside = actual
            .iter()
            .zip(ranges)
            .filter(|&(&a, &(low, high))| low <= a && a <= high)
            .count();
        inside as f64 / actual.len() as f64
    });
    Metrics {
        count: actual.len(),
        median_error: error,
        bias: median(errors),
        coverage,
        improvement: (gut != 0.0).then(|| 1.0 - error / gut),
    }
}

fn percent(share: Option<f64>) -> String {
    share.map_or_else(|| "n/a".into(), |s| format!("{:.0}%", s * 100.0))
}

fn line(name: &str, m: &Metrics, better: Option<f64>) -> String {
    format!(
        "| {name} | {} | {:.3} | {:+.3} | {} | {} |",
        m.count,
        m.median_error,
        m.bias,
        percent(m.coverage),
        percent(better)
    )
}

fn table(title: &str, rows: &[(&History, Step)], levels: &[(&str, Pick)]) -> Vec<String> {
    let actual: Vec<f64> = rows.iter().map(|(h, _)| h.actual_min).collect();
    let guess: Vec<f64> = rows.iter().map(|(h, _)| h.estimate_min).collect();
    let mut lines = vec![
        format!("## {title}"),
        String::new(),
        "| Forecaster | Tasks | Median error | Bias | Coverage | vs gut |".into(),
        "|---|---|---|---|---|---|".into(),
        line("Your guess", &metrics(&actual, &guess, &guess, None), None),
    ];
    for &(name, pick) in levels {
        let got: Vec<Forecast> = rows.iter().filter_map(|(_, s)| pick(s)).collect();
        let points: Vec<f64> = got.iter().map(|f| f.point_min).collect();
        let ranges: Vec<(f64, f64)> = got.iter().map(|f| (f.low_min, f.high_min)).collect();
        let m = metrics(&actual, &guess, &points, Some(&ranges));
        lines.push(line(name, &m, m.improvement));
    }
    lines.push(String::new());
    lines
}

fn describe<'a>(
    setup_min: f64,
    per_unit: impl Iterator<Item = (&'a String, &'a f64)>,
    names: &HashMap<String, String>,
) -> String {
    let mut parts = vec![format!("setup {setup_min:.2}")];
    parts.extend(per_unit.map(|(t, rate)| format!("{} {rate:.2}", names.get(t).unwrap_or(t))));
    parts.join(", ")
}

pub fn report(
    rows: &[History],
    k: f64,
    half_life: f64,
    names: &HashMap<String, String>,
    truth: Option<&Rates>,
) -> String {
    let results = evaluate(rows, k, half_life);
    let Some(now) = rows
        .iter()
        .map(|h| h.stopped_at)
        .max()
        .filter(|_| !results.is_empty())
    else {
        return NOTHING.into();
    };
    let mut lines = table("All evaluated tasks", &results, &[LEVEL_A, SHOWN]);
    let active: Vec<_> = results.into_iter().filter(|(_, s)| s.b.is_some()).collect();
    if active.is_empty() {
        lines.extend(["Level B was never active.".into(), String::new()]);
    } else {
        let title = "Tasks where Level B was active";
        lines.extend(table(title, &active, &[LEVEL_A, LEVEL_B, LEVEL_C]));
    }
    lines.extend(["## Latest rates (minutes per unit)".into(), String::new()]);
    let categories: BTreeSet<&str> = rows
        .iter()
        .filter_map(|h| h.category_id.as_deref())
        .collect();
    for category in categories {
        let samples: Vec<_> = rows
            .iter()
            .filter(|h| h.category_id.as_deref() == Some(category))
            .map(|h| part_sample(h, now))
            .collect();
        if let Some(rates) = fit(&samples, half_life) {
            let name = names.get(category).map_or(category, String::as_str);
            let text = describe(rates.setup_min, rates.per_unit.iter(), names);
            lines.push(format!("- {name}: {text}"));
        }
    }
    if let Some(truth) = truth {
        let text = describe(truth.setup_min, truth.per_unit.iter().rev(), names);
        lines.push(format!("- true: {text}"));
    }
    lines.join("\n")
}

pub fn real(db_path: &Path) -> Result<String> {
    if !db_path.is_file() {
        return Ok(NOTHING.into());
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.pragma_update(None, "query_only", true)?;
    let tables: i64 = conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'tasks'",
        [],
        |row| row.get(0),
    )?;
    if tables == 0 {
        return Ok(NOTHING.into());
    }
    let mut names: HashMap<String, String> = Category::select(&conn, "", [])?
        .into_iter()
        .map(|c| (c.id, c.name))
        .collect();
    names.extend(
        PartType::select(&conn, "", [])?
            .into_iter()
            .map(|p| (p.id, p.key)),
    );
    let k = setting(&conn, "shrinkage_k", K)?;
    let half_life = setting(&conn, "half_life_days", HALF_LIFE)?;
    Ok(report(&history(&conn)?, k, half_life, &names, None))
}
