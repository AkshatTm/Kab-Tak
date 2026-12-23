use serde::Serialize;
use serde_json::{Map, Value};

use crate::timer::inputs::{MAX_ESTIMATE_MIN, MAX_QTY};
use crate::validate::{Cx, Validate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    CreateTask,
    UpdateTask,
    StopWithOutcome,
    RetroLog,
    PlanCheck,
    Question,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParsedPart {
    #[serde(rename = "type")]
    pub kind: String,
    pub quantity: f64,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParsedTask {
    pub title: String,
    pub category: Option<String>,
    pub estimate_min: Option<i64>,
    pub actual_min: Option<i64>,
    pub familiarity: Option<String>,
    pub tentative: bool,
    pub parts: Vec<ParsedPart>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParseResult {
    pub intent: Intent,
    pub task: Option<ParsedTask>,
    pub extra_tasks: Vec<ParsedTask>,
    pub confidence: f64,
    pub clarifying_question: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompletedByIndex {
    pub index: i64,
    pub completed_qty: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutcomeParse {
    pub parts: Vec<CompletedByIndex>,
}

const INTENTS: [(&str, Intent); 7] = [
    ("create_task", Intent::CreateTask),
    ("update_task", Intent::UpdateTask),
    ("stop_with_outcome", Intent::StopWithOutcome),
    ("retro_log", Intent::RetroLog),
    ("plan_check", Intent::PlanCheck),
    ("question", Intent::Question),
    ("unknown", Intent::Unknown),
];

fn intent(cx: &mut Cx, value: &Value) -> Option<Intent> {
    let name = cx.literal(value, &INTENTS.map(|(name, _)| name))?;
    INTENTS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, intent)| *intent)
}

fn part(cx: &mut Cx, value: &Value) -> Option<ParsedPart> {
    let map = cx.object(value)?;
    let kind = cx.required(map, "type", Cx::string);
    let quantity = cx.required(map, "quantity", |cx, v| cx.quantity(v, false, MAX_QTY));
    let unit = cx.optional(map, "unit", Cx::string);
    Some(ParsedPart {
        kind: kind?,
        quantity: quantity?,
        unit: unit?,
    })
}

fn minutes(cx: &mut Cx, map: &Map<String, Value>, key: &str) -> Option<Option<i64>> {
    cx.optional(map, key, |cx, v| cx.int_in(v, 1, MAX_ESTIMATE_MIN))
}

fn task(cx: &mut Cx, value: &Value) -> Option<ParsedTask> {
    let map = cx.object(value)?;
    let title = cx.required(map, "title", |cx, v| cx.text_in(v, 1, usize::MAX, true));
    let category = cx.optional(map, "category", Cx::string);
    let estimate_min = minutes(cx, map, "estimate_min");
    let actual_min = minutes(cx, map, "actual_min");
    let familiarity = cx.optional(map, "familiarity", |cx, v| {
        cx.literal(v, &["new", "familiar"])
    });
    let tentative = cx.or_default(map, "tentative", false, Cx::boolean);
    let parts = cx.or_default(map, "parts", Vec::new(), |cx, v| cx.list(v, part));
    Some(ParsedTask {
        title: title?,
        category: category?,
        estimate_min: estimate_min?,
        actual_min: actual_min?,
        familiarity: familiarity?,
        tentative: tentative?,
        parts: parts?,
    })
}

impl Validate for ParseResult {
    const NAME: &'static str = "ParseResult";
    const NULL_IS_DEFAULT: bool = true;

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let intent = cx.required(map, "intent", intent);
        let task_found = cx.optional(map, "task", task);
        let extra_tasks = cx.or_default(map, "extra_tasks", Vec::new(), |cx, v| cx.list(v, task));
        let confidence = cx.or_default(map, "confidence", 0.0, Cx::float);
        let clarifying_question = cx.optional(map, "clarifying_question", Cx::string);
        Some(Self {
            intent: intent?,
            task: task_found?,
            extra_tasks: extra_tasks?,
            confidence: confidence?,
            clarifying_question: clarifying_question?,
        })
    }
}

fn completed(cx: &mut Cx, value: &Value) -> Option<CompletedByIndex> {
    let map = cx.object(value)?;
    let index = cx.required(map, "index", Cx::int);
    let completed_qty = cx.required(map, "completed_qty", |cx, v| cx.quantity(v, true, MAX_QTY));
    Some(CompletedByIndex {
        index: index?,
        completed_qty: completed_qty?,
    })
}

impl Validate for OutcomeParse {
    const NAME: &'static str = "OutcomeParse";
    const NULL_IS_DEFAULT: bool = true;

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        let parts = cx.or_default(map, "parts", Vec::new(), |cx, v| cx.list(v, completed));
        Some(Self { parts: parts? })
    }
}
