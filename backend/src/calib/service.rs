use std::collections::{HashMap, HashSet};

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::Connection;
use serde::Serialize;

use crate::calib::level_a::{self, Forecast, POOL_BELOW, Sample, bias, log_ratio, weight};
use crate::calib::level_b::{self, Parts};
use crate::calib::level_c::{
    self, History, RECENT_STEPS, Subject, Target, evaluated, part_sample, walk,
};
use crate::db::rows::{
    Category, PartType, Prediction, Task, TaskPart, get_setting, new_id, parts_of,
};
use crate::time::from_iso;
use crate::{Error, Result};

pub const K: f64 = 3.0;
pub const HALF_LIFE: f64 = 21.0;
pub const OBSERVATION_DAYS: f64 = 7.0;
pub const MIN_DONE: f64 = 5.0;
pub const RECENT: usize = 5;
pub const SMALLEST_SHOWN_MIN: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Observation,
    Prediction,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecentOut {
    pub task_id: String,
    pub title: String,
    pub estimate_min: i64,
    pub active_min: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RevealOut {
    pub category: String,
    pub point_min: f64,
    pub low_min: f64,
    pub high_min: f64,
    pub done_count: usize,
    pub recent: Vec<RecentOut>,
    pub model_level: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PartRateOut {
    pub label: String,
    pub unit: String,
    pub min_per_unit: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RatesOut {
    pub setup_min: Option<f64>,
    pub parts: Vec<PartRateOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoryProgressOut {
    pub category_id: String,
    pub name: String,
    pub done_count: usize,
    pub mode: Mode,
    pub multiplier: Option<f64>,
    pub recent: Vec<RecentOut>,
    pub rates: Option<RatesOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalibrationOut {
    pub min_done: i64,
    #[serde(serialize_with = "crate::time::api")]
    pub observing_until: DateTime<Utc>,
    pub categories: Vec<CategoryProgressOut>,
}

pub type Spread = (f64, Vec<(f64, f64)>);

pub fn training_tasks(conn: &Connection) -> Result<Vec<Task>> {
    let mut done = Task::select(conn, "WHERE outcome = 'done'", [])?;
    done.retain(|t| {
        t.estimate_min.is_some_and(|e| e != 0) && t.active_min.is_some_and(|a| a > 0.0)
    });
    Ok(done)
}

fn days_between(later: DateTime<Utc>, earlier: DateTime<Utc>) -> f64 {
    (later - earlier).as_seconds_f64() / 86_400.0
}

fn span(days: f64) -> TimeDelta {
    TimeDelta::microseconds((days * 86_400e6).round() as i64)
}

pub(crate) fn finished_at(task: &Task) -> DateTime<Utc> {
    task.stopped_at.unwrap_or(task.created_at)
}

fn as_samples(tasks: &[Task], now: DateTime<Utc>) -> Vec<Sample> {
    tasks
        .iter()
        .map(|t| Sample {
            category_id: t.category_id.clone(),
            estimate_min: t.estimate_min.unwrap_or_default() as f64,
            actual_min: t.active_min.unwrap_or_default(),
            age_days: days_between(now, finished_at(t)),
            retro: t.source == "retro",
        })
        .collect()
}

pub fn samples(conn: &Connection, now: DateTime<Utc>) -> Result<Vec<Sample>> {
    Ok(as_samples(&training_tasks(conn)?, now))
}

fn total<'a>(quantities: impl Iterator<Item = (&'a str, f64)>) -> Parts {
    let mut total = Parts::new();
    for (part_type_id, qty) in quantities {
        *total.entry(part_type_id.to_owned()).or_insert(0.0) += qty;
    }
    total
}

fn planned(parts: &[TaskPart]) -> Parts {
    total(
        parts
            .iter()
            .map(|p| (p.part_type_id.as_str(), p.planned_qty)),
    )
}

pub fn history(conn: &Connection) -> Result<Vec<History>> {
    const FINISHED: &str = "outcome IN ('done', 'partly')";
    let mut parts: HashMap<String, Vec<TaskPart>> = HashMap::new();
    let tail = format!("JOIN tasks ON tasks.id = task_parts.task_id WHERE tasks.{FINISHED}");
    for part in TaskPart::select(conn, &tail, [])? {
        parts.entry(part.task_id.clone()).or_default().push(part);
    }
    let mut rows = Vec::new();
    for t in Task::select(conn, &format!("WHERE {FINISHED}"), [])? {
        let (Some(estimate), Some(actual)) = (t.estimate_min, t.active_min) else {
            continue;
        };
        if estimate == 0 || actual <= 0.0 {
            continue;
        }
        let own = parts.remove(&t.id).unwrap_or_default();
        let partly = t.outcome.as_deref() == Some("partly");
        if partly && (own.is_empty() || own.iter().any(|p| p.completed_qty.is_none())) {
            continue;
        }
        rows.push(History {
            stopped_at: finished_at(&t),
            estimate_min: estimate as f64,
            created_at: t.created_at,
            planned: planned(&own),
            actual_min: actual,
            did: total(own.iter().map(|p| {
                let qty = p.completed_qty.unwrap_or(p.planned_qty);
                (p.part_type_id.as_str(), qty)
            })),
            partly,
            retro: t.source == "retro",
            category_id: t.category_id,
        });
    }
    Ok(rows)
}

pub fn setting(conn: &Connection, key: &str, default: f64) -> Result<f64> {
    let Some(stored) = get_setting(conn, key)? else {
        return Ok(default);
    };
    stored
        .as_f64()
        .or_else(|| stored.as_str()?.trim().parse().ok())
        .ok_or_else(|| Error::Internal(format!("bad setting {key}: {stored}")))
}

pub fn mode(
    done: usize,
    installed_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    days: f64,
    min_done: f64,
) -> Mode {
    match installed_at {
        Some(installed) if now - installed >= span(days) && done as f64 >= min_done => {
            Mode::Prediction
        }
        _ => Mode::Observation,
    }
}

pub(crate) struct Rules {
    installed: Option<DateTime<Utc>>,
    days: f64,
    min_done: f64,
}

impl Rules {
    pub(crate) fn read(conn: &Connection) -> Result<Self> {
        let installed = get_setting(conn, "installed_at")?
            .map(|stored| {
                stored
                    .as_str()
                    .and_then(from_iso)
                    .ok_or_else(|| Error::Internal(format!("bad stored time {stored}")))
            })
            .transpose()?;
        Ok(Self {
            installed,
            days: setting(conn, "observation_days", OBSERVATION_DAYS)?,
            min_done: setting(conn, "observation_min_done", MIN_DONE)?.trunc(),
        })
    }

    pub(crate) fn mode(&self, done: usize, now: DateTime<Utc>) -> Mode {
        mode(done, self.installed, now, self.days, self.min_done)
    }
}

fn weighting(conn: &Connection) -> Result<(f64, f64)> {
    Ok((
        setting(conn, "shrinkage_k", K)?,
        setting(conn, "half_life_days", HALF_LIFE)?,
    ))
}

fn newest_done<'a>(training: &'a [Task], category_id: &str) -> Vec<&'a Task> {
    let mut own: Vec<&Task> = training
        .iter()
        .filter(|t| t.category_id.as_deref() == Some(category_id))
        .collect();
    own.sort_by_key(|t| std::cmp::Reverse(finished_at(t)));
    own
}

fn recent(tasks: &[&Task]) -> Vec<RecentOut> {
    tasks
        .iter()
        .take(RECENT)
        .map(|t| RecentOut {
            task_id: t.id.clone(),
            title: t.title.clone(),
            estimate_min: t.estimate_min.unwrap_or_default(),
            active_min: t.active_min.unwrap_or_default(),
        })
        .collect()
}

pub fn spread(
    conn: &Connection,
    category_id: Option<&str>,
    now: DateTime<Utc>,
) -> Result<Option<Spread>> {
    let rules = Rules::read(conn)?;
    let Some(category_id) = category_id else {
        return Ok(None);
    };
    let training = training_tasks(conn)?;
    if rules.mode(newest_done(&training, category_id).len(), now) != Mode::Prediction {
        return Ok(None);
    }
    let train = as_samples(&training, now);
    let (k, half_life) = weighting(conn)?;
    let own: Vec<&Sample> = train
        .iter()
        .filter(|x| x.category_id.as_deref() == Some(category_id))
        .collect();
    let chosen = if own.len() >= POOL_BELOW {
        own
    } else {
        train.iter().collect()
    };
    let centres: HashMap<Option<&str>, f64> = chosen
        .iter()
        .map(|x| x.category_id.as_deref())
        .collect::<HashSet<_>>()
        .into_iter()
        .map(|c| (c, bias(&train, c, k, half_life)))
        .collect();
    let residuals = chosen
        .iter()
        .map(|x| {
            (
                log_ratio(x.estimate_min, x.actual_min) - centres[&x.category_id.as_deref()],
                weight(x.age_days, x.retro, half_life),
            )
        })
        .filter(|r| r.1 > 0.0)
        .collect();
    let multiplier = bias(&train, Some(category_id), k, half_life).exp();
    Ok(Some((multiplier, residuals)))
}

fn rates(
    past: &[History],
    category_id: &str,
    types: &[PartType],
    now: DateTime<Utc>,
    half_life: f64,
) -> Option<RatesOut> {
    let own: Vec<_> = past
        .iter()
        .filter(|h| h.category_id.as_deref() == Some(category_id))
        .map(|h| part_sample(h, now))
        .collect();
    let got = level_b::fit(&own, half_life)?;
    let setup_min = Some(got.setup_min).filter(|m| *m >= SMALLEST_SHOWN_MIN);
    let mut parts: Vec<PartRateOut> = got
        .per_unit
        .iter()
        .filter(|(_, rate)| **rate >= SMALLEST_SHOWN_MIN)
        .filter_map(|(id, &min_per_unit)| {
            let kind = types.iter().find(|t| t.id == *id)?;
            Some(PartRateOut {
                label: kind.label.clone(),
                unit: kind.unit.clone(),
                min_per_unit,
            })
        })
        .collect();
    parts.sort_by(|a, b| a.label.cmp(&b.label));
    (setup_min.is_some() || !parts.is_empty()).then_some(RatesOut { setup_min, parts })
}

pub fn calibration(conn: &Connection, now: DateTime<Utc>) -> Result<CalibrationOut> {
    let rules = Rules::read(conn)?;
    let training = training_tasks(conn)?;
    let train = as_samples(&training, now);
    let (k, half_life) = weighting(conn)?;
    let past = history(conn)?;
    let types = PartType::select(conn, "", [])?;
    let categories = Category::select(conn, "ORDER BY name", [])?
        .into_iter()
        .map(|category| {
            let own = newest_done(&training, &category.id);
            let state = rules.mode(own.len(), now);
            let predicting = state == Mode::Prediction;
            CategoryProgressOut {
                done_count: own.len(),
                mode: state,
                multiplier: predicting
                    .then(|| bias(&train, Some(&category.id), k, half_life).exp()),
                recent: recent(&own),
                rates: predicting
                    .then(|| rates(&past, &category.id, &types, now, half_life))
                    .flatten(),
                category_id: category.id,
                name: category.name,
            }
        })
        .collect();
    Ok(CalibrationOut {
        min_done: rules.min_done as i64,
        observing_until: rules.installed.unwrap_or(now) + span(rules.days),
        categories,
    })
}

pub fn reveal(conn: &Connection, task_id: &str) -> Result<Option<RevealOut>> {
    let newest = Prediction::select(
        conn,
        "WHERE task_id = ?1 ORDER BY created_at DESC, shown DESC, rowid DESC LIMIT 1",
        [task_id],
    )?
    .pop();
    let Some(newest) = newest.filter(|p| p.shown) else {
        return Ok(None);
    };
    let Some(category_id) = Task::get(conn, task_id)?.and_then(|t| t.category_id) else {
        return Ok(None);
    };
    let category = Category::get(conn, &category_id)?;
    let training = training_tasks(conn)?;
    let own = newest_done(&training, &category_id);
    Ok(Some(RevealOut {
        category: category.map_or_else(|| "this category".into(), |c| c.name),
        point_min: newest.point_min,
        low_min: newest.low_min,
        high_min: newest.high_min,
        done_count: own.len(),
        recent: recent(&own),
        model_level: newest.model_level,
    }))
}

pub fn record_prediction(
    conn: &Connection,
    task: &Task,
    now: DateTime<Utc>,
    show: bool,
) -> Result<()> {
    let Some(estimate) = task.estimate_min else {
        return Ok(());
    };
    if task.source == "retro" {
        return Ok(());
    }
    let rules = Rules::read(conn)?;
    let category = task.category_id.as_deref();
    let shown = match category {
        Some(category) if show => {
            let done = newest_done(&training_tasks(conn)?, category).len();
            rules.mode(done, now) == Mode::Prediction
        }
        _ => false,
    };
    let planned = planned(&parts_of(conn, &task.id)?);
    let past = history(conn)?;
    let mut own: Vec<&History> = Vec::new();
    if category.is_some() && !planned.is_empty() {
        own = past
            .iter()
            .filter(|h| {
                h.category_id.as_deref() == category && !h.planned.is_empty() && evaluated(h)
            })
            .collect();
        own.sort_by_key(|h| h.stopped_at);
        own.drain(..own.len().saturating_sub(RECENT_STEPS));
    }
    let new = Target {
        category_id: task.category_id.clone(),
        estimate_min: estimate as f64,
        created_at: now,
        planned,
    };
    let targets: Vec<Subject> = own
        .into_iter()
        .map(Subject::Past)
        .chain([Subject::New(&new)])
        .collect();
    let (k, half_life) = weighting(conn)?;
    let step = walk(&past, &targets, k, half_life)
        .into_iter()
        .find(|s| matches!(s.target, Subject::New(_)))
        .ok_or_else(|| Error::Internal("no forecast for the new task".into()))?;
    let mut levels: Vec<(&str, &str, Forecast)> = vec![("A", level_a::MODEL_VERSION, step.a)];
    if let Some(b) = step.b {
        levels.push(("B", level_b::MODEL_VERSION, b));
        levels.push(("C", level_c::MODEL_VERSION, step.c));
    }
    let last = levels.len() - 1;
    for (index, (level, version, got)) in levels.into_iter().enumerate() {
        if ![got.point_min, got.low_min, got.high_min]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(Error::Internal(format!(
                "level {level} forecast is not finite"
            )));
        }
        Prediction {
            id: new_id(),
            task_id: task.id.clone(),
            model_level: level.into(),
            model_version: version.into(),
            point_min: got.point_min,
            low_min: got.low_min,
            high_min: got.high_min,
            shown: shown && index == last,
            created_at: now,
        }
        .insert(conn)?;
    }
    Ok(())
}
