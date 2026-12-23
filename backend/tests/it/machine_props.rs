use chrono::{DateTime, TimeDelta, Utc};
use kabtak_backend::timer::machine::{
    Status, Task, active_min, pause, resume, start, stop, wall_min,
};
use proptest::prelude::*;

use crate::common::utc;

fn minutes(value: f64) -> TimeDelta {
    TimeDelta::microseconds((value * 60e6) as i64)
}

fn check(tasks: &[Task], now: DateTime<Utc>) {
    let open = tasks
        .iter()
        .flat_map(|t| &t.sessions)
        .filter(|s| s.end.is_none())
        .count();
    assert!(open <= 1);
    for t in tasks {
        for pair in t.sessions.windows(2) {
            let end = pair[0].end.unwrap();
            assert!(pair[0].start <= end && end <= pair[1].start);
        }
        if t.status == Status::Stopped {
            let total: f64 = t
                .sessions
                .iter()
                .filter_map(|s| s.end.map(|end| (end - s.start).as_seconds_f64() / 60.0))
                .fold(0.0, |a, b| a + b);
            assert!((active_min(t, now) - total).abs() <= total.abs() * 1e-9 + 1e-9);
            assert!(active_min(t, now) <= wall_min(t).unwrap() + 1e-9);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn invariants(steps in prop::collection::vec(
        (0..3usize, 0..4u8, 0.0..60.0f64, prop::option::of(-30.0..5.0f64)),
        0..40,
    )) {
        let ready = Task {
            status: Status::Ready,
            estimate_min: Some(30),
            sessions: Vec::new(),
            stopped_at: None,
        };
        let mut tasks = vec![ready; 3];
        let mut now = utc(2026, 1, 1, 0, 0);
        for (i, cmd, advance, offset) in steps {
            now += minutes(advance);
            if cmd < 2 && tasks.iter().any(|t| t.status == Status::Running) {
                continue;
            }
            let at = offset.map(|o| now + minutes(o));
            let after = match cmd {
                0 => start(&tasks[i], now),
                1 => resume(&tasks[i], now),
                2 => pause(&tasks[i], now, at),
                _ => stop(&tasks[i], now, at),
            };
            if let Ok(after) = after {
                tasks[i] = after;
            }
            check(&tasks, now);
        }
    }
}
