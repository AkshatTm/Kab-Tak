use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::Connection;
use serde::Serialize;

use crate::Result;
use crate::calib::backtest::{median, metrics};
use crate::calib::level_a::log_ratio;
use crate::calib::service::{Mode, Rules, finished_at, training_tasks};
use crate::db::rows::{Category, Prediction, Task};

pub const TREND_WINDOW: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Range {
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "all")]
    All,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoryBiasOut {
    pub category_id: String,
    pub name: String,
    pub count: usize,
    pub median_r: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrendPointOut {
    #[serde(serialize_with = "crate::time::api")]
    pub at: DateTime<Utc>,
    pub error: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModelOut {
    pub count: usize,
    pub coverage: Option<f64>,
    pub gut_error: Option<f64>,
    pub model_error: Option<f64>,
    pub improvement: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InsightsOut {
    pub range: Range,
    pub window: usize,
    pub categories: Vec<CategoryBiasOut>,
    pub trend: Vec<TrendPointOut>,
    pub model: ModelOut,
}

fn guess(task: &Task) -> f64 {
    task.estimate_min.unwrap_or_default() as f64
}

fn actual(task: &Task) -> f64 {
    task.active_min.unwrap_or_default()
}

fn stored(conn: &Connection, tasks: &[&Task]) -> Result<HashMap<String, Prediction>> {
    let started: HashMap<&str, DateTime<Utc>> = tasks
        .iter()
        .map(|t| {
            (
                t.id.as_str(),
                t.started_at.unwrap_or_else(|| finished_at(t)),
            )
        })
        .collect();
    let mut rows = HashMap::new();
    for row in Prediction::select(conn, "ORDER BY created_at, rowid", [])? {
        let in_time = started
            .get(row.task_id.as_str())
            .is_some_and(|at| row.created_at <= *at);
        if in_time && row.model_level != "B" {
            rows.insert(row.task_id.clone(), row);
        }
    }
    Ok(rows)
}

fn model(conn: &Connection, tasks: &[&Task]) -> Result<ModelOut> {
    let mut rows = stored(conn, tasks)?;
    let (mut spent, mut guessed, mut points, mut ranges) = (vec![], vec![], vec![], vec![]);
    for task in tasks {
        let Some(row) = rows.remove(&task.id) else {
            continue;
        };
        spent.push(actual(task));
        guessed.push(guess(task));
        points.push(row.point_min);
        ranges.push((row.low_min, row.high_min));
    }
    if spent.is_empty() {
        return Ok(ModelOut {
            count: 0,
            coverage: None,
            gut_error: None,
            model_error: None,
            improvement: None,
        });
    }
    let got = metrics(&spent, &guessed, &points, Some(&ranges));
    Ok(ModelOut {
        count: got.count,
        coverage: got.coverage,
        gut_error: Some(metrics(&spent, &guessed, &guessed, None).median_error),
        model_error: Some(got.median_error),
        improvement: got.improvement,
    })
}

pub fn insights(conn: &Connection, now: DateTime<Utc>, range: Range) -> Result<InsightsOut> {
    let since = match range {
        Range::Week => Some(now - TimeDelta::days(7)),
        Range::Month => Some(now - TimeDelta::days(30)),
        Range::All => None,
    };
    let in_range = |t: &Task| since.is_none_or(|since| finished_at(t) >= since);
    let rules = Rules::read(conn)?;
    let mut tasks = training_tasks(conn)?;
    let mut done: HashMap<String, usize> = HashMap::new();
    for category in tasks.iter().filter_map(|t| t.category_id.as_ref()) {
        *done.entry(category.clone()).or_default() += 1;
    }
    tasks.retain(|t| t.source != "retro");
    tasks.sort_by_key(finished_at);

    let errors: Vec<f64> = tasks
        .iter()
        .map(|t| log_ratio(guess(t), actual(t)).abs())
        .collect();
    let trend = tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| in_range(t))
        .map(|(at, t)| TrendPointOut {
            at: finished_at(t),
            error: median(errors[at.saturating_sub(TREND_WINDOW - 1)..=at].to_vec()),
        })
        .collect();

    let mut categories = Vec::new();
    let mut predicted: Vec<&Task> = Vec::new();
    for category in Category::select(conn, "ORDER BY name", [])? {
        let count = done.get(&category.id).copied().unwrap_or(0);
        if rules.mode(count, now) != Mode::Prediction {
            continue;
        }
        let own: Vec<&Task> = tasks
            .iter()
            .filter(|t| t.category_id.as_deref() == Some(&category.id) && in_range(t))
            .collect();
        if own.is_empty() {
            continue;
        }
        let ratios = own.iter().map(|t| log_ratio(guess(t), actual(t))).collect();
        categories.push(CategoryBiasOut {
            count: own.len(),
            median_r: median(ratios),
            category_id: category.id,
            name: category.name,
        });
        predicted.extend(own);
    }

    Ok(InsightsOut {
        range,
        window: TREND_WINDOW,
        categories,
        trend,
        model: model(conn, &predicted)?,
    })
}
