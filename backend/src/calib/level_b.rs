use std::collections::{BTreeMap, BTreeSet};

use crate::calib::level_a::weight;
use crate::calib::nnls::nnls;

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
    let rows: Vec<(&PartSample, f64)> = samples
        .iter()
        .map(|x| (x, weight(x.age_days, x.retro, half_life)))
        .filter(|(x, w)| *w > 0.0 && x.parts.values().sum::<f64>() > 0.0)
        .collect();
    let types: BTreeSet<&String> = rows
        .iter()
        .flat_map(|(x, _)| x.parts.iter().filter(|(_, qty)| **qty > 0.0))
        .map(|(t, _)| t)
        .collect();
    if rows.is_empty() || rows.len() < ROWS_PER_TYPE * types.len() {
        return None;
    }
    let design: Vec<Vec<f64>> = rows
        .iter()
        .map(|(x, w)| {
            let quantities = types
                .iter()
                .map(|t| x.parts.get(*t).copied().unwrap_or(0.0));
            std::iter::once(1.0)
                .chain(quantities)
                .map(|v| v * w.sqrt())
                .collect()
        })
        .collect();
    let minutes: Vec<f64> = rows.iter().map(|(x, w)| x.minutes * w.sqrt()).collect();
    let solution = nnls(&design, &minutes, max_iter)?;
    Some(Rates {
        setup_min: solution[0],
        per_unit: types
            .into_iter()
            .cloned()
            .zip(solution[1..].iter().copied())
            .collect(),
    })
}

pub fn point(rates: &Rates, parts: &Parts) -> Option<f64> {
    if parts.is_empty() {
        return None;
    }
    let mut total = rates.setup_min;
    for (t, qty) in parts {
        total += rates.per_unit.get(t)? * qty;
    }
    (total > 0.0).then_some(total)
}
