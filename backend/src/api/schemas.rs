use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::calib::service::RevealOut;
use crate::timer::inputs::TaskCreate;
use crate::timer::recovery::Reason;
use crate::timer::service::TaskView;
use crate::validate::{Cx, Validate};

pub const TEXT_MAX: usize = 4000;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PartOut {
    pub id: String,
    pub part_type_id: String,
    pub planned_qty: f64,
    pub completed_qty: Option<f64>,
    pub order: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskOut {
    pub id: String,
    pub title: String,
    pub raw_text: Option<String>,
    pub category_id: Option<String>,
    pub estimate_min: Option<i64>,
    pub status: String,
    pub outcome: Option<String>,
    pub tentative: bool,
    pub familiarity: Option<String>,
    pub source: String,
    #[serde(serialize_with = "crate::time::api")]
    pub created_at: DateTime<Utc>,
    #[serde(serialize_with = "crate::time::api_opt")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(serialize_with = "crate::time::api_opt")]
    pub stopped_at: Option<DateTime<Utc>>,
    pub active_min: Option<f64>,
    pub wall_min: Option<f64>,
    pub parts: Vec<PartOut>,
    #[serde(serialize_with = "crate::time::api_opt")]
    pub open_session_start: Option<DateTime<Utc>>,
    pub closed_min: f64,
    #[serde(serialize_with = "crate::time::api_opt")]
    pub stop_requested_at: Option<DateTime<Utc>>,
}

impl From<TaskView> for TaskOut {
    fn from(view: TaskView) -> Self {
        let t = view.task;
        let parts = view.parts.into_iter().map(|p| PartOut {
            id: p.id,
            part_type_id: p.part_type_id,
            planned_qty: p.planned_qty,
            completed_qty: p.completed_qty,
            order: p.order,
        });
        Self {
            id: t.id,
            title: t.title,
            raw_text: t.raw_text,
            category_id: t.category_id,
            estimate_min: t.estimate_min,
            status: t.status,
            outcome: t.outcome,
            tentative: t.tentative,
            familiarity: t.familiarity,
            source: t.source,
            created_at: t.created_at,
            started_at: t.started_at,
            stopped_at: t.stopped_at,
            active_min: t.active_min,
            wall_min: t.wall_min,
            parts: parts.collect(),
            open_session_start: view.open_session_start,
            closed_min: view.closed_min,
            stop_requested_at: view.stop_requested_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CreatedTaskOut {
    #[serde(flatten)]
    pub task: TaskOut,
    pub reveal: Option<RevealOut>,
}

impl From<TaskView> for CreatedTaskOut {
    fn from(mut view: TaskView) -> Self {
        let reveal = view.reveal.take();
        Self {
            task: view.into(),
            reveal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecoveryOut {
    pub task: TaskOut,
    #[serde(serialize_with = "crate::time::api")]
    pub suggested_at: DateTime<Utc>,
    pub reason: Reason,
    #[serde(serialize_with = "crate::time::api")]
    pub gap_end: DateTime<Utc>,
    pub long_gap: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingsOut {
    pub idle_after_min: i64,
    pub keys: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsIn {
    pub keys: Vec<(String, String)>,
    pub new_category: Option<String>,
}

pub const KEY_MAX: usize = 512;
pub const CATEGORY_MAX: usize = 60;

fn api_key(cx: &mut Cx, value: &Value) -> Option<String> {
    let key = cx.text_in(value, 1, KEY_MAX, true)?;
    if key.bytes().all(|b| b.is_ascii_graphic()) {
        Some(key)
    } else {
        cx.fail("value_error", "Value error, not an API key")
    }
}

impl Validate for SettingsIn {
    const NAME: &'static str = "SettingsIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let keys = cx.optional(map, "keys", |cx, v| {
            let given = cx.dict(v)?;
            let read: Vec<Option<(String, String)>> = given
                .keys()
                .map(|name| {
                    let key = cx.required(&given, name, api_key)?;
                    Some((name.clone(), key))
                })
                .collect();
            read.into_iter().collect::<Option<Vec<_>>>()
        });
        let new_category = cx.optional(map, "new_category", |cx, v| {
            cx.text_in(v, 1, CATEGORY_MAX, true)
        });
        Some(Self {
            keys: keys?.unwrap_or_default(),
            new_category: new_category?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoryOut {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PartTypeOut {
    pub id: String,
    pub key: String,
    pub unit: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Health {
    pub status: &'static str,
    pub version: &'static str,
    pub db: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatIn {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CorrectionIn {
    pub raw_text: String,
    pub llm_output_json: Option<Map<String, Value>>,
    pub corrected_json: TaskCreate,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CorrectionOut {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutcomeIn {
    pub task_id: String,
    pub text: String,
}

impl Validate for ChatIn {
    const NAME: &'static str = "ChatIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let text = cx.required(map, "text", |cx, v| cx.text_in(v, 1, TEXT_MAX, true));
        Some(Self { text: text? })
    }
}

impl Validate for CorrectionIn {
    const NAME: &'static str = "CorrectionIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let raw_text = cx.required(map, "raw_text", |cx, v| cx.text_in(v, 1, TEXT_MAX, true));
        let llm_output_json = cx.optional(map, "llm_output_json", Cx::dict);
        let corrected_json = cx.required(map, "corrected_json", TaskCreate::validate);
        Some(Self {
            raw_text: raw_text?,
            llm_output_json: llm_output_json?,
            corrected_json: corrected_json?,
        })
    }
}

impl Validate for OutcomeIn {
    const NAME: &'static str = "OutcomeIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let task_id = cx.required(map, "task_id", Cx::string);
        let text = cx.required(map, "text", |cx, v| cx.text_in(v, 1, TEXT_MAX, true));
        Some(Self {
            task_id: task_id?,
            text: text?,
        })
    }
}
