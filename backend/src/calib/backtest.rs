use std::collections::HashMap;
use std::path::Path;

use crate::Result;
use crate::calib::level_b::Rates;
use crate::calib::level_c::{History, Step};

pub const NOTHING: &str = "No finished tasks to test yet.";

#[derive(Debug, Clone, PartialEq)]
pub struct Metrics {
    pub count: usize,
    pub median_error: f64,
    pub bias: f64,
    pub coverage: Option<f64>,
    pub improvement: Option<f64>,
}

pub fn true_rates() -> Rates {
    todo!()
}

pub fn synthetic(seed: u64, n: usize, noise: f64) -> Vec<History> {
    todo!()
}

pub fn evaluate(rows: &[History], k: f64, half_life: f64) -> Vec<(&History, Step<'_>)> {
    todo!()
}

pub fn metrics(
    actual: &[f64],
    guess: &[f64],
    points: &[f64],
    ranges: Option<&[(f64, f64)]>,
) -> Metrics {
    todo!()
}

pub fn report(
    rows: &[History],
    k: f64,
    half_life: f64,
    names: &HashMap<String, String>,
    truth: Option<&Rates>,
) -> String {
    todo!()
}

pub fn real(db_path: &Path) -> Result<String> {
    todo!()
}
