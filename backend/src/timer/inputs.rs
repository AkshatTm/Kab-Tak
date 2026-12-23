use serde::Serialize;
use serde_json::Value;

use crate::time::At;
use crate::validate::{Cx, Validate};

pub const MAX_ESTIMATE_MIN: i64 = 10_000;
pub const MAX_QTY: f64 = 100_000.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PartIn {
    pub part_type_id: String,
    pub planned_qty: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskCreate {
    pub title: String,
    pub raw_text: Option<String>,
    pub category_id: Option<String>,
    pub estimate_min: Option<i64>,
    pub tentative: bool,
    pub familiarity: Option<String>,
    pub source: String,
    pub parts: Vec<PartIn>,
    pub client_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RetroCard {
    pub title: String,
    pub raw_text: Option<String>,
    pub category_id: Option<String>,
    pub estimate_min: Option<i64>,
    pub active_min: Option<i64>,
    pub outcome: String,
    pub parts: Vec<PartIn>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RetroIn {
    pub title: String,
    pub raw_text: Option<String>,
    pub category_id: Option<String>,
    pub estimate_min: Option<i64>,
    pub active_min: i64,
    pub outcome: String,
    pub parts: Vec<PartIn>,
    pub client_key: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TaskPatch {
    pub title: Option<Option<String>>,
    pub raw_text: Option<Option<String>>,
    pub category_id: Option<Option<String>>,
    pub estimate_min: Option<Option<i64>>,
    pub tentative: Option<Option<bool>>,
    pub familiarity: Option<Option<String>>,
    pub parts: Option<Vec<PartIn>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PauseIn {
    pub at: Option<At>,
    pub idle: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeepGoingIn {
    pub answers_recovery: bool,
}

impl Default for KeepGoingIn {
    fn default() -> Self {
        Self {
            answers_recovery: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompletedPart {
    pub part_id: String,
    pub completed_qty: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StopIn {
    pub outcome: String,
    pub completed_parts: Vec<CompletedPart>,
    pub at: Option<At>,
    pub recovered: bool,
}

impl Validate for PartIn {
    const NAME: &'static str = "PartIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let part_type_id = cx.required(map, "part_type_id", Cx::string);
        let planned_qty = cx.required(map, "planned_qty", |cx, v| cx.quantity(v, false, MAX_QTY));
        Some(Self {
            part_type_id: part_type_id?,
            planned_qty: planned_qty?,
        })
    }
}

impl Validate for TaskCreate {
    const NAME: &'static str = "TaskCreate";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let title = cx.required(map, "title", |cx, v| cx.text_in(v, 1, usize::MAX, false));
        let raw_text = cx.optional(map, "raw_text", Cx::string);
        let category_id = cx.optional(map, "category_id", Cx::string);
        let estimate_min = cx.optional(map, "estimate_min", |cx, v| {
            cx.int_in(v, 1, MAX_ESTIMATE_MIN)
        });
        let tentative = cx.or_default(map, "tentative", false, Cx::boolean);
        let familiarity = cx.optional(map, "familiarity", |cx, v| {
            cx.literal(v, &["new", "familiar"])
        });
        let source = cx.or_default(map, "source", "manual".to_owned(), |cx, v| {
            cx.literal(v, &["chat", "retro", "manual"])
        });
        let parts = cx.or_default(map, "parts", Vec::new(), |cx, v| {
            cx.list(v, PartIn::validate)
        });
        let client_key = cx.optional(map, "client_key", |cx, v| cx.optional_text_in(v, 1, 64));
        Some(Self {
            title: title?,
            raw_text: raw_text?,
            category_id: category_id?,
            estimate_min: estimate_min?,
            tentative: tentative?,
            familiarity: familiarity?,
            source: source?,
            parts: parts?,
            client_key: client_key?,
        })
    }
}

impl Validate for RetroCard {
    const NAME: &'static str = "RetroCard";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let title = cx.required(map, "title", |cx, v| cx.text_in(v, 1, usize::MAX, false));
        let raw_text = cx.optional(map, "raw_text", Cx::string);
        let category_id = cx.optional(map, "category_id", Cx::string);
        let estimate_min = cx.optional(map, "estimate_min", |cx, v| {
            cx.int_in(v, 1, MAX_ESTIMATE_MIN)
        });
        let active_min = cx.optional(map, "active_min", |cx, v| cx.int_in(v, 1, MAX_ESTIMATE_MIN));
        let outcome = cx.or_default(map, "outcome", "done".to_owned(), |cx, v| {
            cx.literal(v, &["done", "partly", "stuck"])
        });
        let parts = cx.or_default(map, "parts", Vec::new(), |cx, v| {
            cx.list(v, PartIn::validate)
        });
        Some(Self {
            title: title?,
            raw_text: raw_text?,
            category_id: category_id?,
            estimate_min: estimate_min?,
            active_min: active_min?,
            outcome: outcome?,
            parts: parts?,
        })
    }
}

impl Validate for RetroIn {
    const NAME: &'static str = "RetroIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let title = cx.required(map, "title", |cx, v| cx.text_in(v, 1, usize::MAX, false));
        let raw_text = cx.optional(map, "raw_text", Cx::string);
        let category_id = cx.optional(map, "category_id", Cx::string);
        let estimate_min = cx.optional(map, "estimate_min", |cx, v| {
            cx.int_in(v, 1, MAX_ESTIMATE_MIN)
        });
        let active_min = cx.required(map, "active_min", |cx, v| cx.int_in(v, 1, MAX_ESTIMATE_MIN));
        let outcome = cx.or_default(map, "outcome", "done".to_owned(), |cx, v| {
            cx.literal(v, &["done", "partly", "stuck"])
        });
        let parts = cx.or_default(map, "parts", Vec::new(), |cx, v| {
            cx.list(v, PartIn::validate)
        });
        let client_key = cx.optional(map, "client_key", |cx, v| cx.optional_text_in(v, 1, 64));
        Some(Self {
            title: title?,
            raw_text: raw_text?,
            category_id: category_id?,
            estimate_min: estimate_min?,
            active_min: active_min?,
            outcome: outcome?,
            parts: parts?,
            client_key: client_key?,
        })
    }
}

impl Validate for TaskPatch {
    const NAME: &'static str = "TaskPatch";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let title = cx.patch(map, "title", |cx, v| cx.optional_text_in(v, 1, usize::MAX));
        let raw_text = cx.patch(map, "raw_text", Cx::string);
        let category_id = cx.patch(map, "category_id", Cx::string);
        let estimate_min = cx.patch(map, "estimate_min", |cx, v| {
            cx.int_in(v, 1, MAX_ESTIMATE_MIN)
        });
        let tentative = cx.patch(map, "tentative", Cx::boolean);
        let familiarity = cx.patch(map, "familiarity", |cx, v| {
            cx.literal(v, &["new", "familiar"])
        });
        let parts = cx.optional(map, "parts", |cx, v| cx.list(v, PartIn::validate));
        Some(Self {
            title: title?,
            raw_text: raw_text?,
            category_id: category_id?,
            estimate_min: estimate_min?,
            tentative: tentative?,
            familiarity: familiarity?,
            parts: parts?,
        })
    }
}

impl Validate for PauseIn {
    const NAME: &'static str = "PauseIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let at = cx.optional(map, "at", Cx::datetime);
        let idle = cx.or_default(map, "idle", false, Cx::boolean);
        Some(Self {
            at: at?,
            idle: idle?,
        })
    }
}

impl Validate for KeepGoingIn {
    const NAME: &'static str = "KeepGoingIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let answers_recovery = cx.or_default(map, "answers_recovery", true, Cx::boolean);
        Some(Self {
            answers_recovery: answers_recovery?,
        })
    }
}

impl Validate for CompletedPart {
    const NAME: &'static str = "CompletedPart";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let part_id = cx.required(map, "part_id", Cx::string);
        let completed_qty =
            cx.required(map, "completed_qty", |cx, v| cx.quantity(v, true, MAX_QTY));
        Some(Self {
            part_id: part_id?,
            completed_qty: completed_qty?,
        })
    }
}

impl Validate for StopIn {
    const NAME: &'static str = "StopIn";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let outcome = cx.required(map, "outcome", |cx, v| {
            cx.literal(v, &["done", "partly", "stuck"])
        });
        let completed_parts = cx.or_default(map, "completed_parts", Vec::new(), |cx, v| {
            cx.list(v, CompletedPart::validate)
        });
        let at = cx.optional(map, "at", Cx::datetime);
        let recovered = cx.or_default(map, "recovered", false, Cx::boolean);
        Some(Self {
            outcome: outcome?,
            completed_parts: completed_parts?,
            at: at?,
            recovered: recovered?,
        })
    }
}
