use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::Serialize;

use crate::Result;
use crate::calib::level_a::Sample;
use crate::calib::level_c::History;
use crate::db::rows::Task;

pub const K: f64 = 3.0;
pub const HALF_LIFE: f64 = 21.0;
pub const OBSERVATION_DAYS: f64 = 7.0;
pub const MIN_DONE: f64 = 5.0;
pub const RECENT: usize = 5;
pub const SMALLEST_SHOWN_MIN: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Observation,
    Prediction,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecentOut {
    pub task_id: String,
    pub title: String,
    pub estimate_min: i64,
    pub active_min: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RevealOut {
    pub category: String,
    pub point_min: f64,
    pub low_min: f64,
    pub high_min: f64,
    pub done_count: usize,
    pub recent: Vec<RecentOut>,
    pub model_level: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PartRateOut {
    pub label: String,
    pub unit: String,
    pub min_per_unit: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RatesOut {
    pub setup_min: Option<f64>,
    pub parts: Vec<PartRateOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoryProgressOut {
    pub category_id: String,
    pub name: String,
    pub done_count: usize,
    pub mode: Mode,
    pub multiplier: Option<f64>,
    pub recent: Vec<RecentOut>,
    pub rates: Option<RatesOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalibrationOut {
    pub min_done: i64,
    #[serde(serialize_with = "crate::time::api")]
    pub observing_until: DateTime<Utc>,
    pub categories: Vec<CategoryProgressOut>,
}

pub type Spread = (f64, Vec<(f64, f64)>);

pub fn training_tasks(conn: &Connection) -> Result<Vec<Task>> {
    todo!()
}

pub fn samples(conn: &Connection, now: DateTime<Utc>) -> Result<Vec<Sample>> {
    todo!()
}

pub fn history(conn: &Connection) -> Result<Vec<History>> {
    todo!()
}

pub fn setting(conn: &Connection, key: &str, default: f64) -> Result<f64> {
    todo!()
}

pub fn mode(
    done: usize,
    installed_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    days: f64,
    min_done: f64,
) -> Mode {
    todo!()
}

pub fn spread(
    conn: &Connection,
    category_id: Option<&str>,
    now: DateTime<Utc>,
) -> Result<Option<Spread>> {
    todo!()
}

pub fn calibration(conn: &Connection, now: DateTime<Utc>) -> Result<CalibrationOut> {
    todo!()
}

pub fn reveal(conn: &Connection, task_id: &str) -> Result<Option<RevealOut>> {
    todo!()
}

pub fn record_prediction(
    conn: &Connection,
    task: &Task,
    now: DateTime<Utc>,
    show: bool,
) -> Result<()> {
    todo!()
}
