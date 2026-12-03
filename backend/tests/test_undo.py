"""T3: undo, the current task, closed minutes."""

from collections.abc import Iterator
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest
from fastapi.testclient import TestClient
from hypothesis import given, settings
from hypothesis import strategies as st
from sqlalchemy import Engine
from sqlmodel import Session, select

from app.db.engine import make_engine
from app.db.models import Event
from app.db.models import Session as SessionRow
from app.main import create_app
from app.settings import Settings
from app.timer.inputs import PauseIn, StopIn, TaskCreate
from app.timer.machine import (
    InvalidTransition,
    Status,
    Task,
    TimerError,
    pause,
    resume,
    start,
    undo,
)
from app.timer.service import TaskService
from tests.fakeclock import FakeClock

T0 = datetime(2026, 1, 1, tzinfo=UTC)
CMDS = {"start": start, "pause": pause, "resume": resume}


@settings(max_examples=200, deadline=None)
@given(st.lists(st.sampled_from(list(CMDS)), max_size=12))
def test_undo_restores_the_state_before_the_command(commands: list[str]) -> None:
    task, now = Task(Status.READY, 30, ()), T0
    for cmd in commands:
        now += timedelta(minutes=1)
        try:
            after = CMDS[cmd](task, now)
        except TimerError:
            continue
        assert undo(after, cmd) == task
        task = after


@pytest.mark.parametrize("status", [Status.DRAFT, Status.READY, Status.STOPPED])
@pytest.mark.parametrize("cmd", ["start", "pause", "resume", "stop"])
def test_nothing_to_undo_in_other_states(status: Status, cmd: str) -> None:
    with pytest.raises(InvalidTransition):
        undo(Task(status, 30, ()), cmd)


@pytest.fixture
def clock() -> FakeClock:
    return FakeClock()


@pytest.fixture
def engine(migrated_url: str) -> Iterator[Engine]:
    e = make_engine(migrated_url)
    yield e
    e.dispose()


@pytest.fixture
def svc(engine: Engine, clock: FakeClock) -> TaskService:
    return TaskService(engine, clock)


def mk(svc: TaskService, title: str = "t") -> str:
    return svc.create_task(TaskCreate(title=title, estimate_min=60)).task.id


def spans(engine: Engine, tid: str) -> list[SessionRow]:
    with Session(engine) as s:
        return list(s.exec(select(SessionRow).where(SessionRow.task_id == tid)).all())


def test_undo_start(svc: TaskService, engine: Engine) -> None:
    tid = mk(svc)
    svc.start(tid)
    v = svc.undo()
    assert (v.task.id, v.task.status, v.task.started_at) == (tid, "ready", None)
    assert spans(engine, tid) == []
    with Session(engine) as s:
        assert "timer_undone" in [e.type for e in s.exec(select(Event)).all()]


def test_undo_pause_counts_no_gap_and_survives_a_restart(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    tid = mk(svc)
    svc.start(tid)
    clock.advance(10)
    svc.pause(tid, PauseIn())
    clock.advance(5)
    assert svc.undo().task.status == "running"
    clock.advance(5)
    fresh = TaskService(engine, clock)
    assert fresh.stop(tid, StopIn(outcome="done")).task.active_min == 20


def test_undo_resume(svc: TaskService, engine: Engine, clock: FakeClock) -> None:
    tid = mk(svc)
    svc.start(tid)
    clock.advance(10)
    svc.pause(tid, PauseIn())
    clock.advance(5)
    svc.resume(tid)
    v = svc.undo()
    assert (v.task.status, v.closed_min, v.open_session_start) == ("paused", 10, None)
    assert len(spans(engine, tid)) == 1


def test_only_one_level_and_never_an_older_task(svc: TaskService) -> None:
    a, b = mk(svc, "a"), mk(svc, "b")
    svc.start(a)
    svc.pause(a, PauseIn())
    svc.start(b)
    assert svc.undo().task.id == b
    with pytest.raises(InvalidTransition):
        svc.undo()  # must not reach back and restart a
    assert svc.get_task(a).task.status == "paused"


def test_a_stop_cannot_be_undone(svc: TaskService) -> None:
    tid = mk(svc)
    with pytest.raises(InvalidTransition):
        svc.undo()
    svc.start(tid)
    svc.stop(tid, StopIn(outcome="done"))
    with pytest.raises(InvalidTransition):
        svc.undo()


def test_current_task_and_closed_minutes(svc: TaskService, clock: FakeClock) -> None:
    assert svc.current_task() is None
    a, b, c = mk(svc, "a"), mk(svc, "b"), mk(svc, "c")
    for tid in (b, c, a):  # paused in this order: a is the latest
        svc.start(tid)
        clock.advance(1)
        svc.pause(tid, PauseIn())
    current = svc.current_task()
    assert current is not None and current.task.id == a
    svc.resume(b)
    clock.advance(2)
    svc.pause(b, PauseIn())
    svc.resume(b)
    clock.advance(7)
    current = svc.current_task()
    assert current is not None
    assert (current.task.id, current.closed_min) == (b, 3)
    assert current.open_session_start is not None


def test_ready_task_is_the_newest_with_a_guess(svc: TaskService, clock: FakeClock) -> None:
    assert svc.ready_task() is None
    mk(svc, "older")
    clock.advance(1)
    newer = mk(svc, "newer")
    clock.advance(1)
    svc.create_task(TaskCreate(title="draft"))
    ready = svc.ready_task()
    assert ready is not None and ready.task.id == newer


def test_api_current(tmp_path: Path) -> None:
    url = f"sqlite:///{(tmp_path / 'api.db').as_posix()}"
    app = create_app(Settings(token="t0k", db_url=url), FakeClock())
    with TestClient(app, headers={"X-KabTak-Token": "t0k"}) as client:
        assert client.get("/api/tasks/current").json() is None
        tid = client.post("/api/tasks", json={"title": "t", "estimate_min": 5}).json()["id"]
        client.post(f"/api/tasks/{tid}/start")
        assert client.get("/api/tasks/current").json()["status"] == "running"
        client.post(f"/api/tasks/{tid}/pause")
        body = client.get("/api/tasks/current").json()
        assert (body["id"], body["status"], body["closed_min"]) == (tid, "paused", 0)


def test_a_bare_start_prefers_a_firm_task_over_a_newer_maybe(
    svc: TaskService, clock: FakeClock
) -> None:
    firm = mk(svc, "firm")
    clock.advance(1)
    maybe = svc.create_task(TaskCreate(title="maybe", estimate_min=20, tentative=True)).task.id
    ready = svc.ready_task()
    assert ready is not None and ready.task.id == firm
    svc.start(firm)
    ready = svc.ready_task()
    assert ready is not None and ready.task.id == maybe  # still reachable when it is all there is
