use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};
use kabtak_backend::time::{parse_cutoff, study_day};

use crate::common::ist;

fn local(h: u32, m: u32) -> DateTime<Utc> {
    ist()
        .with_ymd_and_hms(2026, 1, 2, h, m, 0)
        .unwrap()
        .to_utc()
}

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 1, d).unwrap()
}

#[test]
fn cutoff_boundary() {
    let cut = parse_cutoff("04:00").unwrap();
    assert_eq!(study_day(local(3, 59), ist(), cut), day(1));
    assert_eq!(study_day(local(4, 0), ist(), cut), day(2));
    assert_eq!(study_day(local(0, 30), ist(), cut), day(1));
    assert_eq!(study_day(local(23, 59), ist(), cut), day(2));
}

#[test]
fn midnight_cutoff_is_calendar_day() {
    let cut = NaiveTime::MIN;
    assert_eq!(study_day(local(0, 0), ist(), cut), day(2));
    assert_eq!(study_day(local(23, 59), ist(), cut), day(2));
}
