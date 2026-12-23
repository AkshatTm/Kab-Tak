use chrono::{DateTime, TimeDelta, Utc};
use kabtak_backend::Error;
use kabtak_backend::timer::machine::{
    Span, Status, Task, active_min, pause, resume, start, stop, wall_min,
};

use crate::common::utc;

fn m(minutes: f64) -> DateTime<Utc> {
    utc(2026, 1, 1, 12, 0) + TimeDelta::microseconds((minutes * 60e6) as i64)
}

fn task(status: Status, spans: &[(f64, Option<f64>)]) -> Task {
    Task {
        status,
        estimate_min: (status != Status::Draft).then_some(30),
        sessions: spans
            .iter()
            .map(|(a, b)| Span {
                start: m(*a),
                end: b.map(m),
            })
            .collect(),
        stopped_at: (status == Status::Stopped).then(|| m(5.0)),
    }
}

fn mk(status: Status) -> Task {
    match status {
        Status::Draft | Status::Ready => task(status, &[]),
        Status::Running => task(status, &[(0.0, None)]),
        Status::Paused | Status::Stopped => task(status, &[(0.0, Some(5.0))]),
    }
}

fn run(cmd: &str, task: &Task, now: DateTime<Utc>) -> kabtak_backend::Result<Task> {
    match cmd {
        "start" => start(task, now),
        "resume" => resume(task, now),
        "pause" => pause(task, now, None),
        _ => stop(task, now, None),
    }
}

#[test]
fn every_pair() {
    use Status::*;
    let allowed = [
        (Ready, "start", Running),
        (Running, "pause", Paused),
        (Paused, "resume", Running),
        (Running, "stop", Stopped),
        (Paused, "stop", Stopped),
    ];
    for status in [Draft, Ready, Running, Paused, Stopped] {
        for cmd in ["start", "pause", "resume", "stop"] {
            let got = run(cmd, &mk(status), m(10.0));
            match allowed.iter().find(|(s, c, _)| *s == status && *c == cmd) {
                Some((_, _, after)) => assert_eq!(got.unwrap().status, *after),
                None => {
                    let error = got.unwrap_err();
                    assert!(matches!(error, Error::InvalidTransition(_)));
                    assert_eq!(
                        error.to_string(),
                        format!("cannot {cmd} a {} task", status.as_str())
                    );
                }
            }
        }
    }
}

fn invalid_at(got: kabtak_backend::Result<Task>) -> bool {
    matches!(got, Err(Error::InvalidAt(_)))
}

#[test]
fn at_before_span_start_or_last_end() {
    let running = mk(Status::Running);
    assert!(invalid_at(pause(&running, m(10.0), Some(m(-1.0)))));
    assert!(invalid_at(stop(&running, m(10.0), Some(m(-1.0)))));
    assert!(invalid_at(stop(&mk(Status::Paused), m(10.0), Some(m(4.0)))));
    assert!(invalid_at(resume(&mk(Status::Paused), m(3.0))));
}

#[test]
fn at_in_future() {
    assert!(invalid_at(pause(
        &mk(Status::Running),
        m(10.0),
        Some(m(11.0))
    )));
    assert!(invalid_at(stop(
        &mk(Status::Paused),
        m(10.0),
        Some(m(11.0))
    )));
}

#[test]
fn at_backdates_pause() {
    let paused = pause(&mk(Status::Running), m(10.0), Some(m(7.0))).unwrap();
    assert_eq!(active_min(&paused, m(10.0)), 7.0);
}

#[test]
fn lifecycle_with_pause() {
    let t = start(&mk(Status::Ready), m(0.0)).unwrap();
    assert_eq!(active_min(&t, m(4.0)), 4.0);
    let t = pause(&t, m(10.0), None).unwrap();
    let t = resume(&t, m(15.0)).unwrap();
    let t = stop(&t, m(25.0), None).unwrap();
    assert_eq!(active_min(&t, m(99.0)), 20.0);
    assert_eq!(wall_min(&t).unwrap(), 25.0);
}

#[test]
fn stop_from_paused_counts_pause_in_wall_only() {
    let t = start(&mk(Status::Ready), m(0.0)).unwrap();
    let t = pause(&t, m(10.0), None).unwrap();
    let before = active_min(&t, m(40.0));
    let t = stop(&t, m(40.0), None).unwrap();
    assert_eq!((active_min(&t, m(40.0)), before), (10.0, 10.0));
    assert_eq!(wall_min(&t).unwrap(), 40.0);
}

#[test]
fn fractional_minutes_and_empty_sum() {
    let t = start(&mk(Status::Ready), m(0.0)).unwrap();
    let t = stop(&t, m(0.5), None).unwrap();
    assert_eq!(active_min(&t, m(1.0)), 0.5);
    assert!(active_min(&mk(Status::Ready), m(1.0)).is_sign_positive());
}

#[test]
fn wall_min_needs_a_stopped_task() {
    assert!(matches!(
        wall_min(&mk(Status::Running)),
        Err(Error::InvalidTransition(_))
    ));
}
