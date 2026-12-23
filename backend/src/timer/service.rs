use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};

use crate::Result;
use crate::calib::service::{CalibrationOut, RevealOut};
use crate::db::Db;
use crate::db::rows::{Category, PartType, Task, TaskPart};
use crate::time::{At, Clock};
use crate::timer::inputs::{PauseIn, RetroIn, StopIn, TaskCreate, TaskPatch};
use crate::timer::recovery::Suggestion;

pub const LONG_GAP_MIN: i64 = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct TaskView {
    pub task: Task,
    pub parts: Vec<TaskPart>,
    pub open_session_start: Option<DateTime<Utc>>,
    pub closed_min: f64,
    pub stop_requested_at: Option<DateTime<Utc>>,
    pub reveal: Option<RevealOut>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recovery {
    pub view: TaskView,
    pub suggestion: Suggestion,
    pub gap_end: DateTime<Utc>,
    pub long_gap: bool,
}

pub struct TaskService {
    db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

impl TaskService {
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    pub fn db(&self) -> &Db {
        &self.db
    }

    pub fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    pub fn get_task(&self, task_id: &str) -> Result<TaskView> {
        todo!()
    }

    pub fn running_task(&self) -> Result<Option<TaskView>> {
        todo!()
    }

    pub fn current_task(&self) -> Result<Option<TaskView>> {
        todo!()
    }

    pub fn ready_task(&self) -> Result<Option<TaskView>> {
        todo!()
    }

    pub fn recovery(&self) -> Result<Option<Recovery>> {
        todo!()
    }

    pub fn list_tasks(&self, day: Option<NaiveDate>) -> Result<Vec<TaskView>> {
        todo!()
    }

    pub fn idle_after_min(&self) -> Result<i64> {
        todo!()
    }

    pub fn categories(&self) -> Result<Vec<Category>> {
        todo!()
    }

    pub fn part_types(&self) -> Result<Vec<PartType>> {
        todo!()
    }

    pub fn reveal(&self, task_id: &str) -> Option<RevealOut> {
        todo!()
    }

    pub fn calibration(&self) -> Result<CalibrationOut> {
        todo!()
    }

    pub fn create_task(&self, data: &TaskCreate) -> Result<TaskView> {
        todo!()
    }

    pub fn log_retro(&self, data: &RetroIn) -> Result<TaskView> {
        todo!()
    }

    pub fn update_task(&self, task_id: &str, data: &TaskPatch) -> Result<TaskView> {
        todo!()
    }

    pub fn start(&self, task_id: &str) -> Result<TaskView> {
        todo!()
    }

    pub fn resume(&self, task_id: &str) -> Result<TaskView> {
        todo!()
    }

    pub fn pause(&self, task_id: &str, body: &PauseIn) -> Result<TaskView> {
        todo!()
    }

    pub fn stop(&self, task_id: &str, body: &StopIn) -> Result<TaskView> {
        todo!()
    }

    pub fn request_stop(&self, task_id: &str, at: Option<At>) -> Result<TaskView> {
        todo!()
    }

    pub fn keep_going(&self, task_id: &str, answers_recovery: bool) -> Result<TaskView> {
        todo!()
    }

    pub fn begin_run(&self) -> Result<()> {
        todo!()
    }

    pub fn heartbeat(&self) -> Result<()> {
        todo!()
    }

    pub fn undo(&self) -> Result<TaskView> {
        todo!()
    }
}
