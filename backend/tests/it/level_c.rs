use std::collections::BTreeSet;
use std::f64::consts::LN_2;

use chrono::{DateTime, Duration, TimeZone, Utc};
use kabtak_backend::calib::level_a::log_ratio;
use kabtak_backend::calib::level_b::{Parts, fit};
use kabtak_backend::calib::level_c::{
    History, MODEL_VERSION, Step, Subject, Target, alpha, evaluated, part_sample, walk,
};
use serde_json::Value;

use crate::level_a::{check_forecast, close, f, golden, pairs};
use crate::level_b::{check_rates, read_parts};

fn at(hours: f64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()
        + Duration::microseconds((hours * 3600e6).round() as i64)
}

fn done(hour: f64, guess: f64, qty: f64, actual: f64) -> History {
    let parts = Parts::from([("p".to_string(), qty)]);
    History {
        category_id: Some("c".into()),
        estimate_min: guess,
        created_at: at(hour),
        planned: parts.clone(),
        stopped_at: at(hour + actual / 60.0),
        actual_min: actual,
        did: parts,
        partly: false,
        retro: false,
    }
}

fn target(hour: f64, guess: f64, qty: Option<f64>, kind: &str) -> Target {
    Target {
        category_id: Some("c".into()),
        estimate_min: guess,
        created_at: at(hour),
        planned: qty.map(|q| (kind.to_string(), q)).into_iter().collect(),
    }
}

fn line() -> Vec<History> {
    vec![
        done(0.0, 10.0, 1.0, 10.0),
        done(1.0, 10.0, 2.0, 15.0),
        done(2.0, 10.0, 3.0, 20.0),
    ]
}

fn last<'a>(history: &[History], new: &'a Target) -> Step<'a> {
    walk(history, &[Subject::New(new)], 3.0, 21.0)
        .pop()
        .unwrap()
}

fn and_new<'a>(history: &'a [History], new: &'a Target) -> Vec<Subject<'a>> {
    history
        .iter()
        .map(Subject::Past)
        .chain([Subject::New(new)])
        .collect()
}

#[test]
fn model_version() {
    assert_eq!(MODEL_VERSION, "levelC-v1");
}

#[test]
fn alpha_trusts_the_level_that_missed_less() {
    for (rows, expected) in [
        (vec![], 0.5),
        (vec![(0.0, LN_2); 30], 0.94881),
        (vec![(LN_2, 0.0); 30], 0.05119),
        (vec![(0.0, LN_2); 5], 0.79685),
    ] {
        assert!((alpha(&rows) - expected).abs() < 1e-5);
    }
}

#[test]
fn blends_in_log_space_and_borrows_the_range_of_level_a() {
    let new = target(3.0, 20.0, Some(4.0), "p");
    let got = last(&line(), &new);
    let b = got.b.unwrap();
    close(b.point_min, 25.0);
    close(got.c.point_min, (got.a.point_min * 25.0).sqrt());
    assert!((got.c.point_min - 26.858).abs() < 0.001);
    close(
        got.c.low_min / got.c.point_min,
        got.a.low_min / got.a.point_min,
    );
    close(b.high_min / b.point_min, got.a.high_min / got.a.point_min);
}

#[test]
fn without_level_b_the_blend_is_level_a() {
    for new in [
        target(3.0, 20.0, None, "p"),
        target(3.0, 20.0, Some(4.0), "unseen"),
    ] {
        let got = last(&line(), &new);
        assert_eq!(got.b, None);
        assert_eq!(got.c, got.a);
    }
}

fn synthetic_history(name: &str) -> Vec<History> {
    read_history(&golden()["synthetic"][name]["history"])
}

#[test]
fn nothing_after_a_target_reaches_it() {
    let history = synthetic_history("3");
    let cut = history[25].created_at;
    let mut changed = history.clone();
    for h in changed.iter_mut().filter(|h| h.stopped_at > cut) {
        h.actual_min *= 3.0;
        h.did.values_mut().for_each(|v| *v *= 3.0);
    }
    let forecasts = |rows: &[History]| {
        let targets: Vec<Subject> = rows.iter().map(Subject::Past).collect();
        walk(rows, &targets, 3.0, 21.0)
            .into_iter()
            .take(26)
            .map(|s| (s.a, s.b, s.c))
            .collect::<Vec<_>>()
    };
    assert_eq!(forecasts(&history), forecasts(&changed));
}

#[test]
fn a_task_still_running_at_the_time_is_not_used() {
    let mut history = line();
    let new = target(3.0, 20.0, Some(4.0), "p");
    let clean = last(&history, &new);
    history.push(History {
        stopped_at: at(4.0),
        ..done(2.5, 10.0, 9.0, 900.0)
    });
    assert_eq!(last(&history, &new), clean);
}

#[test]
fn a_task_is_predicted_from_the_plan_and_trains_on_what_was_done() {
    let half = History {
        planned: Parts::from([("p".to_string(), 4.0)]),
        ..done(0.0, 10.0, 2.0, 15.0)
    };
    let history = [
        done(-3.0, 10.0, 1.0, 10.0),
        done(-2.0, 10.0, 2.0, 15.0),
        done(-1.0, 10.0, 3.0, 20.0),
        half.clone(),
    ];
    let new = target(3.0, 20.0, Some(4.0), "p");
    let steps = walk(
        &history,
        &[Subject::Past(&half), Subject::New(&new)],
        3.0,
        21.0,
    );
    close(steps[0].b.unwrap().point_min, 25.0);
    close(steps[1].rates.as_ref().unwrap().per_unit["p"], 5.0);
}

#[test]
fn level_b_stays_within_five_times_the_guess() {
    let new = target(3.0, 2.0, Some(4.0), "p");
    close(last(&line(), &new).b.unwrap().point_min, 10.0);
}

#[test]
fn ten_pairs_give_level_b_its_own_range() {
    let history: Vec<History> = (0..14)
        .map(|i| {
            let qty = 1.0 + (i % 3) as f64;
            let noise = if i % 2 == 0 { 1.3 } else { 0.9 };
            done(i as f64, 10.0, qty, (5.0 + 5.0 * qty) * noise)
        })
        .collect();
    let new = target(100.0, 10.0, Some(2.0), "p");
    let steps = walk(&history, &and_new(&history, &new), 3.0, 21.0);
    let mut errors: Vec<f64> = steps[..14]
        .iter()
        .zip(&history)
        .filter_map(|(s, h)| s.b.map(|b| log_ratio(b.point_min, h.actual_min)))
        .collect();
    assert!(errors.len() >= 10);
    errors.sort_by(f64::total_cmp);
    let nth = |q: f64| errors[(q * errors.len() as f64).ceil() as usize - 1];
    let b = steps[14].b.unwrap();
    close(b.low_min, b.point_min.min(b.point_min * nth(0.1).exp()));
    close(b.high_min, b.point_min.max(b.point_min * nth(0.9).exp()));
}

#[test]
fn only_honest_tasks_of_the_category_become_pairs() {
    let extra = History {
        stopped_at: at(2.6),
        ..done(2.5, 10.0, 1.0, 50.0)
    };
    for extra in [
        History {
            retro: true,
            ..extra.clone()
        },
        History {
            partly: true,
            ..extra.clone()
        },
        History {
            category_id: Some("other".into()),
            ..extra.clone()
        },
    ] {
        let mut history = line();
        history.push(done(3.0, 10.0, 1.0, 10.0));
        history.push(done(4.0, 10.0, 2.0, 15.0));
        history.push(extra);
        let new = target(100.0, 10.0, Some(1.0), "p");
        let steps = walk(&history, &and_new(&history, &new), 3.0, 21.0);
        let honest: Vec<(f64, f64)> = steps
            .iter()
            .filter_map(|s| match s.target {
                Subject::Past(h) if h.created_at == at(3.0) || h.created_at == at(4.0) => {
                    Some((h, s))
                }
                _ => None,
            })
            .map(|(h, s)| {
                (
                    log_ratio(s.a.point_min, h.actual_min),
                    log_ratio(s.b.unwrap().point_min, h.actual_min),
                )
            })
            .collect();
        assert_eq!(honest.len(), 2);
        let got = steps.last().unwrap();
        let share = alpha(&honest);
        let blended = share * got.a.point_min.ln() + (1.0 - share) * got.b.unwrap().point_min.ln();
        close(got.c.point_min, blended.exp());
    }
}

#[test]
fn the_last_sixty_tasks_are_enough() {
    let history = synthetic_history("7");
    let history = &history[..70];
    let new = Target {
        category_id: Some("synthetic".into()),
        estimate_min: 40.0,
        created_at: history[69].stopped_at,
        planned: Parts::from([
            ("video_watch".to_string(), 30.0),
            ("handwrite_code".to_string(), 2.0),
        ]),
    };
    let recent: Vec<Subject> = history[10..]
        .iter()
        .map(Subject::Past)
        .chain([Subject::New(&new)])
        .collect();
    let part = walk(history, &recent, 3.0, 21.0).pop().unwrap();
    let all = walk(history, &and_new(history, &new), 3.0, 21.0)
        .pop()
        .unwrap();
    assert_eq!(part, all);
}

#[test]
fn golden_alpha() {
    for case in golden()["alpha"].as_array().unwrap() {
        close(alpha(&pairs(&case["pairs"])), f(&case["result"]));
    }
}

fn time(value: &Value) -> DateTime<Utc> {
    value.as_str().unwrap().parse().unwrap()
}

fn read_history(value: &Value) -> Vec<History> {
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

fn check_walk(case: &Value) {
    let history = read_history(&case["history"]);
    let extra: Vec<Target> = case["extra_targets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| Target {
            category_id: t["category_id"].as_str().map(String::from),
            estimate_min: f(&t["estimate_min"]),
            created_at: time(&t["created_at"]),
            planned: read_parts(&t["planned"]),
        })
        .collect();
    let targets: Vec<Subject> = history
        .iter()
        .filter(|h| evaluated(h))
        .map(Subject::Past)
        .chain(extra.iter().map(Subject::New))
        .collect();
    let (k, half_life) = (f(&case["k"]), f(&case["half_life"]));
    let got = walk(&history, &targets, k, half_life);
    let want = case["steps"].as_array().unwrap();
    assert_eq!(got.len(), want.len(), "{}", case["name"]);
    for (step, want) in got.iter().zip(want) {
        let index = want["target"].as_u64().unwrap() as usize;
        assert_eq!(step.target, targets[index], "{}", case["name"]);
        check_forecast(step.a, &want["a"]);
        check_forecast(step.c, &want["c"]);
        match step.b {
            Some(b) => check_forecast(b, &want["b"]),
            None => assert!(want["b"].is_null()),
        }
        check_rates(step.rates.as_ref(), &want["rates"]);
    }
    let Some(now) = history.iter().map(|h| h.stopped_at).max() else {
        return;
    };
    let categories: BTreeSet<&str> = history
        .iter()
        .filter_map(|h| h.category_id.as_deref())
        .collect();
    for category in categories {
        let samples: Vec<_> = history
            .iter()
            .filter(|h| h.category_id.as_deref() == Some(category))
            .map(|h| part_sample(h, now))
            .collect();
        check_rates(
            fit(&samples, half_life).as_ref(),
            &case["latest_rates"][category],
        );
    }
}

#[test]
fn golden_walks() {
    let data = golden();
    data["walk"].as_array().unwrap().iter().for_each(check_walk);
    let synthetic = data["synthetic"].as_object().unwrap();
    assert_eq!(synthetic.len(), 5);
    synthetic.values().for_each(check_walk);
}
