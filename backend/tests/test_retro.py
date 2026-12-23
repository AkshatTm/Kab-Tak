from collections.abc import Iterator
from datetime import UTC, datetime
from typing import Any

import pytest
from fastapi.testclient import TestClient
from sqlalchemy import Engine
from sqlmodel import select

from app.calib.service import samples
from app.chat.schema import ParseResult
from app.chat.service import ChatService
from app.db.engine import make_engine
from app.db.models import Category, Prediction, Session, Setting, Task, TaskPart
from app.db.session import session_scope
from app.main import create_app
from app.settings import Settings
from tests.test_chat_service import FakeCompleter

AUTH = {"X-KabTak-Token": "t"}


@pytest.fixture
def engine(migrated_url: str) -> Iterator[Engine]:
    eng = make_engine(migrated_url)
    yield eng
    eng.dispose()


@pytest.fixture
def client(migrated_url: str) -> Iterator[TestClient]:
    with TestClient(create_app(Settings(token="t", db_url=migrated_url))) as c:
        yield c


def parse(engine: Engine, text: str, **task: Any) -> Any:
    result = ParseResult.model_validate({"intent": "retro_log", "task": {"title": "CN", **task}})
    return ChatService(engine, FakeCompleter(result)).parse(text)


def test_a_retro_message_gives_a_retro_card(engine: Engine) -> None:
    got = parse(engine, "I did CN unit 1 for about 40 min", actual_min=40)
    assert got.cards == []
    [card] = got.retro_cards
    assert (card.title, card.active_min, card.estimate_min) == ("CN", 40, None)


@pytest.mark.parametrize(
    ("text", "task", "expected"),
    [
        ("I did CN unit 1", {"actual_min": 40}, (None, None)),
        ("did CN for 40 min", {"actual_min": 40, "estimate_min": 40}, (40, None)),
        ("thought 30 min, took 45 min", {"actual_min": 45, "estimate_min": 30}, (45, 30)),
        ("watched the 40 min video", {"actual_min": 40}, (None, None)),
    ],
)
def test_retro_durations_must_be_written(
    engine: Engine, text: str, task: dict[str, Any], expected: tuple[int | None, int | None]
) -> None:
    [card] = parse(engine, text, **task).retro_cards
    assert (card.active_min, card.estimate_min) == expected


def test_a_retro_intent_without_a_task_is_unknown(engine: Engine) -> None:
    result = ParseResult(intent="retro_log")
    got = ChatService(engine, FakeCompleter(result)).parse("did stuff")
    assert got.intent == "unknown" and got.retro_cards == []


def test_retro_is_stored_without_sessions_or_prediction(client: TestClient, engine: Engine) -> None:
    with session_scope(engine) as s:
        dsa = s.exec(select(Category).where(Category.name == "DSA")).one().id
    part = client.get("/api/part-types", headers=AUTH).json()[0]["id"]
    body = {
        "title": "CN unit 1",
        "category_id": dsa,
        "estimate_min": 30,
        "active_min": 45,
        "parts": [{"part_type_id": part, "planned_qty": 2}],
        "client_key": "k1",
    }
    first = client.post("/api/tasks/retro", json=body, headers=AUTH)
    assert first.status_code == 201
    got = first.json()
    assert (got["source"], got["status"], got["outcome"]) == ("retro", "stopped", "done")
    assert (got["active_min"], got["started_at"]) == (45, None)
    again = client.post("/api/tasks/retro", json={**body, "active_min": 50}, headers=AUTH).json()
    assert (again["id"], again["active_min"]) == (got["id"], 50)
    with session_scope(engine) as s:
        assert len(s.exec(select(Task)).all()) == 1
        assert len(s.exec(select(TaskPart)).all()) == 1
        assert s.exec(select(Session)).all() == []
        assert s.exec(select(Prediction)).all() == []
        [sample] = samples(s, datetime.now(UTC))
        assert (sample.retro, sample.actual_min, sample.estimate_min) == (True, 50, 30)
    assert [t["id"] for t in client.get("/api/tasks", headers=AUTH).json()] == [got["id"]]


@pytest.mark.parametrize("bad", [{}, {"active_min": 0}, {"active_min": 30, "category_id": "nope"}])
def test_bad_retro_logs_are_refused(client: TestClient, bad: dict[str, Any]) -> None:
    res = client.post("/api/tasks/retro", json={"title": "x", **bad}, headers=AUTH)
    assert res.status_code == 422


def test_idle_setting_has_a_default_and_can_be_stored(client: TestClient, engine: Engine) -> None:
    assert client.get("/api/settings", headers=AUTH).json() == {"idle_after_min": 10}
    with session_scope(engine) as s:
        s.add(Setting(key="idle_after_min", value_json=3))
    assert client.get("/api/settings", headers=AUTH).json() == {"idle_after_min": 3}


def test_an_idle_pause_is_recorded_as_idle(client: TestClient, engine: Engine) -> None:
    task = client.post("/api/tasks", json={"title": "x", "estimate_min": 5}, headers=AUTH).json()
    started = client.post(f"/api/tasks/{task['id']}/start", headers=AUTH).json()
    res = client.post(
        f"/api/tasks/{task['id']}/pause",
        json={"at": started["open_session_start"], "idle": True},
        headers=AUTH,
    )
    assert res.json()["status"] == "paused"
    with session_scope(engine) as s:
        assert s.exec(select(Session)).one().end_reason == "idle"
