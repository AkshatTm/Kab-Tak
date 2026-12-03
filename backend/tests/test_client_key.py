"""T1: an idempotency key on task creation (a retry after a lost reply must not make a twin)."""

import sqlite3
import threading
from collections.abc import Iterator
from pathlib import Path

import pytest
from alembic import command
from alembic.config import Config
from fastapi.testclient import TestClient
from sqlalchemy import Engine
from sqlmodel import Session, select

from app.db.engine import make_engine
from app.db.migrate import MIGRATIONS_DIR, upgrade_with_backup
from app.db.models import Event
from app.main import create_app
from app.settings import Settings
from app.timer.inputs import TaskCreate
from app.timer.machine import InvalidTransition
from app.timer.service import TaskService
from tests.fakeclock import FakeClock


@pytest.fixture
def engine(migrated_url: str) -> Iterator[Engine]:
    e = make_engine(migrated_url)
    yield e
    e.dispose()


@pytest.fixture
def svc(engine: Engine) -> TaskService:
    return TaskService(engine, FakeClock())


def test_same_client_key_returns_the_same_task(svc: TaskService, engine: Engine) -> None:
    a = svc.create_task(TaskCreate(title="t", estimate_min=30, client_key="k1"))
    b = svc.create_task(TaskCreate(title="t", estimate_min=30, client_key="k1"))
    assert a.task.id == b.task.id
    with Session(engine) as s:
        created = [e for e in s.exec(select(Event)).all() if e.type == "task_created"]
    assert len(created) == 1
    assert len(svc.list_tasks(None)) == 1


def test_different_or_missing_client_keys_make_new_tasks(svc: TaskService) -> None:
    ids = {
        svc.create_task(TaskCreate(title="t", client_key="k1")).task.id,
        svc.create_task(TaskCreate(title="t", client_key="k2")).task.id,
        svc.create_task(TaskCreate(title="t")).task.id,
        svc.create_task(TaskCreate(title="t")).task.id,
    }
    assert len(ids) == 4


def test_concurrent_same_client_key_makes_one_task(svc: TaskService) -> None:
    results: list[str] = []
    errors: list[Exception] = []

    def go() -> None:
        try:
            results.append(svc.create_task(TaskCreate(title="t", client_key="race")).task.id)
        except Exception as e:  # noqa: BLE001 - the test reports any failure
            errors.append(e)

    threads = [threading.Thread(target=go) for _ in range(8)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    assert errors == []
    assert len(results) == 8 and len(set(results)) == 1


def test_api_post_twice_with_one_client_key_is_one_task(tmp_path: Path) -> None:
    url = f"sqlite:///{(tmp_path / 'api.db').as_posix()}"
    app = create_app(Settings(token="t0k", db_url=url), FakeClock())
    with TestClient(app, headers={"X-KabTak-Token": "t0k"}) as client:
        body = {"title": "t", "estimate_min": 60, "client_key": "abc"}
        a = client.post("/api/tasks", json=body)
        b = client.post("/api/tasks", json=body)
        assert a.status_code == b.status_code == 201
        assert a.json()["id"] == b.json()["id"]
        assert len(client.get("/api/tasks").json()) == 1
        for bad in ("", "x" * 65):
            r = client.post("/api/tasks", json={"title": "t", "client_key": bad})
            assert r.status_code == 422


def test_migration_keeps_existing_tasks_and_backs_up(tmp_path: Path) -> None:
    db = tmp_path / "data.db"
    url = f"sqlite:///{db.as_posix()}"
    cfg = Config()
    cfg.set_main_option("script_location", str(MIGRATIONS_DIR))
    cfg.set_main_option("sqlalchemy.url", url)
    command.upgrade(cfg, "0001")  # the schema a user has today
    with sqlite3.connect(db) as c:
        c.execute(
            "INSERT INTO tasks (id, title, status, tentative, source, created_at) "
            "VALUES ('t1', 'kept', 'ready', 0, 'chat', '2026-01-01 12:00:00.000000')"
        )
    upgrade_with_backup(url)
    assert (tmp_path / "data.db.bak-0001").exists()
    with sqlite3.connect(db) as c:
        assert c.execute("SELECT title, client_key FROM tasks").fetchall() == [("kept", None)]


def test_retry_keeps_edits_made_before_the_start(svc: TaskService) -> None:
    a = svc.create_task(TaskCreate(title="old", estimate_min=30, client_key="k"))
    b = svc.create_task(TaskCreate(title="new", estimate_min=45, client_key="k"))
    assert (b.task.id, b.task.title, b.task.estimate_min) == (a.task.id, "new", 45)


def test_retry_never_changes_a_started_task(svc: TaskService) -> None:
    card = TaskCreate(title="old", estimate_min=30, client_key="k")
    a = svc.create_task(card)
    svc.start(a.task.id)
    assert svc.create_task(card).task.id == a.task.id  # the same card again: it was saved
    with pytest.raises(InvalidTransition):  # a changed one must not be reported as saved
        svc.create_task(TaskCreate(title="new", estimate_min=45, client_key="k"))
    after = svc.get_task(a.task.id).task
    assert (after.title, after.estimate_min, after.status) == ("old", 30, "running")
