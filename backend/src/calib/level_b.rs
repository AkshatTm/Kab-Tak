use std::collections::BTreeMap;

pub const MODEL_VERSION: &str = "levelB-v1";
pub const ROWS_PER_TYPE: usize = 3;

pub type Parts = BTreeMap<String, f64>;

#[derive(Debug, Clone, PartialEq)]
pub struct PartSample {
    pub parts: Parts,
    pub minutes: f64,
    pub age_days: f64,
    pub retro: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rates {
    pub setup_min: f64,
    pub per_unit: Parts,
}

pub fn fit(samples: &[PartSample], half_life: f64) -> Option<Rates> {
    fit_with(samples, half_life, None)
}

pub fn fit_with(samples: &[PartSample], half_life: f64, max_iter: Option<usize>) -> Option<Rates> {
    todo!()
}

pub fn point(rates: &Rates, parts: &Parts) -> Option<f64> {
    todo!()
}
