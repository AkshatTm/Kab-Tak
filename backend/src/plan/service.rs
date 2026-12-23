use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::Result;
use crate::calib::service::{setting, spread};
use crate::db::Db;
use crate::plan::monte_carlo::{Item, SEED, Totals, simulate};
use crate::timer::inputs::MAX_ESTIMATE_MIN;
use crate::validate::{Cx, Validate};

pub const BUFFER_MIN: f64 = 5.0;
pub const MAX_TASKS: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct PlanTaskIn {
    pub estimate_min: i64,
    pub category_id: Option<String>,
    pub tentative: bool,
    pub low_priority: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlanIn {
    pub tasks: Vec<PlanTaskIn>,
    pub available_min: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanOut {
    pub median_min: f64,
    pub p80_min: f64,
    pub p_fit: f64,
    pub buffer_min: f64,
    pub face_value: Vec<usize>,
    pub drop: Vec<usize>,
    pub after: Option<Totals>,
}

impl Validate for PlanTaskIn {
    const NAME: &'static str = "PlanTaskIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let estimate_min = cx.required(map, "estimate_min", |cx, v| {
            cx.int_in(v, 1, MAX_ESTIMATE_MIN)
        });
        let category_id = cx.optional(map, "category_id", Cx::string);
        let tentative = cx.or_default(map, "tentative", false, Cx::boolean);
        let low_priority = cx.or_default(map, "low_priority", false, Cx::boolean);
        Some(Self {
            estimate_min: estimate_min?,
            category_id: category_id?,
            tentative: tentative?,
            low_priority: low_priority?,
        })
    }
}

impl Validate for PlanIn {
    const NAME: &'static str = "PlanIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let tasks = cx.required(map, "tasks", |cx, v| {
            cx.list_in(v, 1, MAX_TASKS, PlanTaskIn::validate)
        });
        let available_min = cx.required(map, "available_min", |cx, v| {
            cx.int_in(v, 1, MAX_ESTIMATE_MIN)
        });
        Some(Self {
            tasks: tasks?,
            available_min: available_min?,
        })
    }
}

pub fn check_plan(db: &Db, now: DateTime<Utc>, plan: &PlanIn) -> Result<PlanOut> {
    let counted: Vec<usize> = (0..plan.tasks.len())
        .filter(|&i| !plan.tasks[i].tentative)
        .collect();
    let mut items = Vec::new();
    let mut face_value = Vec::new();
    let buffer = db.read(|conn| {
        let buffer = setting(conn, "transition_buffer_min", BUFFER_MIN)?.max(0.0);
        for &i in &counted {
            let task = &plan.tasks[i];
            let known = spread(conn, task.category_id.as_deref(), now)?;
            if known.is_none() {
                face_value.push(i);
            }
            let (multiplier, residuals) = known.unwrap_or((1.0, Vec::new()));
            items.push(Item {
                point_min: task.estimate_min as f64 * multiplier,
                residuals,
                low_priority: task.low_priority,
            });
        }
        Ok(buffer)
    })?;
    let got = simulate(&items, plan.available_min as f64, buffer, SEED);
    Ok(PlanOut {
        median_min: got.check.median_min,
        p80_min: got.check.p80_min,
        p_fit: got.check.p_fit,
        buffer_min: buffer * items.len().saturating_sub(1) as f64,
        face_value,
        drop: got.drop.iter().map(|&i| counted[i]).collect(),
        after: got.after,
    })
}
