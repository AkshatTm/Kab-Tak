use serde::Serialize;
use serde_json::Value;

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

impl Validate for ParseResult {
    const NAME: &'static str = "ParseResult";
    const NULL_IS_DEFAULT: bool = true;

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        todo!()
    }
}

impl Validate for OutcomeParse {
    const NAME: &'static str = "OutcomeParse";
    const NULL_IS_DEFAULT: bool = true;

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        todo!()
    }
}
