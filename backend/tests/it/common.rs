#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{DateTime, FixedOffset, TimeZone, Utc};
use kabtak_backend::db::Db;
use kabtak_backend::time::Clock;
use tempfile::TempDir;

pub fn ist() -> FixedOffset {
    FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap()
}

pub fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap()
}

pub struct FakeClock(AtomicI64);

impl FakeClock {
    pub fn new() -> Arc<Self> {
        Self::at(utc(2026, 1, 1, 12, 0))
    }

    pub fn at(start: DateTime<Utc>) -> Arc<Self> {
        Arc::new(Self(AtomicI64::new(start.timestamp_micros())))
    }

    pub fn advance(&self, minutes: f64) -> DateTime<Utc> {
        self.0
            .fetch_add((minutes * 60e6).round() as i64, Ordering::SeqCst);
        self.now()
    }
}

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        DateTime::from_timestamp_micros(self.0.load(Ordering::SeqCst)).unwrap()
    }

    fn tz(&self) -> FixedOffset {
        ist()
    }
}

pub fn temp_db() -> (TempDir, Arc<Db>, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let db = Arc::new(Db::open(&path).unwrap());
    (dir, db, path)
}
