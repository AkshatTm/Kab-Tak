"""T4: timer commands typed in chat run server side, with zero LLM calls (SPEC 1.6 #4)."""

from collections.abc import Iterator
from datetime import datetime
from pathlib import Path
from typing import Any

import pytest
from fastapi.testclient import TestClient

from app.main import create_app
from app.settings import Settings
from tests.fakeclock import FakeClock


class Forbidden:
    """A completer that must never be reached."""

    def __init__(self) -> None:
        self.calls = 0

    def complete_json(self, messages: list[dict[str, str]], schema: type[Any]) -> Any:
        self.calls += 1
        raise AssertionError("a command word reached the LLM")


@pytest.fixture
def clock() -> FakeClock:
    return FakeClock()


@pytest.fixture
def llm() -> Forbidden:
    return Forbidden()


@pytest.fixture
def client(tmp_path: Path, clock: FakeClock, llm: Forbidden) -> Iterator[TestClient]:
    url = f"sqlite:///{(tmp_path / 'cmd.db').as_posix()}"
    app = create_app(Settings(token="t0k", db_url=url), clock, llm)
    with TestClient(app, headers={"X-KabTak-Token": "t0k"}) as c:
        yield c


def say(client: TestClient, text: str) -> dict[str, Any]:
    r = client.post("/api/chat", json={"text": text})
    assert r.status_code == 200, r.text
    body: dict[str, Any] = r.json()
    assert (body["intent"], body["cards"]) == ("command", [])
    return body


def new(client: TestClient, clock: FakeClock, title: str, est: int | None = 30) -> str:
    clock.advance(1)
    r = client.post("/api/tasks", json={"title": title, "estimate_min": est})
    return str(r.json()["id"])


def status(client: TestClient, tid: str) -> str:
    return str(client.get(f"/api/tasks/{tid}").json()["status"])


@pytest.mark.parametrize(
    "word", ["start", "shuru", "break", "back", "done", "stuck", "partly", "undo", "today"]
)
def test_no_command_calls_the_llm(
    client: TestClient, clock: FakeClock, llm: Forbidden, word: str
) -> None:
    assert say(client, word)["reply"]  # with no target
    new(client, clock, "t")
    say(client, "start")
    assert say(client, word)["reply"]  # with a target
    assert llm.calls == 0


def test_start_takes_the_newest_ready_task(client: TestClient, clock: FakeClock) -> None:
    older, newer = new(client, clock, "older"), new(client, clock, "newer")
    new(client, clock, "draft", est=None)
    body = say(client, "Start!")
    assert (body["command"], body["reply"], body["task"]["id"]) == (
        "start",
        "Started: newer",
        newer,
    )
    assert (status(client, newer), status(client, older)) == ("running", "ready")


def test_start_with_nothing_ready(client: TestClient, clock: FakeClock) -> None:
    new(client, clock, "draft", est=None)
    body = say(client, "start")
    assert body["task"] is None and body["needs"] is None
    assert "No task is ready" in body["reply"]


def test_start_while_another_runs_asks_and_changes_nothing(
    client: TestClient, clock: FakeClock
) -> None:
    first = new(client, clock, "first")
    say(client, "start")
    second = new(client, clock, "second")
    clock.advance(3)
    body = say(client, "start")
    assert body["needs"] == "resolve_running"
    assert (body["task"]["id"], body["running_task"]["id"]) == (second, first)
    assert datetime.fromisoformat(body["stop_at"]) == clock.now()
    assert (status(client, first), status(client, second)) == ("running", "ready")
    # "Stop it first" uses the normal stop, with the moment "start" was typed
    clock.advance(2)
    stopped = client.post(
        f"/api/tasks/{first}/stop", json={"outcome": "done", "at": body["stop_at"]}
    ).json()
    assert stopped["active_min"] == 4  # not the 2 spent choosing D / P / S


def test_pause_and_resume(client: TestClient, clock: FakeClock) -> None:
    assert say(client, "break")["reply"] == "Nothing is running."
    assert say(client, "back")["reply"] == "Nothing is paused."
    tid = new(client, clock, "Graphs")
    say(client, "start")
    assert say(client, "back")["reply"] == "Already running: Graphs"
    assert say(client, "break")["reply"] == "Paused: Graphs"
    assert say(client, "break")["reply"] == "Already paused: Graphs"
    assert status(client, tid) == "paused"
    body = say(client, "back")
    assert (body["reply"], body["task"]["status"]) == ("Resumed: Graphs", "running")


def test_back_resumes_the_most_recently_paused_and_names_it(
    client: TestClient, clock: FakeClock
) -> None:
    ids = {}
    for title in ("first", "second", "third"):
        ids[title] = new(client, clock, title)
    for title in ("third", "first", "second"):  # paused in this order
        client.post(f"/api/tasks/{ids[title]}/start")
        clock.advance(1)
        client.post(f"/api/tasks/{ids[title]}/pause")
    body = say(client, "back")
    assert body["reply"] == "Resumed: second"
    assert [status(client, ids[t]) for t in ids] == ["paused", "running", "paused"]


@pytest.mark.parametrize(
    ("word", "preset"),
    [("done", None), ("ho gaya", None), ("stuck", "stuck"), ("partly", "partly")],
)
@pytest.mark.parametrize("paused", [False, True])
def test_stopping_words_ask_for_the_outcome_and_change_nothing(
    client: TestClient, clock: FakeClock, word: str, preset: str | None, paused: bool
) -> None:
    tid = new(client, clock, "t")
    say(client, "start")
    if paused:
        say(client, "break")
    clock.advance(5)
    body = say(client, word)
    assert (body["needs"], body["preset"], body["task"]["id"]) == ("outcome", preset, tid)
    assert datetime.fromisoformat(body["stop_at"]) == clock.now()
    assert datetime.fromisoformat(body["task"]["stop_requested_at"]) == clock.now()
    assert status(client, tid) == ("paused" if paused else "running")


def test_undo_and_today(client: TestClient, clock: FakeClock) -> None:
    assert say(client, "undo")["reply"] == "Nothing to undo."
    tid = new(client, clock, "Graphs")
    say(client, "start")
    assert say(client, "undo")["reply"] == "Undone: Graphs"
    assert status(client, tid) == "ready"
    assert say(client, "undo")["reply"] == "Nothing to undo."
    body = say(client, "today")
    assert (body["command"], body["task"]) == ("today", None)
