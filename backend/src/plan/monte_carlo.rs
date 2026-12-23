use serde::Serialize;

pub const SAMPLES: usize = 2000;
pub const SEED: u64 = 0;
pub const FIT_TARGET: f64 = 0.8;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub point_min: f64,
    pub residuals: Vec<(f64, f64)>,
    pub low_priority: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Totals {
    pub median_min: f64,
    pub p80_min: f64,
    pub p_fit: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub check: Totals,
    pub drop: Vec<usize>,
    pub after: Option<Totals>,
}

pub fn simulate(items: &[Item], available_min: f64, buffer_min: f64, seed: u64) -> Outcome {
    todo!()
}
