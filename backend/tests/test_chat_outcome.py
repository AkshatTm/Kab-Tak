"""T5: "Partly" free text -> completed quantities per part (nothing is saved here)."""

from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
from fastapi.testclient import TestClient

from app.llm.chain import LlmChain
from app.llm.fake import FakeLlm
from app.main import create_app
from app.settings import Settings
from tests.fakeclock import FakeClock


class Scripted:
    def __init__(self) -> None:
        self.result: dict[str, Any] | None = {"parts": [{"index": 1, "completed_qty": 1}]}
        self.messages: list[dict[str, str]] = []

    def complete_json(self, messages: list[dict[str, str]], schema: type[Any]) -> Any:
        self.messages = messages
        return None if self.result is None else schema.model_validate(self.result)


@pytest.fixture
def llm() -> Scripted:
    return Scripted()


def make(tmp_path: Path, llm: Any, **settings: Any) -> TestClient:
    url = f"sqlite:///{(tmp_path / 'o.db').as_posix()}"
    app = create_app(Settings(token="t0k", db_url=url, **settings), FakeClock(), llm)
    return TestClient(app, headers={"X-KabTak-Token": "t0k"})


@pytest.fixture
def client(tmp_path: Path, llm: Scripted) -> Iterator[TestClient]:
    with make(tmp_path, llm) as c:
        yield c


def task(client: TestClient, parts: int = 2) -> dict[str, Any]:
    types = {p["key"]: p["id"] for p in client.get("/api/part-types").json()}
    wanted = [("handwrite_code", 2), ("implement_code", 2)][:parts]
    body = {
        "title": "t",
        "estimate_min": 30,
        "parts": [{"part_type_id": types[k], "planned_qty": q} for k, q in wanted],
    }
    out: dict[str, Any] = client.post("/api/tasks", json=body).json()
    return out


def ask(client: TestClient, task_id: str, text: str = "only implemented one") -> Any:
    return client.post("/api/chat/outcome", json={"task_id": task_id, "text": text})


def test_quantities_map_to_part_ids_and_nothing_is_saved(client: TestClient, llm: Scripted) -> None:
    t = task(client)
    body = ask(client, t["id"]).json()
    assert body["parsed"] is True
    assert body["parts"] == [{"part_id": t["parts"][1]["id"], "completed_qty": 1}]
    after = client.get(f"/api/tasks/{t['id']}").json()
    assert after["parts"][1]["completed_qty"] is None and after["status"] == "ready"
    system, user = llm.messages
    assert "0. handwrite_code, planned 2 problems" in system["content"]
    assert "1. implement_code, planned 2 problems" in system["content"]
    assert user == {"role": "user", "content": "only implemented one"}


def test_unknown_and_repeated_indices_are_dropped(client: TestClient, llm: Scripted) -> None:
    t = task(client)
    llm.result = {
        "parts": [
            {"index": 7, "completed_qty": 1},
            {"index": -1, "completed_qty": 1},
            {"index": 0, "completed_qty": 2},
            {"index": 0, "completed_qty": 1},
        ]
    }
    assert ask(client, t["id"]).json()["parts"] == [
        {"part_id": t["parts"][0]["id"], "completed_qty": 2}
    ]


@pytest.mark.parametrize("bad", [-1, 1e9, float("inf")])
def test_impossible_quantities_are_rejected_by_the_schema(bad: float) -> None:
    from app.chat.schema import OutcomeParse

    with pytest.raises(ValueError):
        OutcomeParse.model_validate({"parts": [{"index": 0, "completed_qty": bad}]})


def test_llm_failure_is_not_an_error(client: TestClient, llm: Scripted) -> None:
    llm.result = None
    r = ask(client, task(client)["id"])
    assert r.status_code == 200
    assert (r.json()["parsed"], r.json()["parts"]) == (False, [])


def test_no_parts_and_unknown_task(client: TestClient) -> None:
    assert ask(client, task(client, parts=0)["id"]).status_code == 422
    assert ask(client, "nope").status_code == 404
    assert TestClient(client.app).post("/api/chat/outcome", json={}).status_code == 401


def test_the_prompt_never_asks_for_a_duration_estimate(client: TestClient, llm: Scripted) -> None:
    ask(client, task(client)["id"])
    prompt = llm.messages[0]["content"].lower()
    assert "estimate" not in prompt and "predict" not in prompt


def test_fake_llm_only_behind_the_flag(tmp_path: Path) -> None:
    with make(tmp_path, None, llm_fake=True) as c:
        assert isinstance(c.app.state.get_chat().completer, FakeLlm)  # type: ignore[attr-defined]
        body = c.post("/api/chat", json={"text": "Graph problems, 40 min"}).json()
        [card] = body["cards"]
        assert (card["title"], card["estimate_min"]) == ("Graph problems", 40)
        t = c.post("/api/tasks", json=card).json()
        assert ask(c, t["id"]).json()["parts"][0]["completed_qty"] == 1
    with make(tmp_path, None) as c:
        assert isinstance(c.app.state.get_chat().completer, LlmChain)  # type: ignore[attr-defined]
