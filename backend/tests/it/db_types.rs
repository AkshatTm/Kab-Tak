use chrono::TimeZone;
use kabtak_backend::db::rows::Session;
use kabtak_backend::time::{At, from_db, parse_at, to_db};

use crate::common::{ist, temp_db, utc};

#[test]
fn roundtrip_converts_offset_to_utc() {
    let sent = ist()
        .with_ymd_and_hms(2026, 1, 1, 9, 0, 0)
        .unwrap()
        .to_utc();
    assert_eq!(to_db(sent), "2026-01-01 03:30:00.000000");
    assert_eq!(
        from_db("2026-01-01 03:30:00.000000"),
        Some(utc(2026, 1, 1, 3, 30))
    );
}

#[test]
fn zone_less_input_is_told_apart() {
    assert!(matches!(parse_at("2026-01-01T00:00:00"), Ok(At::Naive(_))));
    assert_eq!(
        parse_at("2026-01-01T05:30:00+0530"),
        Ok(At::Aware(utc(2026, 1, 1, 0, 0)))
    );
}

#[test]
fn none_passes() {
    let (_dir, db, _) = temp_db();
    db.write(|tx| {
        tx.execute("INSERT INTO tasks (id,title,status,tentative,source,created_at) VALUES ('t','t','ready',0,'manual','2026-01-01 00:00:00.000000')", [])?;
        let row = Session {
            id: "s".into(),
            task_id: "t".into(),
            start_at: utc(2026, 1, 1, 0, 0),
            end_at: None,
            end_reason: None,
        };
        row.insert(tx)?;
        assert_eq!(Session::get(tx, "s")?, Some(row));
        Ok(())
    })
    .unwrap();
}
