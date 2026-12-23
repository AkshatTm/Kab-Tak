import logging
from collections.abc import Iterator
from datetime import UTC, datetime, timedelta
from typing import Any

import pytest
from fastapi.testclient import TestClient
from sqlalchemy import Engine
from sqlmodel import Session, col, select

import app.calib.service as calib
from app.calib.level_a import Forecast, forecast
from app.db.engine import make_engine
from app.db.models import Category, Prediction, Setting, Task
from app.main import create_app
from app.settings import Settings
from app.timer.inputs import StopIn, TaskCreate, TaskPatch
from app.timer.service import TaskService
from tests.fakeclock import FakeClock

NOW = datetime(2026, 3, 1, 12, 0, tzinfo=UTC)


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


def category(engine: Engine, name: str = "DSA") -> str:
    with Session(engine) as s:
        return s.exec(select(Category).where(Category.name == name)).one().id


def rows(engine: Engine) -> list[Prediction]:
    with Session(engine) as s:
        return list(s.exec(select(Prediction).order_by(col(Prediction.created_at))).all())


def put(engine: Engine, key: str, value: Any) -> None:
    with Session(engine) as s:
        row = s.get(Setting, key) or Setting(key=key, value_json=value)
        row.value_json = value
        s.add(row)
        s.commit()


def finished(
    svc: TaskService,
    clock: FakeClock,
    category_id: str | None,
    minutes: float = 20,
    outcome: str = "done",
    estimate: int | None = 10,
    source: str = "manual",
) -> str:
    data = TaskCreate(
        title="t", estimate_min=estimate or 10, category_id=category_id, source=source
    )
    tid = svc.create_task(data).task.id
    svc.start(tid)
    clock.advance(minutes)
    svc.stop(tid, StopIn.model_validate({"outcome": outcome}))
    if estimate is None:
        with Session(svc.engine) as s:
            row = s.get(Task, tid)
            assert row is not None
            row.estimate_min = None
            s.add(row)
            s.commit()
    return tid


@pytest.mark.parametrize(
    ("age", "done", "expected"),
    [
        (timedelta(days=7) - timedelta(seconds=1), 5, "observation"),
        (timedelta(days=7), 5, "prediction"),
        (timedelta(days=30), 4, "observation"),
    ],
)
def test_mode_needs_both_enough_days_and_enough_tasks(
    age: timedelta, done: int, expected: str
) -> None:
    assert calib.mode(done, NOW - age, NOW, days=7, min_done=5) == expected


def test_mode_without_an_install_date_is_observation() -> None:
    assert calib.mode(99, None, NOW, days=7, min_done=5) == "observation"


def test_settings_override_the_defaults(engine: Engine) -> None:
    put(engine, "observation_min_done", 2)
    with Session(engine) as s:
        assert calib.setting(s, "observation_min_done", 5) == 2
        assert calib.setting(s, "observation_days", 7) == 7


def test_only_finished_guessed_work_trains(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    dsa = category(engine)
    finished(svc, clock, dsa, 20)
    finished(svc, clock, dsa, 30, source="retro")
    finished(svc, clock, dsa, 40, outcome="stuck")
    finished(svc, clock, dsa, 50, outcome="partly")
    finished(svc, clock, dsa, 0)
    finished(svc, clock, dsa, 60, estimate=None)
    svc.start(svc.create_task(TaskCreate(title="open", estimate_min=10)).task.id)
    now = clock.advance(24 * 60)
    with Session(engine) as s:
        got = sorted(calib.samples(s, now), key=lambda x: x.actual_min)
    assert [(x.actual_min, x.retro, x.category_id) for x in got] == [
        (20, False, dsa),
        (30, True, dsa),
    ]
    assert got[1].age_days == pytest.approx((24 * 60 + 150) / (24 * 60))


def test_a_new_task_gets_a_hidden_prediction(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    dsa = category(engine)
    finished(svc, clock, dsa, 20)
    before = len(rows(engine))
    now = clock.advance(1)
    tid = svc.create_task(TaskCreate(title="n", estimate_min=30, category_id=dsa)).task.id
    (row,) = rows(engine)[before:]
    with Session(engine) as s:
        want = forecast(30, dsa, calib.samples(s, now))
    assert (row.task_id, row.model_level, row.model_version) == (tid, "A", "levelA-v2")
    assert row.shown is False
    assert row.created_at == now
    assert Forecast(row.point_min, row.low_min, row.high_min) == want


def test_settings_reach_the_formula(svc: TaskService, engine: Engine, clock: FakeClock) -> None:
    dsa, admin = category(engine), category(engine, "Admin")
    finished(svc, clock, dsa, 20)
    finished(svc, clock, admin, 10)
    put(engine, "shrinkage_k", 0)
    before = len(rows(engine))
    svc.create_task(TaskCreate(title="n", estimate_min=30, category_id=dsa))
    assert rows(engine)[before].point_min == pytest.approx(60)


def test_a_guess_added_later_gets_the_first_prediction(svc: TaskService, engine: Engine) -> None:
    tid = svc.create_task(TaskCreate(title="t")).task.id
    assert rows(engine) == []
    svc.update_task(tid, TaskPatch(estimate_min=30))
    assert [r.point_min for r in rows(engine)] == [pytest.approx(45)]


def test_only_a_changed_guess_or_category_predicts_again(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    tid = svc.create_task(TaskCreate(title="t", estimate_min=30)).task.id
    for patch, total in [
        (TaskPatch(title="new name"), 1),
        (TaskPatch(estimate_min=30), 1),
        (TaskPatch(estimate_min=40), 2),
        (TaskPatch(category_id=category(engine)), 3),
    ]:
        clock.advance(1)
        svc.update_task(tid, patch)
        assert len(rows(engine)) == total, patch


def test_a_category_change_after_the_start_predicts_nothing(
    svc: TaskService, engine: Engine
) -> None:
    tid = svc.create_task(TaskCreate(title="t", estimate_min=30)).task.id
    svc.start(tid)
    svc.update_task(tid, TaskPatch(category_id=category(engine)))
    assert len(rows(engine)) == 1


def test_a_retried_save_predicts_again_only_when_changed(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    card = TaskCreate(title="t", estimate_min=30, client_key="k")
    svc.create_task(card)
    clock.advance(1)
    svc.create_task(card)
    assert len(rows(engine)) == 1
    svc.create_task(card.model_copy(update={"title": "renamed"}))
    assert len(rows(engine)) == 1
    svc.create_task(card.model_copy(update={"estimate_min": 50}))
    assert len(rows(engine)) == 2


def test_a_retro_log_is_not_predicted(svc: TaskService, engine: Engine) -> None:
    svc.create_task(TaskCreate(title="t", estimate_min=30, source="retro"))
    assert rows(engine) == []


def test_only_a_task_past_the_threshold_is_shown(
    svc: TaskService, engine: Engine, clock: FakeClock
) -> None:
    put(engine, "installed_at", (clock.now() - timedelta(days=30)).isoformat())
    dsa = category(engine)
    for _ in range(6):
        finished(svc, clock, dsa)
    assert [r.shown for r in rows(engine)] == [False] * 5 + [True]


def broken(*_: Any, **__: Any) -> Forecast:
    raise ZeroDivisionError("forecast broke")


def unstorable(*_: Any, **__: Any) -> Forecast:
    return Forecast(float("nan"), float("nan"), float("nan"))


@pytest.mark.parametrize("fake", [broken, unstorable])
def test_a_failed_prediction_never_blocks_a_save(
    svc: TaskService,
    engine: Engine,
    monkeypatch: pytest.MonkeyPatch,
    caplog: pytest.LogCaptureFixture,
    fake: Any,
) -> None:
    monkeypatch.setattr(calib, "forecast", fake)
    with caplog.at_level(logging.ERROR):
        tid = svc.create_task(TaskCreate(title="kept", estimate_min=30)).task.id
        svc.update_task(tid, TaskPatch(estimate_min=40))
    saved = TaskService(engine, svc.clock).get_task(tid).task
    assert (saved.title, saved.estimate_min, saved.status) == ("kept", 40, "ready")
    assert rows(engine) == []
    assert caplog.text.count("shadow prediction failed") == 2


def test_a_failed_prediction_is_not_an_http_error(
    migrated_url: str, engine: Engine, clock: FakeClock, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(calib, "forecast", broken)
    app = create_app(Settings(token="t0k", db_url=migrated_url), clock)
    with TestClient(app, headers={"X-KabTak-Token": "t0k"}) as client:
        r = client.post("/api/tasks", json={"title": "kept", "estimate_min": 30})
        assert r.status_code == 201, r.text
        assert client.get(f"/api/tasks/{r.json()['id']}").json()["title"] == "kept"
    assert rows(engine) == []


def test_the_task_reply_never_carries_a_prediction(migrated_url: str, clock: FakeClock) -> None:
    app = create_app(Settings(token="t0k", db_url=migrated_url), clock)
    with TestClient(app, headers={"X-KabTak-Token": "t0k"}) as client:
        body = client.post("/api/tasks", json={"title": "t", "estimate_min": 30}).json()
    assert not {"prediction", "predictions", "point_min"} & set(body)
