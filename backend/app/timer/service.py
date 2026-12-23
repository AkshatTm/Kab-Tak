"""Task + timer service: loads rows, runs the pure state machine, persists, writes events."""

import logging
import threading
from dataclasses import dataclass, replace
from datetime import UTC, date, datetime, timedelta
from typing import Any

from sqlalchemy import Engine, literal_column
from sqlmodel import Session, col, select

from app.calib.service import CalibrationOut, RevealOut, calibration, record_prediction, reveal
from app.db.models import Category, Event, PartType, Setting, TaskPart
from app.db.models import Session as SessionRow
from app.db.models import Task as TaskRow
from app.db.session import session_scope
from app.timer import machine
from app.timer.clock import Clock
from app.timer.inputs import PartIn, PauseIn, RetroIn, StopIn, TaskCreate, TaskPatch
from app.timer.machine import InvalidTransition, Span, Status
from app.timer.recovery import Suggestion, suggest_stop
from app.timer.studyday import parse_cutoff, study_day

# shortcut: one lock = one process. The sidecar is a single process; use a DB-level guard if the
# backend ever runs with several workers.
_LOCK = threading.Lock()
log = logging.getLogger(__name__)
_EVENT = {
    "start": "task_started",
    "pause": "task_paused",
    "resume": "task_resumed",
    "stop": "task_stopped",
}
_UNDONE = "timer_undone"
_STOP_REQUESTED = "stop_requested"
_STOP_KEPT = "stop_kept"
_STOP_RELEVANT = (*_EVENT.values(), _UNDONE, _STOP_REQUESTED, _STOP_KEPT)
_OPEN = (Status.RUNNING.value, Status.PAUSED.value)
_LAST_SEEN = "last_seen_at"
_GAP = "activity_gap"
LONG_GAP = timedelta(minutes=5)

Gap = tuple[datetime | None, datetime]


class NotFound(Exception):
    pass


class BadInput(ValueError):
    pass


class AlreadyRunning(Exception):
    def __init__(self, task_id: str) -> None:
        super().__init__(f"task {task_id} is already running")
        self.task_id = task_id


class RecoveryNeeded(Exception):
    pass


@dataclass
class TaskView:
    task: TaskRow
    parts: list[TaskPart]
    open_session_start: datetime | None
    closed_min: float  # D5: finished spans; the UI adds the open one
    stop_requested_at: datetime | None = None
    reveal: RevealOut | None = None


def _aware_utc(dt: datetime | None) -> datetime | None:
    if dt is None:
        return None
    if dt.tzinfo is None:
        raise BadInput("`at` must include a timezone")
    return dt.astimezone(UTC)


def _is_long(gap_from: datetime | None, gap_to: datetime) -> bool:
    return gap_from is not None and gap_to - gap_from > LONG_GAP


class TaskService:
    def __init__(self, engine: Engine, clock: Clock) -> None:
        self.engine = engine
        self.clock = clock

    # ---- reads -------------------------------------------------------------------------------
    def get_task(self, task_id: str) -> TaskView:
        with session_scope(self.engine) as s:
            return self._view(s, self._row(s, task_id))

    def running_task(self) -> TaskView | None:
        with session_scope(self.engine) as s:
            row = s.exec(select(TaskRow).where(TaskRow.status == Status.RUNNING.value)).first()
            return self._view(s, row) if row else None

    def current_task(self) -> TaskView | None:
        """The running task, else the one paused most recently."""
        running = self.running_task()
        if running:
            return running
        with session_scope(self.engine) as s:
            row = s.exec(
                select(TaskRow)
                .join(SessionRow, col(SessionRow.task_id) == col(TaskRow.id))
                .where(TaskRow.status == Status.PAUSED.value)
                .order_by(col(SessionRow.end_at).desc())
            ).first()
            return self._view(s, row) if row else None

    def ready_task(self) -> TaskView | None:
        """What a bare "start" means: newest never-started task with a guess; "maybe" ones last."""
        with session_scope(self.engine) as s:
            row = s.exec(
                select(TaskRow)
                .where(TaskRow.status == Status.READY.value)
                .order_by(col(TaskRow.tentative), col(TaskRow.created_at).desc())
            ).first()
            return self._view(s, row) if row else None

    def recovery(self) -> tuple[TaskView, Suggestion, datetime, bool] | None:
        view = self.running_task()
        if view is None or view.open_session_start is None:
            return None
        with session_scope(self.engine) as s:
            gap = self._gap(s)
        if gap is None:
            return None
        gap_from, gap_to = gap
        suggestion = suggest_stop(
            session_start=view.open_session_start,
            gap_from=gap_from,
            gap_to=gap_to,
            stop_requested=view.stop_requested_at,
        )
        return (view, suggestion, gap_to, _is_long(gap_from, gap_to)) if suggestion else None

    def list_tasks(self, day: date | None) -> list[TaskView]:
        # shortcut: filters in Python; fine for one person's history, push into SQL if it gets slow.
        with session_scope(self.engine) as s:
            cutoff = parse_cutoff(self._setting(s, "day_starts_at", "04:00"))
            target = day or study_day(self.clock.now(), self.clock.tz, cutoff)
            rows = s.exec(select(TaskRow).order_by(col(TaskRow.created_at))).all()
            keep = [
                r
                for r in rows
                if study_day(r.started_at or r.created_at, self.clock.tz, cutoff) == target
            ]
            return [self._view(s, r) for r in keep]

    def idle_after_min(self) -> int:
        with session_scope(self.engine) as s:
            return int(self._setting(s, "idle_after_min", "10"))

    def categories(self) -> list[Category]:
        with session_scope(self.engine) as s:
            return list(s.exec(select(Category).order_by(col(Category.name))).all())

    def part_types(self) -> list[PartType]:
        with session_scope(self.engine) as s:
            return list(s.exec(select(PartType).order_by(col(PartType.key))).all())

    def reveal(self, task_id: str) -> RevealOut | None:
        """What may be shown for a task: only a stored row marked as shown (SPEC 1.6)."""
        try:
            with session_scope(self.engine) as s:
                return reveal(s, task_id)
        except Exception:  # the task is saved: a failed reveal must not look like a failed save
            log.exception("reveal failed for task %s", task_id)
            return None

    def calibration(self) -> CalibrationOut:
        with session_scope(self.engine) as s:
            return calibration(s, self.clock.now())

    # ---- writes ------------------------------------------------------------------------------
    def create_task(self, data: TaskCreate) -> TaskView:
        with _LOCK:  # lock: two retries must not both insert
            now = self.clock.now()
            view, predict = self._create(data, now)
            if predict and not self._shadow(view.task.id, now, show=True):
                return view  # an older row would describe the old guess
            return replace(view, reveal=self.reveal(view.task.id))

    def _create(self, data: TaskCreate, now: datetime) -> tuple[TaskView, bool]:
        with session_scope(self.engine) as s:
            self._check_refs(s, data.category_id, data.parts)
            if data.client_key:
                same = s.exec(select(TaskRow).where(TaskRow.client_key == data.client_key)).first()
                if same:
                    changed = self._retry(s, same, data, now)
                    return self._view(s, same), bool(
                        {"estimate_min", "category_id", "parts"} & changed
                    )
            row = TaskRow(
                client_key=data.client_key,
                title=data.title,
                raw_text=data.raw_text,
                category_id=data.category_id,
                estimate_min=data.estimate_min,
                status=(Status.READY if data.estimate_min else Status.DRAFT).value,
                tentative=data.tentative,
                familiarity=data.familiarity,
                source=data.source,
                created_at=now,
            )
            s.add(row)
            s.flush()  # no relationship() links, so insert the parent before children (FK order)
            self._set_parts(s, row.id, data.parts)
            self._event(s, row.id, "task_created", now, {})
            s.flush()
            return self._view(s, row), True

    def log_retro(self, data: RetroIn) -> TaskView:
        with _LOCK, session_scope(self.engine) as s:
            now = self.clock.now()
            self._check_refs(s, data.category_id, data.parts)
            row = None
            if data.client_key:
                row = s.exec(select(TaskRow).where(TaskRow.client_key == data.client_key)).first()
            if row and row.source != "retro":
                raise InvalidTransition("this card was already used for another task")
            fields = data.model_dump(exclude={"parts"})
            if row:
                for key, value in fields.items():
                    setattr(row, key, value)
            else:
                row = TaskRow(
                    **fields,
                    status=Status.STOPPED.value,
                    source="retro",
                    created_at=now,
                    stopped_at=now,
                )
                s.add(row)
            s.flush()
            self._set_parts(s, row.id, data.parts, replace=True)
            self._event(s, row.id, "task_logged", now, {"active_min": data.active_min})
            return self._view(s, row)

    def update_task(self, task_id: str, data: TaskPatch) -> TaskView:
        with _LOCK:  # a concurrent start must not interleave
            now = self.clock.now()
            view, predict = self._update(task_id, data, now)
            if predict:
                self._shadow(task_id, now, show=False)
            return view

    def _update(self, task_id: str, data: TaskPatch, now: datetime) -> tuple[TaskView, bool]:
        with session_scope(self.engine) as s:
            row = self._row(s, task_id)
            sent = data.model_dump(exclude_unset=True, exclude={"parts"})
            for key in ("title", "tentative"):
                if key in sent and sent[key] is None:
                    raise BadInput(f"{key} cannot be null")
            if sent.get("estimate_min") is None:
                sent.pop("estimate_min", None)  # can be set, not cleared
            self._check_refs(s, sent.get("category_id"), data.parts or [])
            if ("estimate_min" in sent or data.parts is not None) and row.status not in (
                Status.DRAFT.value,
                Status.READY.value,
            ):
                # the guess is what calibration compares against (SPEC 1.6): frozen at first start
                raise InvalidTransition("estimate and parts can only change before the first start")
            unstarted = row.status in (Status.DRAFT.value, Status.READY.value)
            reparted = data.parts is not None and not self._same_parts(s, row.id, data.parts)
            moved = unstarted and (
                reparted
                or any(
                    key in sent and sent[key] != getattr(row, key)
                    for key in ("estimate_min", "category_id")
                )
            )
            for key, value in sent.items():
                setattr(row, key, value)
            if row.status == Status.DRAFT.value and row.estimate_min:
                row.status = Status.READY.value
            fields = sorted(sent) + (["parts"] if data.parts is not None else [])
            if data.parts is not None:
                self._set_parts(s, row.id, data.parts, replace=True)
            if fields:
                self._event(s, row.id, "task_updated", now, {"fields": fields})
            s.flush()
            return self._view(s, row), moved

    def start(self, task_id: str) -> TaskView:
        return self._run(task_id, "start", None)

    def resume(self, task_id: str) -> TaskView:
        return self._run(task_id, "resume", None)

    def pause(self, task_id: str, body: PauseIn) -> TaskView:
        return self._run(task_id, "pause", _aware_utc(body.at), idle=body.idle)

    def stop(self, task_id: str, body: StopIn) -> TaskView:
        return self._run(task_id, "stop", _aware_utc(body.at), body)

    def request_stop(self, task_id: str, at: datetime | None) -> TaskView:
        with _LOCK, session_scope(self.engine) as s:
            now = self.clock.now()
            self._catch_up(s, now)
            row = self._row(s, task_id)
            at = _aware_utc(at) or now
            machine.stop(self._to_machine(s, row), now, at)
            self._event(s, row.id, _STOP_REQUESTED, now, {"at": at.isoformat()})
            s.flush()
            return self._view(s, row)

    def keep_going(self, task_id: str, answers_recovery: bool = True) -> TaskView:
        with _LOCK, session_scope(self.engine) as s:
            now = self.clock.now()
            row = self._row(s, task_id)
            if row.status not in _OPEN:
                raise InvalidTransition(f"nothing to keep timing on a {row.status} task")
            if self._pending_stop(s, row.id):
                self._event(s, row.id, _STOP_KEPT, now, {})
            gap = s.get(Setting, _GAP)
            if gap and answers_recovery:
                s.delete(gap)
            s.flush()
            return self._view(s, row)

    def begin_run(self) -> None:
        self.heartbeat(boot=True)

    def heartbeat(self, boot: bool = False) -> None:
        with _LOCK, session_scope(self.engine) as s:
            self._beat(s, self.clock.now(), boot)

    def undo(self) -> TaskView:
        """Reverts the newest timer event, once. Stops cannot be undone."""
        with _LOCK, session_scope(self.engine) as s:
            now = self.clock.now()
            last = s.exec(
                select(Event)
                .where(col(Event.type).in_([*_EVENT.values(), _UNDONE]))
                # shortcut: SQLite insertion order (events are never deleted, and the wall clock
                # can jump); add a sequence column if this moves to Postgres
                .order_by(literal_column("rowid").desc())
            ).first()
            cmd = next((c for c, t in _EVENT.items() if last and t == last.type), None)
            if last is None or last.task_id is None or cmd is None:
                raise InvalidTransition("nothing to undo")
            row = self._row(s, last.task_id)
            new = machine.undo(self._to_machine(s, row), cmd)
            rows = self._sessions(s, row.id)
            if len(new.sessions) < len(rows):
                s.delete(rows[-1])  # the span this start/resume opened; the event log keeps it
            else:
                rows[-1].end_at = None
                rows[-1].end_reason = None
            row.status = new.status.value
            row.started_at = new.sessions[0].start if new.sessions else None
            self._event(s, row.id, _UNDONE, now, {"undid": cmd})
            s.flush()
            return self._view(s, row)

    # ---- internals ---------------------------------------------------------------------------
    def _catch_up(self, s: Session, now: datetime) -> None:
        if s.get(Setting, _LAST_SEEN):
            self._beat(s, now)

    def _beat(self, s: Session, now: datetime, boot: bool = False) -> None:
        seen = s.get(Setting, _LAST_SEEN)
        last = datetime.fromisoformat(seen.value_json) if seen else None
        slept = last is not None and now - last > LONG_GAP
        if (boot or slept) and not self._gap_unanswered(s):
            gap_from = last.isoformat() if last else None
            self._put(s, _GAP, {"from": gap_from, "to": now.isoformat()})
        self._put(s, _LAST_SEEN, now.isoformat())

    def _shadow(self, task_id: str, now: datetime, show: bool) -> bool:
        try:
            with session_scope(self.engine) as s:
                record_prediction(s, self._row(s, task_id), now, show)
        except Exception:
            log.exception("shadow prediction failed for task %s", task_id)
            return False
        return True

    def _retry(self, s: Session, row: TaskRow, data: TaskCreate, now: datetime) -> set[str]:
        """Same card sent again: keep what the user changed since. A started task is frozen."""
        sent = data.model_dump(exclude={"parts", "client_key", "source"})
        changed = sorted(k for k, v in sent.items() if getattr(row, k) != v)
        if not self._same_parts(s, row.id, data.parts):
            self._set_parts(s, row.id, data.parts, replace=True)
            changed.append("parts")
        if not changed:
            return set()
        if row.status not in (Status.DRAFT.value, Status.READY.value):
            # answering 201 here would tell the user their change was saved
            raise InvalidTransition("it was already saved and started, so it wasn't changed")
        for key, value in sent.items():
            setattr(row, key, value)
        row.status = (Status.READY if row.estimate_min else Status.DRAFT).value
        self._event(s, row.id, "task_updated", now, {"fields": changed})
        return set(changed)

    def _run(
        self,
        task_id: str,
        cmd: str,
        at: datetime | None,
        stop_body: StopIn | None = None,
        idle: bool = False,
    ) -> TaskView:
        with _LOCK:  # lock covers check + write + commit (D6)
            now = self.clock.now()  # sampled under the lock so queued commands keep their order
            with session_scope(self.engine) as s:
                self._catch_up(s, now)
            return self._apply(task_id, cmd, at, stop_body, now, idle)

    def _apply(
        self,
        task_id: str,
        cmd: str,
        at: datetime | None,
        stop_body: StopIn | None,
        now: datetime,
        idle: bool,
    ) -> TaskView:
        with session_scope(self.engine) as s:
            row = self._row(s, task_id)
            old = self._to_machine(s, row)
            recovered = bool(stop_body and stop_body.recovered)
            if cmd in ("pause", "stop") and not recovered:
                self._check_slept(s, row, at or now)
            if cmd in ("start", "resume"):
                other = s.exec(
                    select(TaskRow).where(
                        TaskRow.status == Status.RUNNING.value, TaskRow.id != task_id
                    )
                ).first()
                if other:
                    raise AlreadyRunning(other.id)
            if stop_body:
                self._check_parts(s, task_id, stop_body)
            new = (
                machine.start(old, now)
                if cmd == "start"
                else machine.resume(old, now)
                if cmd == "resume"
                else machine.pause(old, now, at)
                if cmd == "pause"
                else machine.stop(old, now, at)
            )
            self._persist(s, row, old, new, cmd, recovered)
            if cmd == "pause" and idle:
                self._sessions(s, row.id)[-1].end_reason = "idle"
            if cmd == "stop":
                row.active_min = machine.active_min(new, now)
                row.wall_min = machine.wall_min(new)
                assert stop_body is not None
                row.outcome = stop_body.outcome
                for cp in stop_body.completed_parts:
                    part = s.get(TaskPart, cp.part_id)
                    assert part is not None  # checked above
                    part.completed_qty = cp.completed_qty
            self._event(s, row.id, _EVENT[cmd], now, {"at": (at or now).isoformat()})
            s.flush()
            return self._view(s, row)

    @staticmethod
    def _row(s: Session, task_id: str) -> TaskRow:
        row = s.get(TaskRow, task_id)
        if row is None:
            raise NotFound(task_id)
        return row

    @staticmethod
    def _setting(s: Session, key: str, default: str) -> str:
        row = s.get(Setting, key)
        return str(row.value_json) if row else default

    @staticmethod
    def _put(s: Session, key: str, value: Any) -> None:
        row = s.get(Setting, key)
        if row:
            row.value_json = value
        else:
            s.add(Setting(key=key, value_json=value))

    @staticmethod
    def _gap(s: Session) -> Gap | None:
        row = s.get(Setting, _GAP)
        if row is None:
            return None
        start, end = row.value_json["from"], row.value_json["to"]
        return (datetime.fromisoformat(start) if start else None, datetime.fromisoformat(end))

    def _gap_unanswered(self, s: Session) -> bool:
        gap = self._gap(s)
        if gap is None or not _is_long(*gap):
            return False
        open_start = s.exec(
            select(SessionRow.start_at)
            .join(TaskRow, col(TaskRow.id) == col(SessionRow.task_id))
            .where(TaskRow.status == Status.RUNNING.value, col(SessionRow.end_at).is_(None))
        ).first()
        return open_start is not None and open_start < gap[1]

    def _check_slept(self, s: Session, row: TaskRow, end: datetime) -> None:
        if row.status != Status.RUNNING.value or not self._gap_unanswered(s):
            return
        gap = self._gap(s)
        assert gap is not None and gap[0] is not None
        if end > gap[0]:
            raise RecoveryNeeded('answer "Were you still working?" first')

    @staticmethod
    def _pending_stop(s: Session, task_id: str) -> datetime | None:
        newest = s.exec(
            select(Event)
            .where(Event.task_id == task_id, col(Event.type).in_(_STOP_RELEVANT))
            .order_by(literal_column("rowid").desc())
        ).first()
        if newest is None or newest.type != _STOP_REQUESTED:
            return None
        return datetime.fromisoformat(newest.payload_json["at"])

    @staticmethod
    def _sessions(s: Session, task_id: str) -> list[SessionRow]:
        return list(
            s.exec(
                select(SessionRow)
                .where(SessionRow.task_id == task_id)
                .order_by(col(SessionRow.start_at))
            ).all()
        )

    def _to_machine(self, s: Session, row: TaskRow) -> machine.Task:
        spans = tuple(Span(r.start_at, r.end_at) for r in self._sessions(s, row.id))
        return machine.Task(Status(row.status), row.estimate_min, spans, row.stopped_at)

    def _persist(
        self,
        s: Session,
        row: TaskRow,
        old: machine.Task,
        new: machine.Task,
        cmd: str,
        recovered: bool,
    ) -> None:
        rows = self._sessions(s, row.id)
        if len(new.sessions) > len(old.sessions):
            s.add(SessionRow(task_id=row.id, start_at=new.sessions[-1].start))
        elif rows and new.sessions[-1].end != old.sessions[-1].end:
            rows[-1].end_at = new.sessions[-1].end
            stopped = "recovered" if recovered else "stop"
            rows[-1].end_reason = "pause" if cmd == "pause" else stopped
        row.status = new.status.value
        row.stopped_at = new.stopped_at
        row.started_at = new.sessions[0].start if new.sessions else None

    @staticmethod
    def _check_refs(s: Session, category_id: str | None, parts: list[PartIn]) -> None:
        if category_id is not None and s.get(Category, category_id) is None:
            raise BadInput(f"unknown category {category_id}")
        for p in parts:
            if s.get(PartType, p.part_type_id) is None:
                raise BadInput(f"unknown part type {p.part_type_id}")

    @staticmethod
    def _check_parts(s: Session, task_id: str, body: StopIn) -> None:
        for cp in body.completed_parts:
            part = s.get(TaskPart, cp.part_id)
            if part is None or part.task_id != task_id:
                raise BadInput(f"unknown part {cp.part_id} for this task")

    @staticmethod
    def _same_parts(s: Session, task_id: str, parts: list[PartIn]) -> bool:
        old = s.exec(
            select(TaskPart).where(TaskPart.task_id == task_id).order_by(col(TaskPart.order))
        ).all()
        return [(p.part_type_id, p.planned_qty) for p in old] == [
            (p.part_type_id, p.planned_qty) for p in parts
        ]

    @staticmethod
    def _set_parts(s: Session, task_id: str, parts: list[PartIn], replace: bool = False) -> None:
        if replace:
            for old in s.exec(select(TaskPart).where(TaskPart.task_id == task_id)).all():
                s.delete(old)
        for i, p in enumerate(parts):
            s.add(
                TaskPart(
                    task_id=task_id, part_type_id=p.part_type_id, planned_qty=p.planned_qty, order=i
                )
            )

    @staticmethod
    def _event(
        s: Session, task_id: str, type_: str, now: datetime, payload: dict[str, Any]
    ) -> None:
        s.add(Event(task_id=task_id, type=type_, payload_json=payload, created_at=now))

    def _view(self, s: Session, row: TaskRow) -> TaskView:
        s.flush()
        parts = list(
            s.exec(
                select(TaskPart).where(TaskPart.task_id == row.id).order_by(col(TaskPart.order))
            ).all()
        )
        spans = self._sessions(s, row.id)
        open_start = next((r.start_at for r in reversed(spans) if r.end_at is None), None)
        closed = sum((r.end_at - r.start_at).total_seconds() for r in spans if r.end_at) / 60
        pending = self._pending_stop(s, row.id) if row.status in _OPEN else None
        return TaskView(row, parts, open_start, closed, pending)
