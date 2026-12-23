use serde::Serialize;

pub const MODEL_VERSION: &str = "levelA-v2";
pub const PRIOR: f64 = 0.405_465_108_108_164_4;
pub const POOL_BELOW: usize = 15;

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub category_id: Option<String>,
    pub estimate_min: f64,
    pub actual_min: f64,
    pub age_days: f64,
    pub retro: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Forecast {
    pub point_min: f64,
    pub low_min: f64,
    pub high_min: f64,
}

pub fn log_ratio(estimate_min: f64, actual_min: f64) -> f64 {
    todo!()
}

pub fn weight(age_days: f64, retro: bool, half_life: f64) -> f64 {
    todo!()
}

pub fn weighted_quantile(pairs: &[(f64, f64)], q: f64) -> f64 {
    todo!()
}

pub fn bias(samples: &[Sample], category_id: Option<&str>, k: f64, half_life: f64) -> f64 {
    todo!()
}

pub fn forecast(
    estimate_min: f64,
    category_id: Option<&str>,
    samples: &[Sample],
    k: f64,
    half_life: f64,
) -> Forecast {
    todo!()
}
