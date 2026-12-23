use chrono::{DateTime, Utc};

use crate::calib::level_a::Forecast;
use crate::calib::level_b::{PartSample, Parts, Rates};

pub const MODEL_VERSION: &str = "levelC-v1";
pub const RECENT_STEPS: usize = 60;
pub const PAIRS: usize = 30;
pub const PRIOR_PAIRS: usize = 5;
pub const MIN_ERRORS: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub category_id: Option<String>,
    pub estimate_min: f64,
    pub created_at: DateTime<Utc>,
    pub planned: Parts,
}

#[derive(Debug, Clone, PartialEq)]
pub struct History {
    pub category_id: Option<String>,
    pub estimate_min: f64,
    pub created_at: DateTime<Utc>,
    pub planned: Parts,
    pub stopped_at: DateTime<Utc>,
    pub actual_min: f64,
    pub did: Parts,
    pub partly: bool,
    pub retro: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Subject<'a> {
    Past(&'a History),
    New(&'a Target),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step<'a> {
    pub target: Subject<'a>,
    pub a: Forecast,
    pub b: Option<Forecast>,
    pub c: Forecast,
    pub rates: Option<Rates>,
}

pub fn evaluated(history: &History) -> bool {
    !history.partly && !history.retro
}

pub fn part_sample(history: &History, now: DateTime<Utc>) -> PartSample {
    todo!()
}

pub fn alpha(pairs: &[(f64, f64)]) -> f64 {
    todo!()
}

pub fn walk<'a>(
    history: &[History],
    targets: &[Subject<'a>],
    k: f64,
    half_life: f64,
) -> Vec<Step<'a>> {
    todo!()
}
