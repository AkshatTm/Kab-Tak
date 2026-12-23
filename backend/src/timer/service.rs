use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::calib::insights::{self, InsightsOut, Range};
use crate::calib::service::{self as calib, CalibrationOut, RevealOut};
use crate::db::rows::{
    self, Category, Event, PartType, Session, Task, TaskPart, add_event, get_setting, new_id,
    parts_of, put_setting, sessions_of,
};
use crate::db::{Db, transaction};
use crate::time::{At, Clock, from_iso, parse_cutoff, study_day, to_iso};
use crate::timer::inputs::{PartIn, PauseIn, RetroIn, StopIn, TaskCreate, TaskPatch};
use crate::timer::machine::{self, Span, Status};
use crate::timer::recovery::{Suggestion, suggest_stop};
use crate::{Error, Result};

pub const LONG_GAP_MIN: i64 = 5;

const UNDONE: &str = "timer_undone";
const STOP_REQUESTED: &str = "stop_requested";
const STOP_KEPT: &str = "stop_kept";
const LAST_SEEN: &str = "last_seen_at";
const GAP: &str = "activity_gap";

#[derive(Clone, Copy, PartialEq)]
enum Command {
    Start,
    Pause,
    Resume,
    Stop,
}

impl Command {
    const ALL: [Self; 4] = [Self::Start, Self::Pause, Self::Resume, Self::Stop];

    fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Stop => "stop",
        }
    }

    fn event(self) -> &'static str {
        match self {
            Self::Start => "task_started",
            Self::Pause => "task_paused",
            Self::Resume => "task_resumed",
            Self::Stop => "task_stopped",
        }
    }
}

struct Run<'a> {
    cmd: Command,
    at: Option<DateTime<Utc>>,
    stop: Option<&'a StopIn>,
    idle: bool,
}

struct Gap {
    from: Option<DateTime<Utc>>,
    to: DateTime<Utc>,
}

impl Gap {
    fn is_long(&self) -> bool {
        self.from
            .is_some_and(|from| self.to - from > TimeDelta::minutes(LONG_GAP_MIN))
    }
}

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
        self.db.read(|c| view(c, find(c, task_id)?))
    }

    pub fn running_task(&self) -> Result<Option<TaskView>> {
        self.db.read(running_view)
    }

    pub fn current_task(&self) -> Result<Option<TaskView>> {
        self.db.read(|c| {
            if let Some(running) = running_view(c)? {
                return Ok(Some(running));
            }
            first_view(
                c,
                "JOIN sessions ON sessions.task_id = tasks.id \
                 WHERE tasks.status = 'paused' ORDER BY sessions.end_at DESC LIMIT 1",
            )
        })
    }

    pub fn ready_task(&self) -> Result<Option<TaskView>> {
        self.db.read(|c| {
            first_view(
                c,
                "WHERE status = 'ready' ORDER BY tentative, created_at DESC LIMIT 1",
            )
        })
    }

    pub fn recovery(&self) -> Result<Option<Recovery>> {
        self.db.read(|c| {
            let Some(view) = running_view(c)? else {
                return Ok(None);
            };
            let Some(session_start) = view.open_session_start else {
                return Ok(None);
            };
            let Some(gap) = gap(c)? else {
                return Ok(None);
            };
            let suggestion = suggest_stop(session_start, gap.from, gap.to, view.stop_requested_at);
            Ok(suggestion.map(|suggestion| Recovery {
                view,
                suggestion,
                gap_end: gap.to,
                long_gap: gap.is_long(),
            }))
        })
    }

    pub fn list_tasks(&self, day: Option<NaiveDate>) -> Result<Vec<TaskView>> {
        self.db.read(|c| {
            let stored = setting_text(c, "day_starts_at", "04:00")?;
            let cutoff = parse_cutoff(&stored)
                .ok_or_else(|| Error::Internal(format!("bad day_starts_at {stored}")))?;
            let tz = self.clock.tz();
            let target = day.unwrap_or_else(|| study_day(self.clock.now(), tz, cutoff));
            Task::select(c, "ORDER BY created_at", [])?
                .into_iter()
                .filter(|t| study_day(t.started_at.unwrap_or(t.created_at), tz, cutoff) == target)
                .map(|t| view(c, t))
                .collect()
        })
    }

    pub fn idle_after_min(&self) -> Result<i64> {
        let stored = self.db.read(|c| setting_text(c, "idle_after_min", "10"))?;
        stored
            .trim()
            .parse()
            .map_err(|_| Error::Internal(format!("bad idle_after_min {stored}")))
    }

    pub fn categories(&self) -> Result<Vec<Category>> {
        self.db.read(|c| Category::select(c, "ORDER BY name", []))
    }

    pub fn add_category(&self, name: &str) -> Result<()> {
        let folded = name.to_lowercase();
        self.db.write(|tx| {
            let found = Category::select(tx, "", [])?;
            if found.iter().any(|c| c.name.to_lowercase() == folded) {
                return Err(Error::BadInput("that category already exists".into()));
            }
            Category {
                id: new_id(),
                name: name.to_owned(),
                parent_id: None,
                created_at: self.clock.now(),
            }
            .insert(tx)
        })
    }

    pub fn part_types(&self) -> Result<Vec<PartType>> {
        self.db
            .read(|c| PartType::select(c, "ORDER BY \"key\"", []))
    }

    pub fn reveal(&self, task_id: &str) -> Option<RevealOut> {
        reveal_on(&self.db.lock(), task_id)
    }

    pub fn calibration(&self) -> Result<CalibrationOut> {
        self.db.read(|c| calib::calibration(c, self.clock.now()))
    }

    pub fn insights(&self, range: Range) -> Result<InsightsOut> {
        self.db
            .read(|c| insights::insights(c, self.clock.now(), range))
    }

    pub fn create_task(&self, data: &TaskCreate) -> Result<TaskView> {
        let mut conn = self.db.lock();
        let now = self.clock.now();
        let (mut view, predict) = transaction(&mut conn, |tx| create(tx, data, now))?;
        if predict && !shadow(&mut conn, &view.task.id, now, true) {
            return Ok(view);
        }
        view.reveal = reveal_on(&conn, &view.task.id);
        Ok(view)
    }

    pub fn log_retro(&self, data: &RetroIn) -> Result<TaskView> {
        self.db.write(|tx| {
            let now = self.clock.now();
            check_refs(tx, data.category_id.as_deref(), &data.parts)?;
            let existing = match data.client_key.as_deref() {
                Some(key) => by_client_key(tx, key)?,
                None => None,
            };
            if existing.as_ref().is_some_and(|t| t.source != "retro") {
                return Err(Error::InvalidTransition(
                    "this card was already used for another task".into(),
                ));
            }
            let is_new = existing.is_none();
            let mut task = existing.unwrap_or_else(|| Task {
                id: new_id(),
                title: String::new(),
                raw_text: None,
                category_id: None,
                estimate_min: None,
                status: Status::Stopped.as_str().into(),
                outcome: None,
                tentative: false,
                familiarity: None,
                source: "retro".into(),
                created_at: now,
                started_at: None,
                stopped_at: Some(now),
                active_min: None,
                wall_min: None,
                client_key: None,
            });
            task.title = data.title.clone();
            task.raw_text = data.raw_text.clone();
            task.category_id = data.category_id.clone();
            task.estimate_min = data.estimate_min;
            task.active_min = Some(data.active_min as f64);
            task.outcome = Some(data.outcome.clone());
            task.client_key = data.client_key.clone();
            if is_new {
                task.insert(tx)?;
            } else {
                task.update(tx)?;
            }
            replace_parts(tx, &task.id, &data.parts)?;
            let payload = json!({ "active_min": data.active_min });
            add_event(tx, &task.id, "task_logged", now, payload)?;
            view(tx, task)
        })
    }

    pub fn update_task(&self, task_id: &str, data: &TaskPatch) -> Result<TaskView> {
        let mut conn = self.db.lock();
        let now = self.clock.now();
        let (view, moved) = transaction(&mut conn, |tx| update(tx, task_id, data, now))?;
        if moved {
            shadow(&mut conn, task_id, now, false);
        }
        Ok(view)
    }

    pub fn start(&self, task_id: &str) -> Result<TaskView> {
        self.run(task_id, Command::Start, None, None, false)
    }

    pub fn resume(&self, task_id: &str) -> Result<TaskView> {
        self.run(task_id, Command::Resume, None, None, false)
    }

    pub fn pause(&self, task_id: &str, body: &PauseIn) -> Result<TaskView> {
        self.run(task_id, Command::Pause, body.at, None, body.idle)
    }

    pub fn stop(&self, task_id: &str, body: &StopIn) -> Result<TaskView> {
        self.run(task_id, Command::Stop, body.at, Some(body), false)
    }

    pub fn request_stop(&self, task_id: &str, at: Option<At>) -> Result<TaskView> {
        self.db.write(|tx| {
            let now = self.clock.now();
            if get_setting(tx, LAST_SEEN)?.is_some() {
                beat(tx, now, false)?;
            }
            let task = find(tx, task_id)?;
            let at = aware(at)?.unwrap_or(now);
            machine::stop(&to_machine(tx, &task)?, now, Some(at))?;
            let payload = json!({ "at": to_iso(at) });
            add_event(tx, &task.id, STOP_REQUESTED, now, payload)?;
            view(tx, task)
        })
    }

    pub fn keep_going(&self, task_id: &str, answers_recovery: bool) -> Result<TaskView> {
        self.db.write(|tx| {
            let now = self.clock.now();
            let task = find(tx, task_id)?;
            if !is_open(&task) {
                return Err(Error::InvalidTransition(format!(
                    "nothing to keep timing on a {} task",
                    task.status
                )));
            }
            if pending_stop(tx, &task.id)?.is_some() {
                add_event(tx, &task.id, STOP_KEPT, now, json!({}))?;
            }
            if answers_recovery {
                rows::delete_setting(tx, GAP)?;
            }
            view(tx, task)
        })
    }

    pub fn begin_run(&self) -> Result<()> {
        self.db.write(|tx| beat(tx, self.clock.now(), true))
    }

    pub fn heartbeat(&self) -> Result<()> {
        self.db.write(|tx| beat(tx, self.clock.now(), false))
    }

    pub fn undo(&self) -> Result<TaskView> {
        self.db.write(|tx| {
            let now = self.clock.now();
            let nothing = || Error::InvalidTransition("nothing to undo".into());
            let kinds = Command::ALL.map(Command::event);
            let last = Event::select(
                tx,
                "WHERE type IN (?1, ?2, ?3, ?4, ?5) ORDER BY rowid DESC LIMIT 1",
                params![kinds[0], kinds[1], kinds[2], kinds[3], UNDONE],
            )?
            .pop()
            .ok_or_else(nothing)?;
            let cmd = Command::ALL.into_iter().find(|c| c.event() == last.kind);
            let (Some(cmd), Some(task_id)) = (cmd, last.task_id) else {
                return Err(nothing());
            };
            let mut task = find(tx, &task_id)?;
            let new = machine::undo(&to_machine(tx, &task)?, cmd.name())?;
            let mut sessions = sessions_of(tx, &task.id)?;
            let shorter = new.sessions.len() < sessions.len();
            if let Some(mut newest) = sessions.pop() {
                if shorter {
                    newest.delete(tx)?;
                } else {
                    newest.end_at = None;
                    newest.end_reason = None;
                    newest.update(tx)?;
                }
            }
            task.status = new.status.as_str().into();
            task.started_at = new.sessions.first().map(|s| s.start);
            task.update(tx)?;
            add_event(tx, &task.id, UNDONE, now, json!({ "undid": cmd.name() }))?;
            view(tx, task)
        })
    }

    fn run(
        &self,
        task_id: &str,
        cmd: Command,
        at: Option<At>,
        stop: Option<&StopIn>,
        idle: bool,
    ) -> Result<TaskView> {
        let run = Run {
            cmd,
            at: aware(at)?,
            stop,
            idle,
        };
        let mut conn = self.db.lock();
        let now = self.clock.now();
        transaction(&mut conn, |tx| {
            if get_setting(tx, LAST_SEEN)?.is_some() {
                beat(tx, now, false)?;
            }
            Ok(())
        })?;
        transaction(&mut conn, |tx| apply(tx, task_id, &run, now))
    }
}

fn aware(at: Option<At>) -> Result<Option<DateTime<Utc>>> {
    match at {
        None => Ok(None),
        Some(At::Aware(at)) => Ok(Some(at)),
        Some(At::Naive(_)) => Err(Error::BadInput("`at` must include a timezone".into())),
    }
}

fn apply(c: &Connection, task_id: &str, run: &Run, now: DateTime<Utc>) -> Result<TaskView> {
    let mut task = find(c, task_id)?;
    let old = to_machine(c, &task)?;
    let recovered = run.stop.is_some_and(|body| body.recovered);
    let cmd = run.cmd;
    if matches!(cmd, Command::Pause | Command::Stop) && !recovered {
        check_slept(c, &task, run.at.unwrap_or(now))?;
    }
    if matches!(cmd, Command::Start | Command::Resume)
        && let Some(other) =
            Task::select(c, "WHERE status = 'running' AND id != ?1", [task_id])?.pop()
    {
        return Err(Error::AlreadyRunning(other.id));
    }
    if let Some(body) = run.stop {
        check_parts(c, task_id, body)?;
    }
    let new = match cmd {
        Command::Start => machine::start(&old, now),
        Command::Resume => machine::resume(&old, now),
        Command::Pause => machine::pause(&old, now, run.at),
        Command::Stop => machine::stop(&old, now, run.at),
    }?;
    persist(c, &mut task, &old, &new, cmd, recovered)?;
    if cmd == Command::Pause
        && run.idle
        && let Some(mut newest) = sessions_of(c, &task.id)?.pop()
    {
        newest.end_reason = Some("idle".into());
        newest.update(c)?;
    }
    if let Some(body) = run.stop {
        task.active_min = Some(machine::active_min(&new, now));
        task.wall_min = Some(machine::wall_min(&new)?);
        task.outcome = Some(body.outcome.clone());
        for done in &body.completed_parts {
            if let Some(mut part) = TaskPart::get(c, &done.part_id)? {
                part.completed_qty = Some(done.completed_qty);
                part.update(c)?;
            }
        }
    }
    task.update(c)?;
    let payload = json!({ "at": to_iso(run.at.unwrap_or(now)) });
    add_event(c, &task.id, cmd.event(), now, payload)?;
    view(c, task)
}

fn persist(
    c: &Connection,
    task: &mut Task,
    old: &machine::Task,
    new: &machine::Task,
    cmd: Command,
    recovered: bool,
) -> Result<()> {
    let end = |t: &machine::Task| t.sessions.last().and_then(|s| s.end);
    if new.sessions.len() > old.sessions.len() {
        if let Some(span) = new.sessions.last() {
            Session {
                id: new_id(),
                task_id: task.id.clone(),
                start_at: span.start,
                end_at: None,
                end_reason: None,
            }
            .insert(c)?;
        }
    } else if end(new) != end(old)
        && let Some(mut newest) = sessions_of(c, &task.id)?.pop()
    {
        let reason = match cmd {
            Command::Pause => "pause",
            _ if recovered => "recovered",
            _ => "stop",
        };
        newest.end_at = end(new);
        newest.end_reason = Some(reason.into());
        newest.update(c)?;
    }
    task.status = new.status.as_str().into();
    task.stopped_at = new.stopped_at;
    task.started_at = new.sessions.first().map(|s| s.start);
    Ok(())
}

fn create(c: &Connection, data: &TaskCreate, now: DateTime<Utc>) -> Result<(TaskView, bool)> {
    check_refs(c, data.category_id.as_deref(), &data.parts)?;
    if let Some(key) = data.client_key.as_deref()
        && let Some(mut same) = by_client_key(c, key)?
    {
        let predict = retry(c, &mut same, data, now)?;
        return Ok((view(c, same)?, predict));
    }
    let task = Task {
        id: new_id(),
        title: data.title.clone(),
        raw_text: data.raw_text.clone(),
        category_id: data.category_id.clone(),
        estimate_min: data.estimate_min,
        status: unstarted_status(data.estimate_min).as_str().into(),
        outcome: None,
        tentative: data.tentative,
        familiarity: data.familiarity.clone(),
        source: data.source.clone(),
        created_at: now,
        started_at: None,
        stopped_at: None,
        active_min: None,
        wall_min: None,
        client_key: data.client_key.clone(),
    };
    task.insert(c)?;
    replace_parts(c, &task.id, &data.parts)?;
    add_event(c, &task.id, "task_created", now, json!({}))?;
    Ok((view(c, task)?, true))
}

fn retry(c: &Connection, task: &mut Task, data: &TaskCreate, now: DateTime<Utc>) -> Result<bool> {
    let differs = [
        ("category_id", task.category_id != data.category_id),
        ("estimate_min", task.estimate_min != data.estimate_min),
        ("familiarity", task.familiarity != data.familiarity),
        ("raw_text", task.raw_text != data.raw_text),
        ("tentative", task.tentative != data.tentative),
        ("title", task.title != data.title),
    ];
    let mut changed: Vec<&str> = differs.iter().filter(|d| d.1).map(|d| d.0).collect();
    if !same_parts(c, &task.id, &data.parts)? {
        replace_parts(c, &task.id, &data.parts)?;
        changed.push("parts");
    }
    if changed.is_empty() {
        return Ok(false);
    }
    if !is_unstarted(task) {
        return Err(Error::InvalidTransition(
            "it was already saved and started, so it wasn't changed".into(),
        ));
    }
    task.title = data.title.clone();
    task.raw_text = data.raw_text.clone();
    task.category_id = data.category_id.clone();
    task.estimate_min = data.estimate_min;
    task.tentative = data.tentative;
    task.familiarity = data.familiarity.clone();
    task.status = unstarted_status(task.estimate_min).as_str().into();
    task.update(c)?;
    add_event(
        c,
        &task.id,
        "task_updated",
        now,
        json!({ "fields": changed }),
    )?;
    Ok(["estimate_min", "category_id", "parts"]
        .iter()
        .any(|field| changed.contains(field)))
}

fn update(
    c: &Connection,
    task_id: &str,
    data: &TaskPatch,
    now: DateTime<Utc>,
) -> Result<(TaskView, bool)> {
    let mut task = find(c, task_id)?;
    let null = |key: &str| Error::BadInput(format!("{key} cannot be null"));
    let title = match &data.title {
        Some(title) => Some(title.clone().ok_or_else(|| null("title"))?),
        None => None,
    };
    let tentative = match data.tentative {
        Some(tentative) => Some(tentative.ok_or_else(|| null("tentative"))?),
        None => None,
    };
    let estimate = data.estimate_min.flatten();
    let category = data.category_id.clone().flatten();
    let parts = data.parts.as_deref();
    check_refs(c, category.as_deref(), parts.unwrap_or_default())?;
    let unstarted = is_unstarted(&task);
    if (estimate.is_some() || parts.is_some()) && !unstarted {
        return Err(Error::InvalidTransition(
            "estimate and parts can only change before the first start".into(),
        ));
    }
    let reparted = match parts {
        Some(parts) => !same_parts(c, &task.id, parts)?,
        None => false,
    };
    let moved = unstarted
        && (reparted
            || estimate.is_some_and(|e| task.estimate_min != Some(e))
            || data
                .category_id
                .as_ref()
                .is_some_and(|id| *id != task.category_id));
    let sent = [
        ("category_id", data.category_id.is_some()),
        ("estimate_min", estimate.is_some()),
        ("familiarity", data.familiarity.is_some()),
        ("raw_text", data.raw_text.is_some()),
        ("tentative", tentative.is_some()),
        ("title", title.is_some()),
        ("parts", parts.is_some()),
    ];
    let fields: Vec<&str> = sent.iter().filter(|s| s.1).map(|s| s.0).collect();
    if let Some(title) = title {
        task.title = title;
    }
    if let Some(tentative) = tentative {
        task.tentative = tentative;
    }
    if let Some(raw_text) = &data.raw_text {
        task.raw_text = raw_text.clone();
    }
    if let Some(category_id) = &data.category_id {
        task.category_id = category_id.clone();
    }
    if let Some(familiarity) = &data.familiarity {
        task.familiarity = familiarity.clone();
    }
    if estimate.is_some() {
        task.estimate_min = estimate;
    }
    if task.status == Status::Draft.as_str() {
        task.status = unstarted_status(task.estimate_min).as_str().into();
    }
    task.update(c)?;
    if let Some(parts) = parts {
        replace_parts(c, &task.id, parts)?;
    }
    if !fields.is_empty() {
        add_event(
            c,
            &task.id,
            "task_updated",
            now,
            json!({ "fields": fields }),
        )?;
    }
    Ok((view(c, task)?, moved))
}

fn unstarted_status(estimate_min: Option<i64>) -> Status {
    if estimate_min.is_some_and(|e| e != 0) {
        Status::Ready
    } else {
        Status::Draft
    }
}

fn is_unstarted(task: &Task) -> bool {
    matches!(
        Status::parse(&task.status),
        Some(Status::Draft | Status::Ready)
    )
}

fn is_open(task: &Task) -> bool {
    matches!(
        Status::parse(&task.status),
        Some(Status::Running | Status::Paused)
    )
}

fn guarded<T>(what: &str, task_id: &str, f: impl FnOnce() -> Result<T>) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => Some(value),
        Ok(Err(error)) => {
            log::error!("{what} failed for task {task_id}: {error}");
            None
        }
        Err(_) => {
            log::error!("{what} panicked for task {task_id}");
            None
        }
    }
}

fn reveal_on(c: &Connection, task_id: &str) -> Option<RevealOut> {
    guarded("reveal", task_id, || calib::reveal(c, task_id)).flatten()
}

fn shadow(conn: &mut Connection, task_id: &str, now: DateTime<Utc>, show: bool) -> bool {
    guarded("shadow prediction", task_id, || {
        transaction(conn, |tx| {
            calib::record_prediction(tx, &find(tx, task_id)?, now, show)
        })
    })
    .is_some()
}

fn find(c: &Connection, task_id: &str) -> Result<Task> {
    Task::get(c, task_id)?.ok_or_else(|| Error::NotFound(task_id.into()))
}

fn by_client_key(c: &Connection, key: &str) -> Result<Option<Task>> {
    Ok(Task::select(c, "WHERE client_key = ?1", [key])?.pop())
}

fn first_view(c: &Connection, tail: &str) -> Result<Option<TaskView>> {
    Task::select(c, tail, [])?
        .into_iter()
        .next()
        .map(|task| view(c, task))
        .transpose()
}

fn running_view(c: &Connection) -> Result<Option<TaskView>> {
    first_view(c, "WHERE status = 'running' LIMIT 1")
}

fn view(c: &Connection, task: Task) -> Result<TaskView> {
    let parts = parts_of(c, &task.id)?;
    let sessions = sessions_of(c, &task.id)?;
    let open_session_start = sessions
        .iter()
        .rev()
        .find(|s| s.end_at.is_none())
        .map(|s| s.start_at);
    let closed_min = sessions.iter().fold(0.0, |total, s| {
        total
            + s.end_at
                .map_or(0.0, |end| (end - s.start_at).as_seconds_f64())
    }) / 60.0;
    let stop_requested_at = if is_open(&task) {
        pending_stop(c, &task.id)?
    } else {
        None
    };
    Ok(TaskView {
        task,
        parts,
        open_session_start,
        closed_min,
        stop_requested_at,
        reveal: None,
    })
}

fn to_machine(c: &Connection, task: &Task) -> Result<machine::Task> {
    let status = Status::parse(&task.status)
        .ok_or_else(|| Error::Internal(format!("unknown status {}", task.status)))?;
    let sessions = sessions_of(c, &task.id)?
        .into_iter()
        .map(|s| Span {
            start: s.start_at,
            end: s.end_at,
        })
        .collect();
    Ok(machine::Task {
        status,
        estimate_min: task.estimate_min,
        sessions,
        stopped_at: task.stopped_at,
    })
}

fn stored_instant(value: &Value) -> Result<DateTime<Utc>> {
    value
        .as_str()
        .and_then(from_iso)
        .ok_or_else(|| Error::Internal(format!("bad stored time {value}")))
}

fn pending_stop(c: &Connection, task_id: &str) -> Result<Option<DateTime<Utc>>> {
    let kinds = Command::ALL.map(Command::event);
    let newest = Event::select(
        c,
        "WHERE task_id = ?1 AND type IN (?2, ?3, ?4, ?5, ?6, ?7, ?8) \
         ORDER BY rowid DESC LIMIT 1",
        params![
            task_id,
            kinds[0],
            kinds[1],
            kinds[2],
            kinds[3],
            UNDONE,
            STOP_REQUESTED,
            STOP_KEPT
        ],
    )?
    .pop();
    newest
        .filter(|event| event.kind == STOP_REQUESTED)
        .map(|event| stored_instant(&event.payload_json["at"]))
        .transpose()
}

fn setting_text(c: &Connection, key: &str, default: &str) -> Result<String> {
    Ok(match get_setting(c, key)? {
        None => default.into(),
        Some(Value::String(text)) => text,
        Some(other) => other.to_string(),
    })
}

fn gap(c: &Connection) -> Result<Option<Gap>> {
    let Some(stored) = get_setting(c, GAP)? else {
        return Ok(None);
    };
    let from = match &stored["from"] {
        Value::Null => None,
        value => Some(stored_instant(value)?),
    };
    Ok(Some(Gap {
        from,
        to: stored_instant(&stored["to"])?,
    }))
}

fn gap_unanswered(c: &Connection) -> Result<bool> {
    let Some(gap) = gap(c)?.filter(Gap::is_long) else {
        return Ok(false);
    };
    let open = Session::select(
        c,
        "JOIN tasks ON tasks.id = sessions.task_id \
         WHERE tasks.status = 'running' AND sessions.end_at IS NULL LIMIT 1",
        [],
    )?
    .pop();
    Ok(open.is_some_and(|s| s.start_at < gap.to))
}

fn check_slept(c: &Connection, task: &Task, end: DateTime<Utc>) -> Result<()> {
    if task.status != Status::Running.as_str() || !gap_unanswered(c)? {
        return Ok(());
    }
    if gap(c)?.and_then(|g| g.from).is_some_and(|from| end > from) {
        return Err(Error::RecoveryNeeded(
            "answer \"Were you still working?\" first".into(),
        ));
    }
    Ok(())
}

fn beat(c: &Connection, now: DateTime<Utc>, boot: bool) -> Result<()> {
    let last = get_setting(c, LAST_SEEN)?
        .map(|value| stored_instant(&value))
        .transpose()?;
    let slept = last.is_some_and(|last| now - last > TimeDelta::minutes(LONG_GAP_MIN));
    if (boot || slept) && !gap_unanswered(c)? {
        let gap = json!({ "from": last.map(to_iso), "to": to_iso(now) });
        put_setting(c, GAP, &gap)?;
    }
    put_setting(c, LAST_SEEN, &to_iso(now).into())
}

fn check_refs(c: &Connection, category_id: Option<&str>, parts: &[PartIn]) -> Result<()> {
    if let Some(id) = category_id
        && Category::get(c, id)?.is_none()
    {
        return Err(Error::BadInput(format!("unknown category {id}")));
    }
    for part in parts {
        if PartType::get(c, &part.part_type_id)?.is_none() {
            return Err(Error::BadInput(format!(
                "unknown part type {}",
                part.part_type_id
            )));
        }
    }
    Ok(())
}

fn check_parts(c: &Connection, task_id: &str, body: &StopIn) -> Result<()> {
    for done in &body.completed_parts {
        if TaskPart::get(c, &done.part_id)?.is_none_or(|p| p.task_id != task_id) {
            return Err(Error::BadInput(format!(
                "unknown part {} for this task",
                done.part_id
            )));
        }
    }
    Ok(())
}

fn same_parts(c: &Connection, task_id: &str, parts: &[PartIn]) -> Result<bool> {
    let old = parts_of(c, task_id)?;
    Ok(old
        .iter()
        .map(|p| (&p.part_type_id, p.planned_qty))
        .eq(parts.iter().map(|p| (&p.part_type_id, p.planned_qty))))
}

fn replace_parts(c: &Connection, task_id: &str, parts: &[PartIn]) -> Result<()> {
    for old in parts_of(c, task_id)? {
        old.delete(c)?;
    }
    for (order, part) in (0..).zip(parts) {
        TaskPart {
            id: new_id(),
            task_id: task_id.into(),
            part_type_id: part.part_type_id.clone(),
            planned_qty: part.planned_qty,
            completed_qty: None,
            order,
        }
        .insert(c)?;
    }
    Ok(())
}
