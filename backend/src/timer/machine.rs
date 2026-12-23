use chrono::{DateTime, Utc};

use crate::time::minutes_between;
use crate::{Error, Result};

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

fn expect(task: &Task, allowed: &[Status], cmd: &str) -> Result<()> {
    if allowed.contains(&task.status) {
        return Ok(());
    }
    Err(Error::InvalidTransition(format!(
        "cannot {cmd} a {} task",
        task.status.as_str()
    )))
}

fn checked_at(task: &Task, now: DateTime<Utc>, at: Option<DateTime<Utc>>) -> Result<DateTime<Utc>> {
    let at = at.unwrap_or(now);
    if at > now {
        return Err(Error::InvalidAt("at is in the future".into()));
    }
    let floor = task.sessions.last().and_then(|span| {
        if task.status == Status::Running {
            Some(span.start)
        } else {
            span.end
        }
    });
    if floor.is_some_and(|floor| at < floor) {
        return Err(Error::InvalidAt(
            "at is before the current span start / last span end".into(),
        ));
    }
    Ok(at)
}

fn moved(task: &Task, status: Status, sessions: Vec<Span>) -> Task {
    Task {
        status,
        sessions,
        ..task.clone()
    }
}

fn open(task: &Task, at: DateTime<Utc>) -> Task {
    let mut sessions = task.sessions.clone();
    sessions.push(Span {
        start: at,
        end: None,
    });
    moved(task, Status::Running, sessions)
}

fn closed(task: &Task, end: Option<DateTime<Utc>>) -> Vec<Span> {
    let mut sessions = task.sessions.clone();
    if let Some(last) = sessions.last_mut() {
        last.end = end;
    }
    sessions
}

pub fn start(task: &Task, now: DateTime<Utc>) -> Result<Task> {
    expect(task, &[Status::Ready], "start")?;
    Ok(open(task, now))
}

pub fn resume(task: &Task, now: DateTime<Utc>) -> Result<Task> {
    expect(task, &[Status::Paused], "resume")?;
    Ok(open(task, checked_at(task, now, None)?))
}

pub fn pause(task: &Task, now: DateTime<Utc>, at: Option<DateTime<Utc>>) -> Result<Task> {
    expect(task, &[Status::Running], "pause")?;
    let at = checked_at(task, now, at)?;
    Ok(moved(task, Status::Paused, closed(task, Some(at))))
}

pub fn stop(task: &Task, now: DateTime<Utc>, at: Option<DateTime<Utc>>) -> Result<Task> {
    expect(task, &[Status::Running, Status::Paused], "stop")?;
    let at = checked_at(task, now, at)?;
    let sessions = if task.status == Status::Running {
        closed(task, Some(at))
    } else {
        task.sessions.clone()
    };
    Ok(Task {
        stopped_at: Some(at),
        ..moved(task, Status::Stopped, sessions)
    })
}

pub fn undo(task: &Task, last_cmd: &str) -> Result<Task> {
    let spans = task.sessions.len();
    match (last_cmd, task.status) {
        ("start", Status::Running) if spans == 1 => Ok(moved(task, Status::Ready, Vec::new())),
        ("pause", Status::Paused) => Ok(moved(task, Status::Running, closed(task, None))),
        ("resume", Status::Running) if spans > 1 => Ok(moved(
            task,
            Status::Paused,
            task.sessions[..spans - 1].to_vec(),
        )),
        _ => Err(Error::InvalidTransition("nothing to undo".into())),
    }
}

pub fn active_min(task: &Task, now: DateTime<Utc>) -> f64 {
    task.sessions.iter().fold(0.0, |total, span| {
        total + (span.end.unwrap_or(now) - span.start).as_seconds_f64()
    }) / 60.0
}

pub fn wall_min(task: &Task) -> Result<f64> {
    match (task.stopped_at, task.sessions.first()) {
        (Some(stopped), Some(first)) => Ok(minutes_between(first.start, stopped)),
        _ => Err(Error::InvalidTransition(
            "wall_min needs a stopped task".into(),
        )),
    }
}
