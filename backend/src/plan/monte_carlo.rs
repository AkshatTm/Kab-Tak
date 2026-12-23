use serde::Serialize;

use crate::rng::SplitMix64;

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

fn draw(item: &Item, rng: &mut SplitMix64) -> Vec<f64> {
    if item.residuals.is_empty() {
        return vec![item.point_min; SAMPLES];
    }
    let cumulative: Vec<f64> = item
        .residuals
        .iter()
        .scan(0.0, |sum, (_, w)| {
            *sum += w;
            Some(*sum)
        })
        .collect();
    let last = cumulative.len() - 1;
    (0..SAMPLES)
        .map(|_| {
            let pick = rng.unit() * cumulative[last];
            let index = cumulative[..last].partition_point(|c| *c <= pick);
            item.point_min * item.residuals[index].0.exp()
        })
        .collect()
}

fn totals(drawn: &[Vec<f64>], kept: &[usize], available_min: f64, buffer_min: f64) -> Totals {
    let buffer = buffer_min * kept.len().saturating_sub(1) as f64;
    let mut totals: Vec<f64> = (0..SAMPLES)
        .map(|n| {
            if kept.is_empty() {
                0.0
            } else {
                kept.iter().map(|&i| drawn[i][n]).sum::<f64>() + buffer
            }
        })
        .collect();
    totals.sort_by(f64::total_cmp);
    let fits = totals
        .iter()
        .filter(|t| **t <= available_min + 1e-9)
        .count();
    Totals {
        median_min: (totals[SAMPLES / 2 - 1] + totals[SAMPLES / 2]) / 2.0,
        p80_min: totals[(0.8 * SAMPLES as f64).ceil() as usize - 1],
        p_fit: fits as f64 / SAMPLES as f64,
    }
}

fn width(row: &[f64]) -> f64 {
    let mut ordered = row.to_vec();
    ordered.sort_by(f64::total_cmp);
    let at = |q: f64| ordered[(q * SAMPLES as f64).ceil() as usize - 1];
    at(0.9) - at(0.1)
}

pub fn simulate(items: &[Item], available_min: f64, buffer_min: f64, seed: u64) -> Outcome {
    let mut rng = SplitMix64::new(seed);
    let drawn: Vec<Vec<f64>> = items.iter().map(|item| draw(item, &mut rng)).collect();
    let mut kept: Vec<usize> = (0..items.len()).collect();
    let check = totals(&drawn, &kept, available_min, buffer_min);
    let widths: Vec<f64> = drawn.iter().map(|row| width(row)).collect();
    let mut order = kept.clone();
    order.sort_by(|&i, &j| {
        let (x, y) = (&items[i], &items[j]);
        y.low_priority
            .cmp(&x.low_priority)
            .then(widths[j].total_cmp(&widths[i]))
            .then(y.point_min.total_cmp(&x.point_min))
    });
    let mut drop = Vec::new();
    let mut after = check;
    for i in order {
        if after.p_fit >= FIT_TARGET || kept.len() == 1 {
            break;
        }
        kept.retain(|&j| j != i);
        drop.push(i);
        after = totals(&drawn, &kept, available_min, buffer_min);
    }
    if drop.is_empty() || after.p_fit <= check.p_fit {
        return Outcome {
            check,
            drop: Vec::new(),
            after: None,
        };
    }
    Outcome {
        check,
        drop,
        after: Some(after),
    }
}
