import asyncio
import logging
from collections.abc import Iterator
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any, cast

import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient
from sqlalchemy import Engine
from sqlmodel import Session, col, select

import app.main
from app.db.engine import make_engine
from app.db.models import Event, Setting
from app.db.models import Session as SessionRow
from app.main import create_app
from app.settings import Settings
from app.timer.inputs import PauseIn, StopIn, TaskCreate
from app.timer.machine import InvalidAt, InvalidTransition
from app.timer.recovery import Suggestion, suggest_stop
from app.timer.service import BadInput, RecoveryNeeded, TaskService, TaskView
from tests.fakeclock import FakeClock

H = {"X-KabTak-Token": "t0k"}
T0 = datetime(2026, 1, 1, 12, 0, tzinfo=UTC)


def at(minutes: float) -> datetime:
    return T0 + timedelta(minutes=minutes)


@pytest.mark.parametrize(
    ("start", "gap_from", "gap_to", "requested", "expected"),
    [
        (0, 10, 500, None, Suggestion(at(10), "last_seen")),
        (0, 10, 500, 5, Suggestion(at(5), "stop_requested")),
        (0, 10, 500, 10, Suggestion(at(10), "stop_requested")),
        (0, 10, 500, 20, Suggestion(at(10), "last_seen")),
        (0, None, 500, 5, Suggestion(at(5), "stop_requested")),
        (0, None, 500, None, Suggestion(at(0), "started")),
        (20, 10, 500, None, Suggestion(at(20), "started")),
        (10, 10, 500, None, Suggestion(at(10), "started")),
        (0, 900, 500, None, Suggestion(at(0), "started")),
        (500, 10, 500, None, None),
        (600, 10, 500, 5, None),
    ],
)
def test_suggest_stop(
    start: int,
    gap_from: int | None,
    gap_to: int,
    requested: int | None,
    expected: Suggestion | None,
) -> None:
    got = suggest_stop(
        session_start=at(start),
        gap_from=None if gap_from is None else at(gap_from),
        gap_to=at(gap_to),
        stop_requested=None if requested is None else at(requested),
    )
    assert got == expected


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


def running(svc: TaskService, title: str = "t") -> str:
    tid = svc.create_task(TaskCreate(title=title, estimate_min=40)).task.id
    svc.start(tid)
    return tid


def pending(svc: TaskService, tid: str) -> datetime | None:
    return svc.get_task(tid).stop_requested_at


def events(engine: Engine, type_: str) -> list[Event]:
    with Session(engine) as s:
        return list(s.exec(select(Event).where(col(Event.type) == type_)).all())


def test_request_stop_is_remembered_and_changes_nothing(svc: TaskService, clock: FakeClock) -> None:
    tid = running(svc)
    asked = clock.advance(5)
    view = svc.request_stop(tid, None)
    assert (view.task.status, view.stop_requested_at) == ("running", asked)
    assert view.open_session_start == T0


@pytest.mark.parametrize("clearer", ["stop", "pause", "resume", "undo", "keep_going"])
def test_later_actions_clear_a_pending_stop(
    svc: TaskService, clock: FakeClock, clearer: str
) -> None:
    tid = running(svc)
    clock.advance(5)
    if clearer == "resume":
        svc.pause(tid, PauseIn())
    svc.request_stop(tid, None)
    clock.advance(1)
    if clearer == "stop":
        svc.stop(tid, StopIn(outcome="done"))
    elif clearer == "pause":
        svc.pause(tid, PauseIn())
    elif clearer == "resume":
        svc.resume(tid)
    elif clearer == "undo":
        svc.undo()
    else:
        svc.keep_going(tid)
    assert pending(svc, tid) is None


def test_second_request_wins_and_survives_a_restart(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    tid = running(svc)
    clock.advance(5)
    svc.request_stop(tid, None)
    newest = clock.advance(5)
    svc.request_stop(tid, None)
    clock.advance(60)
    assert pending(TaskService(engine, clock), tid) == newest


def test_request_stop_on_a_paused_task(svc: TaskService, clock: FakeClock) -> None:
    tid = running(svc)
    clock.advance(5)
    svc.pause(tid, PauseIn())
    asked = clock.advance(1)
    assert svc.request_stop(tid, None).stop_requested_at == asked


def test_undo_after_a_request_undoes_the_same_timer_event(
    svc: TaskService, clock: FakeClock
) -> None:
    tid = running(svc)
    clock.advance(5)
    svc.request_stop(tid, None)
    assert svc.undo().task.status == "ready"


def test_request_stop_validates_like_stop(svc: TaskService, clock: FakeClock) -> None:
    ready = svc.create_task(TaskCreate(title="r", estimate_min=10)).task.id
    with pytest.raises(InvalidTransition):
        svc.request_stop(ready, None)
    tid = running(svc)
    with pytest.raises(InvalidAt):
        svc.request_stop(tid, clock.now() + timedelta(minutes=1))
    with pytest.raises(BadInput):
        svc.request_stop(tid, datetime(2026, 1, 1, 12, 0))
    assert pending(svc, tid) is None
    clock.advance(1)
    svc.stop(tid, StopIn(outcome="done"))
    with pytest.raises(InvalidTransition):
        svc.request_stop(tid, None)


def test_keep_going_twice_writes_one_event(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    tid = running(svc)
    clock.advance(5)
    svc.request_stop(tid, None)
    svc.keep_going(tid)
    svc.keep_going(tid)
    assert len(events(engine, "stop_kept")) == 1


def test_keep_going_needs_a_running_or_paused_task(svc: TaskService) -> None:
    ready = svc.create_task(TaskCreate(title="r", estimate_min=10)).task.id
    with pytest.raises(InvalidTransition):
        svc.keep_going(ready)


def recovered(svc: TaskService) -> tuple[TaskView, Suggestion, datetime, bool]:
    found = svc.recovery()
    assert found is not None
    return found


def beat(svc: TaskService, clock: FakeClock, minutes: int) -> datetime:
    for _ in range(minutes):
        clock.advance(1)
        svc.heartbeat()
    return clock.now()


def test_restart_suggests_the_last_heartbeat(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    svc.begin_run()
    tid = running(svc)
    last = beat(svc, clock, 10)
    clock.advance(480)
    later = TaskService(engine, clock)
    later.begin_run()
    view, suggestion, gap_end, long = recovered(later)
    assert (view.task.id, suggestion) == (tid, Suggestion(last, "last_seen"))
    assert (gap_end, long) == (clock.now(), True)


def test_sleep_keeps_the_beat_before_the_sleep(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    svc.begin_run()
    running(svc)
    last = beat(svc, clock, 3)
    clock.advance(480)
    svc.heartbeat()
    woke = clock.now()
    beat(svc, clock, 2)
    assert recovered(svc)[1:] == (Suggestion(last, "last_seen"), woke, True)
    later = TaskService(engine, clock)
    later.begin_run()
    assert recovered(later)[1:] == (Suggestion(last, "last_seen"), woke, True)


def test_normal_beats_leave_no_gap(svc: TaskService, clock: FakeClock) -> None:
    svc.begin_run()
    running(svc)
    beat(svc, clock, 30)
    assert svc.recovery() is None


def test_short_restart_is_not_long(svc: TaskService, engine: Engine, clock: FakeClock) -> None:
    svc.begin_run()
    running(svc)
    beat(svc, clock, 3)
    clock.advance(2)
    later = TaskService(engine, clock)
    later.begin_run()
    assert recovered(later)[3] is False


def test_first_boot_with_a_running_task_suggests_its_start(
    svc: TaskService, clock: FakeClock
) -> None:
    running(svc)
    clock.advance(90)
    svc.begin_run()
    assert recovered(svc)[1:] == (Suggestion(T0, "started"), clock.now(), False)


def test_an_answered_gap_is_replaced_by_the_next(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    svc.begin_run()
    tid = running(svc)
    beat(svc, clock, 3)
    clock.advance(480)
    svc.heartbeat()
    svc.keep_going(tid)
    svc.pause(tid, PauseIn())
    svc.resume(tid)
    last = beat(svc, clock, 3)
    clock.advance(480)
    svc.heartbeat()
    assert recovered(svc)[1] == Suggestion(last, "last_seen")


def test_keep_going_dismisses_the_gap(svc: TaskService, engine: Engine, clock: FakeClock) -> None:
    svc.begin_run()
    tid = running(svc)
    clock.advance(480)
    svc.heartbeat()
    svc.keep_going(tid)
    assert svc.recovery() is None
    assert events(engine, "stop_kept") == []


def test_no_recovery_for_later_or_paused_tasks(svc: TaskService, clock: FakeClock) -> None:
    svc.begin_run()
    clock.advance(480)
    svc.heartbeat()
    clock.advance(1)
    tid = running(svc)
    assert svc.recovery() is None
    seen = clock.now()
    clock.advance(480)
    svc.heartbeat()
    svc.pause(tid, PauseIn(at=seen))
    assert svc.recovery() is None


@pytest.mark.parametrize(("flag", "reason"), [(True, "recovered"), (False, "stop")])
def test_recovered_stop_marks_the_session(
    svc: TaskService, engine: Engine, clock: FakeClock, flag: bool, reason: str
) -> None:
    tid = running(svc)
    clock.advance(30)
    svc.stop(tid, StopIn(outcome="done", at=at(10), recovered=flag))
    with Session(engine) as s:
        assert s.exec(select(SessionRow)).one().end_reason == reason
    assert svc.get_task(tid).task.active_min == 10


@pytest.fixture
def api(migrated_url: str, clock: FakeClock) -> Iterator[TestClient]:
    app_ = create_app(Settings(token="t0k", db_url=migrated_url), clock)
    with TestClient(app_, headers=H) as c:
        yield c


def test_recovery_routes(api: TestClient, clock: FakeClock) -> None:
    assert api.get("/api/tasks/recovery").json() is None
    tid = api.post("/api/tasks", json={"title": "Graphs", "estimate_min": 40}).json()["id"]
    api.post(f"/api/tasks/{tid}/start")
    clock.advance(5)
    asked: dict[str, Any] = api.post(f"/api/tasks/{tid}/request-stop", json={}).json()
    assert datetime.fromisoformat(asked["stop_requested_at"]) == clock.now()
    assert api.post(f"/api/tasks/{tid}/keep-going").json()["stop_requested_at"] is None
    future = (clock.now() + timedelta(minutes=5)).isoformat()
    assert api.post(f"/api/tasks/{tid}/request-stop", json={"at": future}).status_code == 422
    assert api.post("/api/tasks/nope/request-stop").status_code == 404


def test_recovery_route_after_a_restart(migrated_url: str, clock: FakeClock) -> None:
    settings = Settings(token="t0k", db_url=migrated_url)
    with TestClient(create_app(settings, clock), headers=H) as first:
        tid = first.post("/api/tasks", json={"title": "G", "estimate_min": 40}).json()["id"]
        first.post(f"/api/tasks/{tid}/start")
        clock.advance(2)
    shut_down = clock.now()
    clock.advance(600)
    with TestClient(create_app(settings, clock), headers=H) as second:
        body = second.get("/api/tasks/recovery").json()
    assert (body["task"]["id"], body["reason"], body["long_gap"]) == (tid, "last_seen", True)
    assert datetime.fromisoformat(body["suggested_at"]) == shut_down
    assert datetime.fromisoformat(body["gap_end"]) == clock.now()


def test_heartbeat_loop_survives_a_failing_beat(
    monkeypatch: pytest.MonkeyPatch, caplog: pytest.LogCaptureFixture
) -> None:
    calls: list[int] = []

    def flaky() -> None:
        calls.append(1)
        if len(calls) == 1:
            raise OSError("database is locked")

    monkeypatch.setattr(app.main, "HEARTBEAT_S", 0.01)

    async def run() -> None:
        loop = asyncio.create_task(app.main.beat_forever(flaky))
        while len(calls) < 3:
            await asyncio.sleep(0.01)
        loop.cancel()

    with caplog.at_level(logging.WARNING):
        asyncio.run(asyncio.wait_for(run(), timeout=10))
    assert "heartbeat failed" in caplog.text


def test_shutdown_writes_a_last_heartbeat(
    migrated_url: str, tmp_path: Path, clock: FakeClock
) -> None:
    with TestClient(create_app(Settings(token="t0k", db_url=migrated_url), clock)):
        clock.advance(7)
    engine = make_engine(migrated_url)
    with Session(engine) as s:
        row = s.get(Setting, "last_seen_at")
    engine.dispose()
    assert row and datetime.fromisoformat(row.value_json) == clock.now()


@pytest.mark.parametrize("command", ["start", "resume"])
def test_a_timer_begun_before_the_first_beat_after_waking_is_not_forgotten(
    svc: TaskService, clock: FakeClock, command: str
) -> None:
    tid = svc.create_task(TaskCreate(title="t", estimate_min=40)).task.id
    if command == "resume":
        svc.start(tid)
        svc.pause(tid, PauseIn())
    svc.heartbeat()
    clock.advance(480)
    getattr(svc, command)(tid)
    clock.advance(0.5)
    svc.heartbeat()
    assert svc.recovery() is None


def test_done_before_the_first_beat_after_waking_still_asks_about_the_sleep(
    svc: TaskService, clock: FakeClock
) -> None:
    svc.heartbeat()
    tid = running(svc)
    seen = clock.advance(4)
    svc.heartbeat()
    clock.advance(480)
    svc.request_stop(tid, None)
    found = svc.recovery()
    assert found is not None
    assert found[1] == Suggestion(seen, "last_seen")


def slept(svc: TaskService, clock: FakeClock) -> tuple[str, datetime]:
    svc.heartbeat()
    tid = running(svc)
    seen = clock.advance(4)
    svc.heartbeat()
    clock.advance(480)
    return tid, seen


@pytest.mark.parametrize("action", ["pause", "stop"])
def test_a_sleep_cannot_be_counted_as_work_unasked(
    svc: TaskService, clock: FakeClock, action: str
) -> None:
    tid, _ = slept(svc, clock)
    with pytest.raises(RecoveryNeeded):
        if action == "pause":
            svc.pause(tid, PauseIn())
        else:
            svc.stop(tid, StopIn(outcome="done"))
    assert svc.get_task(tid).task.status == "running"
    assert svc.recovery() is not None


def test_the_recovered_stop_is_allowed(svc: TaskService, clock: FakeClock) -> None:
    tid, seen = slept(svc, clock)
    view = svc.stop(tid, StopIn(outcome="done", at=seen, recovered=True))
    assert view.task.active_min == 4


def test_still_working_counts_the_whole_time(svc: TaskService, clock: FakeClock) -> None:
    tid, _ = slept(svc, clock)
    with pytest.raises(RecoveryNeeded):
        svc.stop(tid, StopIn(outcome="done"))
    svc.keep_going(tid)
    assert svc.stop(tid, StopIn(outcome="done")).task.active_min == 484


def test_pausing_at_the_last_heartbeat_is_allowed(svc: TaskService, clock: FakeClock) -> None:
    tid, seen = slept(svc, clock)
    assert svc.pause(tid, PauseIn(at=seen)).closed_min == 4


def test_a_short_restart_does_not_block_pause(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    svc.heartbeat()
    tid = running(svc)
    clock.advance(2)
    again = TaskService(engine, clock)
    again.begin_run()
    clock.advance(1)
    assert again.pause(tid, PauseIn()).task.status == "paused"


def test_a_refused_pause_over_http_names_the_question(api: TestClient, clock: FakeClock) -> None:
    tid = api.post("/api/tasks", json={"title": "t", "estimate_min": 40}).json()["id"]
    api.post(f"/api/tasks/{tid}/start")
    clock.advance(480)
    r = api.post(f"/api/tasks/{tid}/pause", json={})
    assert r.status_code == 422
    assert "Were you still working?" in r.json()["detail"]
    said = api.post("/api/chat", json={"text": "break"})
    assert said.status_code == 422
    assert "Were you still working?" in said.json()["detail"]


def test_withdrawing_a_stop_request_does_not_answer_the_question(
    svc: TaskService, clock: FakeClock
) -> None:
    tid, _ = slept(svc, clock)
    svc.request_stop(tid, None)
    assert svc.keep_going(tid, answers_recovery=False).stop_requested_at is None
    assert svc.recovery() is not None
    with pytest.raises(RecoveryNeeded):
        svc.stop(tid, StopIn(outcome="done"))


def test_keep_going_over_http_can_leave_the_question(api: TestClient, clock: FakeClock) -> None:
    tid = api.post("/api/tasks", json={"title": "t", "estimate_min": 40}).json()["id"]
    api.post(f"/api/tasks/{tid}/start")
    clock.advance(480)
    cast(FastAPI, api.app).state.get_service().heartbeat()
    api.post(f"/api/tasks/{tid}/keep-going", json={"answers_recovery": False})
    assert api.get("/api/tasks/recovery").json() is not None
    api.post(f"/api/tasks/{tid}/keep-going", json={"answers_recovery": True})
    assert api.get("/api/tasks/recovery").json() is None
