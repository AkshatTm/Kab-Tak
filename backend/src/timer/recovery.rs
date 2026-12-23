use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    StopRequested,
    LastSeen,
    Started,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Suggestion {
    pub at: DateTime<Utc>,
    pub reason: Reason,
}

pub fn suggest_stop(
    session_start: DateTime<Utc>,
    gap_from: Option<DateTime<Utc>>,
    gap_to: DateTime<Utc>,
    stop_requested: Option<DateTime<Utc>>,
) -> Option<Suggestion> {
    todo!()
}
