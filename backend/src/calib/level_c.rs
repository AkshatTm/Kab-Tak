use chrono::{DateTime, Utc};

use crate::calib::level_a::{Forecast, PRIOR, Sample, forecast, log_ratio, weighted_quantile};
use crate::calib::level_b::{PartSample, Parts, Rates, fit, point};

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

impl<'a> Subject<'a> {
    fn category_id(self) -> Option<&'a str> {
        match self {
            Self::Past(h) => h.category_id.as_deref(),
            Self::New(t) => t.category_id.as_deref(),
        }
    }

    fn estimate_min(self) -> f64 {
        match self {
            Self::Past(h) => h.estimate_min,
            Self::New(t) => t.estimate_min,
        }
    }

    fn created_at(self) -> DateTime<Utc> {
        match self {
            Self::Past(h) => h.created_at,
            Self::New(t) => t.created_at,
        }
    }

    fn planned(self) -> &'a Parts {
        match self {
            Self::Past(h) => &h.planned,
            Self::New(t) => &t.planned,
        }
    }
}

fn age_days(history: &History, now: DateTime<Utc>) -> f64 {
    (now - history.stopped_at).as_seconds_f64() / 86_400.0
}

fn ranged(point_min: f64, a: Forecast, errors: impl ExactSizeIterator<Item = f64>) -> Forecast {
    let (low, high) = if errors.len() >= MIN_ERRORS {
        let equal: Vec<(f64, f64)> = errors.map(|e| (e, 1.0)).collect();
        (
            point_min * weighted_quantile(&equal, 0.1).exp(),
            point_min * weighted_quantile(&equal, 0.9).exp(),
        )
    } else {
        (
            point_min * a.low_min / a.point_min,
            point_min * a.high_min / a.point_min,
        )
    };
    Forecast {
        point_min,
        low_min: point_min.min(low),
        high_min: point_min.max(high),
    }
}

fn errors(steps: &[Step], category: Option<&str>, before: DateTime<Utc>) -> Vec<[f64; 3]> {
    let mut found: Vec<(&History, &Step, Forecast)> = steps
        .iter()
        .filter_map(|s| match (s.target, s.b) {
            (Subject::Past(h), Some(b))
                if h.category_id.as_deref() == category
                    && evaluated(h)
                    && h.stopped_at <= before =>
            {
                Some((h, s, b))
            }
            _ => None,
        })
        .collect();
    found.sort_by_key(|(h, ..)| h.stopped_at);
    found[found.len().saturating_sub(PAIRS)..]
        .iter()
        .map(|(h, s, b)| [s.a, *b, s.c].map(|f| log_ratio(f.point_min, h.actual_min)))
        .collect()
}

pub fn part_sample(history: &History, now: DateTime<Utc>) -> PartSample {
    let minutes = if history.partly {
        history.actual_min
    } else {
        history.estimate_min * log_ratio(history.estimate_min, history.actual_min).exp()
    };
    PartSample {
        parts: history.did.clone(),
        minutes,
        age_days: age_days(history, now),
        retro: history.retro,
    }
}

pub fn alpha(pairs: &[(f64, f64)]) -> f64 {
    let mean_square = |errors: &mut dyn Iterator<Item = f64>| {
        let prior = PRIOR_PAIRS as f64 * PRIOR.powi(2);
        (errors.map(|e| e * e).sum::<f64>() + prior) / (pairs.len() + PRIOR_PAIRS) as f64
    };
    let a = mean_square(&mut pairs.iter().map(|p| p.0));
    let b = mean_square(&mut pairs.iter().map(|p| p.1));
    b / (a + b)
}

pub fn walk<'a>(
    history: &[History],
    targets: &[Subject<'a>],
    k: f64,
    half_life: f64,
) -> Vec<Step<'a>> {
    let mut ordered = targets.to_vec();
    ordered.sort_by_key(|t| t.created_at());
    let mut steps: Vec<Step<'a>> = Vec::new();
    for target in ordered {
        let now = target.created_at();
        let category = target.category_id();
        let estimate = target.estimate_min();
        let past: Vec<&History> = history.iter().filter(|h| h.stopped_at <= now).collect();
        let samples: Vec<Sample> = past
            .iter()
            .filter(|h| !h.partly)
            .map(|h| Sample {
                category_id: h.category_id.clone(),
                estimate_min: h.estimate_min,
                actual_min: h.actual_min,
                age_days: age_days(h, now),
                retro: h.retro,
            })
            .collect();
        let a = forecast(estimate, category, &samples, k, half_life);
        let rates = category.and_then(|category| {
            let own: Vec<PartSample> = past
                .iter()
                .filter(|h| h.category_id.as_deref() == Some(category))
                .map(|h| part_sample(h, now))
                .collect();
            fit(&own, half_life)
        });
        let Some(raw) = rates.as_ref().and_then(|r| point(r, target.planned())) else {
            steps.push(Step {
                target,
                a,
                b: None,
                c: a,
                rates,
            });
            continue;
        };
        let b_point = raw.max(estimate / 5.0).min(estimate * 5.0);
        let errors = errors(&steps, category, now);
        let share = alpha(&errors.iter().map(|e| (e[0], e[1])).collect::<Vec<_>>());
        let c_point = (share * a.point_min.ln() + (1.0 - share) * b_point.ln()).exp();
        let b = ranged(b_point, a, errors.iter().map(|e| e[1]));
        let c = ranged(c_point, a, errors.iter().map(|e| e[2]));
        steps.push(Step {
            target,
            a,
            b: Some(b),
            c,
            rates,
        });
    }
    steps
}
