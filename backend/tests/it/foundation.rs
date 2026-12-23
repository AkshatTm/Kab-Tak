use chrono::Timelike;
use kabtak_backend::Error;
use kabtak_backend::db::rows::{self, Category, Correction, Task};
use kabtak_backend::pyjson::{dumps, dumps_ascii, float_repr};
use kabtak_backend::rng::SplitMix64;
use kabtak_backend::time::{
    At, Clock, SystemClock, from_iso, minutes_between, parse_at, to_api, to_iso, truncate,
};
use serde_json::json;

use crate::common::{temp_db, utc};

#[test]
fn datetimes_print_like_python() {
    let whole = utc(2026, 1, 1, 1, 2);
    let part = whole.with_nanosecond(100_000_900).unwrap();
    assert_eq!(to_iso(whole), "2026-01-01T01:02:00+00:00");
    assert_eq!(to_iso(part), "2026-01-01T01:02:00.100000+00:00");
    assert_eq!(to_api(part), "2026-01-01T01:02:00.100000Z");
    assert_eq!(truncate(part).nanosecond(), 100_000_000);
    assert_eq!(from_iso("2026-01-01T06:32:00+05:30"), Some(whole));
    assert_eq!(SystemClock::new().now().nanosecond() % 1000, 0);
}

#[test]
fn lax_datetimes() {
    let midnight = utc(2026, 1, 1, 0, 0);
    assert_eq!(parse_at("1767225600"), Ok(At::Aware(midnight)));
    assert_eq!(parse_at("2026-01-01t00:00z"), Ok(At::Aware(midnight)));
    assert!(matches!(parse_at("2026-01-01"), Ok(At::Naive(_))));
    assert_eq!(parse_at("x"), Err("input is too short"));
    assert_eq!(
        parse_at("2026-13-01T00:00:00Z"),
        Err("month value is outside expected range of 1-12")
    );
    assert_eq!(
        parse_at("2026-02-30T00:00:00"),
        Err("day value is outside expected range")
    );
    assert_eq!(parse_at("abcdefghij"), Err("invalid character in year"));
    assert_eq!(
        parse_at("2026-01-01T10"),
        Err("unexpected extra characters at the end of the input")
    );
}

#[test]
fn minutes() {
    assert_eq!(
        minutes_between(utc(2026, 1, 1, 0, 0), utc(2026, 1, 1, 1, 30)),
        90.0
    );
}

#[test]
fn json_is_spaced_like_python() {
    let value = json!({"a": [1, 2.0, null, true], "b": "ढ\u{1F600}\n\"\u{7f}"});
    assert_eq!(
        dumps(&value),
        "{\"a\": [1, 2.0, null, true], \"b\": \"ढ\u{1F600}\\n\\\"\u{7f}\"}"
    );
    assert_eq!(
        dumps_ascii(&value),
        "{\"a\": [1, 2.0, null, true], \"b\": \"\\u0922\\ud83d\\ude00\\n\\\"\\u007f\"}"
    );
    assert_eq!(dumps(&json!({})), "{}");
    for (value, text) in [
        (2.0, "2.0"),
        (-0.5, "-0.5"),
        (0.1, "0.1"),
        (1e16, "1e+16"),
        (1.5e-5, "1.5e-05"),
        (0.0001, "0.0001"),
        (1234567.25, "1234567.25"),
        (0.0, "0.0"),
    ] {
        assert_eq!(float_repr(value), text);
    }
}

#[test]
fn the_generator_is_splitmix64() {
    let mut rng = SplitMix64::new(0);
    assert_eq!(rng.next_u64(), 0xE220_A839_7B1D_CDAF);
    assert_eq!(rng.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    for _ in 0..1000 {
        assert!((0.0..1.0).contains(&rng.unit()));
        assert!((3..=5).contains(&rng.range_inclusive(3, 5)));
        assert!(rng.gauss(0.0, 1.0).is_finite());
    }
}

#[test]
fn errors_carry_the_python_status_and_body() {
    let cases = [
        (Error::NotFound("x".into()), 404, json!({"detail": "x"})),
        (
            Error::InvalidTransition("no".into()),
            409,
            json!({"detail": "no"}),
        ),
        (
            Error::InvalidAt("late".into()),
            422,
            json!({"detail": "late"}),
        ),
        (Error::BadInput("bad".into()), 422, json!({"detail": "bad"})),
        (
            Error::RecoveryNeeded("ask".into()),
            422,
            json!({"detail": "ask"}),
        ),
        (
            Error::AlreadyRunning("t1".into()),
            409,
            json!({"detail": "task t1 is already running", "running_task_id": "t1"}),
        ),
    ];
    for (error, status, body) in cases {
        assert_eq!((error.status(), error.body()), (status, body));
    }
}

#[test]
fn rows_and_settings_roundtrip() {
    let (_dir, db, _) = temp_db();
    let now = utc(2026, 1, 1, 12, 0);
    db.write(|tx| {
        for (key, value) in [
            ("k", json!(3)),
            ("f", json!(2.5)),
            ("s", json!("600")),
            ("o", json!({"from": null})),
        ] {
            rows::put_setting(tx, key, &value)?;
            rows::put_setting(tx, key, &value)?;
        }
        assert_eq!(rows::get_setting(tx, "k")?, Some(json!(3)));
        assert_eq!(rows::get_setting(tx, "f")?, Some(json!(2.5)));
        assert_eq!(rows::get_setting(tx, "s")?, Some(json!("600")));
        assert_eq!(rows::get_setting(tx, "o")?, Some(json!({"from": null})));
        tx.execute("UPDATE settings SET value_json = '7' WHERE key = 'k'", [])?;
        assert_eq!(rows::get_setting(tx, "k")?, Some(json!(7)));
        rows::delete_setting(tx, "k")?;
        assert_eq!(rows::get_setting(tx, "k")?, None);

        let category = Category::select(tx, "WHERE name = ?1", ["DSA"])?.remove(0);
        let mut task = Task {
            id: rows::new_id(),
            title: "ढाई".into(),
            raw_text: None,
            category_id: Some(category.id),
            estimate_min: Some(5),
            status: "ready".into(),
            outcome: None,
            tentative: true,
            familiarity: None,
            source: "manual".into(),
            created_at: now,
            started_at: None,
            stopped_at: None,
            active_min: Some(1.5),
            wall_min: None,
            client_key: None,
        };
        task.insert(tx)?;
        task.started_at = Some(now);
        task.update(tx)?;
        assert_eq!(Task::get(tx, &task.id)?, Some(task.clone()));
        rows::add_event(tx, &task.id, "task_created", now, json!({}))?;
        assert!(rows::parts_of(tx, &task.id)?.is_empty());
        assert!(rows::sessions_of(tx, &task.id)?.is_empty());

        let fix = Correction {
            id: rows::new_id(),
            raw_text: "r".into(),
            llm_output_json: json!({}),
            corrected_json: json!({"title": "ढ", "parts": []}),
            created_at: now,
        };
        fix.insert(tx)?;
        assert_eq!(Correction::get(tx, &fix.id)?, Some(fix.clone()));
        let stored: String =
            tx.query_row("SELECT corrected_json FROM corrections", [], |r| r.get(0))?;
        assert_eq!(stored, "{\"title\": \"\\u0922\", \"parts\": []}");
        fix.delete(tx)?;
        assert!(Correction::select(tx, "", [])?.is_empty());
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_failed_write_rolls_back() {
    let (_dir, db, _) = temp_db();
    let failed = db.write(|tx| {
        rows::put_setting(tx, "gone", &json!(1))?;
        Err::<(), _>(Error::BadInput("stop".into()))
    });
    assert!(failed.is_err());
    assert_eq!(db.read(|c| rows::get_setting(c, "gone")).unwrap(), None);
}
