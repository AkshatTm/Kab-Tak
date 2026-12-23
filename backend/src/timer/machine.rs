use chrono::{DateTime, Utc};

use crate::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Draft,
    Ready,
    Running,
    Paused,
    Stopped,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Stopped => "stopped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::Draft,
            Self::Ready,
            Self::Running,
            Self::Paused,
            Self::Stopped,
        ]
        .into_iter()
        .find(|status| status.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: DateTime<Utc>,
    pub end: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub status: Status,
    pub estimate_min: Option<i64>,
    pub sessions: Vec<Span>,
    pub stopped_at: Option<DateTime<Utc>>,
}

pub fn start(task: &Task, now: DateTime<Utc>) -> Result<Task> {
    todo!()
}

pub fn resume(task: &Task, now: DateTime<Utc>) -> Result<Task> {
    todo!()
}

pub fn pause(task: &Task, now: DateTime<Utc>, at: Option<DateTime<Utc>>) -> Result<Task> {
    todo!()
}

pub fn stop(task: &Task, now: DateTime<Utc>, at: Option<DateTime<Utc>>) -> Result<Task> {
    todo!()
}

pub fn undo(task: &Task, last_cmd: &str) -> Result<Task> {
    todo!()
}

pub fn active_min(task: &Task, now: DateTime<Utc>) -> f64 {
    todo!()
}

pub fn wall_min(task: &Task) -> Result<f64> {
    todo!()
}
