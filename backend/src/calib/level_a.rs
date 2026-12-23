use std::collections::HashMap;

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
    (actual_min / estimate_min)
        .ln()
        .clamp(0.2f64.ln(), 5f64.ln())
}

pub fn weight(age_days: f64, retro: bool, half_life: f64) -> f64 {
    0.5f64.powf(age_days.max(0.0) / half_life) * if retro { 0.5 } else { 1.0 }
}

pub fn weighted_quantile(pairs: &[(f64, f64)], q: f64) -> f64 {
    let mut ordered = pairs.to_vec();
    ordered.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let target = q * ordered.iter().map(|(_, w)| w).sum::<f64>() * (1.0 - 1e-9);
    let mut seen = 0.0;
    for &(value, w) in &ordered {
        seen += w;
        if seen >= target {
            return value;
        }
    }
    ordered[ordered.len() - 1].0
}

fn weighted(samples: &[Sample], half_life: f64) -> Vec<(&Sample, f64)> {
    samples
        .iter()
        .map(|x| (x, weight(x.age_days, x.retro, half_life)))
        .filter(|(_, w)| *w > 0.0)
        .collect()
}

fn pooled_bias(rows: &[(&Sample, f64)], category_id: Option<&str>, k: f64) -> f64 {
    let (mut total, mut summed, mut mass, mut own) = (0.0, 0.0, 0.0, 0.0);
    for &(x, w) in rows {
        let ratio = w * log_ratio(x.estimate_min, x.actual_min);
        total += w;
        summed += ratio;
        if category_id.is_some() && x.category_id.as_deref() == category_id {
            mass += w;
            own += ratio;
        }
    }
    let overall = if total != 0.0 { summed / total } else { PRIOR };
    if mass + k <= 0.0 {
        return overall;
    }
    (own + k * overall) / (mass + k)
}

pub fn bias(samples: &[Sample], category_id: Option<&str>, k: f64, half_life: f64) -> f64 {
    pooled_bias(&weighted(samples, half_life), category_id, k)
}

pub fn forecast(
    estimate_min: f64,
    category_id: Option<&str>,
    samples: &[Sample],
    k: f64,
    half_life: f64,
) -> Forecast {
    let rows = weighted(samples, half_life);
    let own: Vec<_> = rows
        .iter()
        .copied()
        .filter(|(x, _)| category_id.is_some() && x.category_id.as_deref() == category_id)
        .collect();
    let chosen = if own.len() >= POOL_BELOW { &own } else { &rows };
    let mut centre = HashMap::new();
    let residuals: Vec<(f64, f64)> = chosen
        .iter()
        .map(|&(x, w)| {
            let category = x.category_id.as_deref();
            let centre = *centre
                .entry(category)
                .or_insert_with(|| pooled_bias(&rows, category, k));
            (log_ratio(x.estimate_min, x.actual_min) - centre, w)
        })
        .collect();
    let (low, high) = if residuals.is_empty() {
        (0.0, 0.0)
    } else {
        (
            weighted_quantile(&residuals, 0.1),
            weighted_quantile(&residuals, 0.9),
        )
    };
    let b = pooled_bias(&rows, category_id, k);
    let point_min = estimate_min * b.exp();
    Forecast {
        point_min,
        low_min: point_min.min(estimate_min * (b + low).exp()),
        high_min: point_min.max(estimate_min * (b + high).exp()),
    }
}
