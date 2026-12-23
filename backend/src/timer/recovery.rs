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
    if session_start >= gap_to {
        return None;
    }
    let requested = stop_requested.filter(|at| gap_from.is_none_or(|from| *at <= from));
    let seen = gap_from.filter(|from| session_start < *from && *from <= gap_to);
    let (at, reason) = match (requested, seen) {
        (Some(at), _) => (at, Reason::StopRequested),
        (None, Some(at)) => (at, Reason::LastSeen),
        (None, None) => (session_start, Reason::Started),
    };
    Some(Suggestion { at, reason })
}
