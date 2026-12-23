use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::Result;
use crate::api::schemas::TaskOut;
use crate::chat::fastpath::Command;
use crate::db::Db;
use crate::llm::Completer;
use crate::timer::inputs::{CompletedPart, RetroCard, TaskCreate};
use crate::timer::service::TaskService;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Needs {
    Outcome,
    ResolveRunning,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatResponse {
    pub intent: String,
    pub reply: String,
    pub cards: Vec<TaskCreate>,
    pub parsed: bool,
    pub parse_json: Option<Value>,
    pub retro_cards: Vec<RetroCard>,
    pub command: Option<Command>,
    pub needs: Option<Needs>,
    pub preset: Option<String>,
    pub task: Option<TaskOut>,
    pub running_task: Option<TaskOut>,
    #[serde(serialize_with = "crate::time::api_opt")]
    pub stop_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutcomeResponse {
    pub reply: String,
    pub parsed: bool,
    pub parts: Vec<CompletedPart>,
}

pub struct ChatService {
    db: Arc<Db>,
    completer: Arc<dyn Completer>,
    tasks: Arc<TaskService>,
}

impl ChatService {
    pub fn new(db: Arc<Db>, completer: Arc<dyn Completer>, tasks: Arc<TaskService>) -> Self {
        Self {
            db,
            completer,
            tasks,
        }
    }

    pub fn parse(&self, text: &str) -> Result<ChatResponse> {
        todo!()
    }

    pub fn parse_outcome(&self, task_id: &str, text: &str) -> Result<OutcomeResponse> {
        todo!()
    }

    pub fn add_correction(
        &self,
        raw_text: &str,
        llm_output: Option<&Value>,
        corrected: &TaskCreate,
    ) -> Result<String> {
        todo!()
    }
}
