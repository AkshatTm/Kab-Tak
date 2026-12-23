from collections.abc import Iterator
from datetime import datetime, timedelta
from typing import Any, cast

import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient
from sqlalchemy import Engine
from sqlmodel import Session

from app.db.engine import make_engine
from app.db.models import Setting
from app.main import create_app
from app.settings import Settings
from tests.fakeclock import FakeClock
from tests.test_shadow import rows

H = {"X-KabTak-Token": "t0k"}


@pytest.fixture
def clock() -> FakeClock:
    return FakeClock()


@pytest.fixture
def client(migrated_url: str, clock: FakeClock) -> Iterator[TestClient]:
    put(migrated_url, "installed_at", clock.now().isoformat())
    app = create_app(Settings(token="t0k", db_url=migrated_url), clock)
    with TestClient(app, headers=H) as c:
        yield c


def put(url: str, key: str, value: Any) -> None:
    engine = make_engine(url)
    with Session(engine) as s:
        row = s.get(Setting, key) or Setting(key=key, value_json=value)
        row.value_json = value
        s.add(row)
        s.commit()
    engine.dispose()


def ids(client: TestClient) -> dict[str, str]:
    return {c["name"]: c["id"] for c in client.get("/api/categories").json()}


def finish(
    client: TestClient,
    clock: FakeClock,
    category_id: str,
    title: str,
    minutes: int = 20,
    parts: list[dict[str, Any]] | None = None,
) -> str:
    body = {"title": title, "estimate_min": 10, "category_id": category_id, "parts": parts or []}
    tid = str(client.post("/api/tasks", json=body).json()["id"])
    client.post(f"/api/tasks/{tid}/start")
    service = cast(FastAPI, client.app).state.get_service()
    for _ in range(minutes):
        clock.advance(1)
        service.heartbeat()
    r = client.post(f"/api/tasks/{tid}/stop", json={"outcome": "done"})
    assert r.status_code == 200, r.text
    return tid


def calibration(client: TestClient) -> dict[str, Any]:
    r = client.get("/api/calibration")
    assert r.status_code == 200, r.text
    body: dict[str, Any] = r.json()
    return body


def by_name(body: dict[str, Any], name: str) -> dict[str, Any]:
    found: dict[str, Any] = next(c for c in body["categories"] if c["name"] == name)
    return found


def test_a_new_install_lists_every_category_at_zero(client: TestClient, clock: FakeClock) -> None:
    body = calibration(client)
    assert body["min_done"] == 5
    assert datetime.fromisoformat(body["observing_until"]) == clock.now() + timedelta(days=7)
    assert [c["name"] for c in body["categories"]] == sorted(ids(client))
    assert {
        (c["done_count"], c["mode"], c["multiplier"], len(c["recent"])) for c in body["categories"]
    } == {(0, "observation", None, 0)}


def test_counts_and_the_five_newest_tasks(client: TestClient, clock: FakeClock) -> None:
    dsa = ids(client)["DSA"]
    done = [finish(client, clock, dsa, f"t{i}") for i in range(6)]
    got = by_name(calibration(client), "DSA")
    assert got["done_count"] == 6
    assert [r["title"] for r in got["recent"]] == ["t5", "t4", "t3", "t2", "t1"]
    assert got["recent"][0] == {
        "task_id": done[-1],
        "title": "t5",
        "estimate_min": 10,
        "active_min": 20,
    }
    assert (got["mode"], got["multiplier"]) == ("observation", None)


def test_the_multiplier_appears_only_in_prediction_mode(
    client: TestClient, clock: FakeClock
) -> None:
    dsa = ids(client)["DSA"]
    for i in range(5):
        finish(client, clock, dsa, f"t{i}")
    clock.advance(8 * 24 * 60)
    body = calibration(client)
    got = by_name(body, "DSA")
    assert got["mode"] == "prediction"
    assert got["multiplier"] == pytest.approx(2)
    assert by_name(body, "Admin")["multiplier"] is None


def test_thresholds_come_from_settings(
    client: TestClient, clock: FakeClock, migrated_url: str
) -> None:
    put(migrated_url, "observation_min_done", 1)
    put(migrated_url, "observation_days", 0)
    finish(client, clock, ids(client)["DSA"], "one")
    body = calibration(client)
    assert (body["min_done"], by_name(body, "DSA")["mode"]) == (1, "prediction")


def test_it_needs_the_token(client: TestClient) -> None:
    assert TestClient(client.app).get("/api/calibration").status_code == 401


@pytest.fixture
def migrated_engine(migrated_url: str) -> Iterator[Engine]:
    e = make_engine(migrated_url)
    yield e
    e.dispose()


def ready(client: TestClient, clock: FakeClock, url: str, done: int = 5) -> str:
    put(url, "installed_at", (clock.now() - timedelta(days=30)).isoformat())
    dsa = ids(client)["DSA"]
    for n in range(done):
        finish(client, clock, dsa, f"old {n}")
    return dsa


def create(client: TestClient, **extra: object) -> dict[str, Any]:
    body = {"title": "new", "estimate_min": 10, **extra}
    r = client.post("/api/tasks", json=body)
    assert r.status_code == 201, r.text
    return dict(r.json())


def test_reveals_after_the_guess_in_prediction_mode(
    client: TestClient, clock: FakeClock, migrated_url: str, migrated_engine: Engine
) -> None:
    dsa = ready(client, clock, migrated_url)
    reveal = create(client, category_id=dsa)["reveal"]
    assert reveal["low_min"] <= reveal["point_min"] <= reveal["high_min"]
    assert round(reveal["point_min"]) == 20
    assert reveal["done_count"] == 5
    assert reveal["category"] == "DSA"
    assert [t["title"] for t in reveal["recent"]] == [f"old {n}" for n in (4, 3, 2, 1, 0)]
    assert [r.shown for r in rows(migrated_engine)].count(True) == 1
    assert rows(migrated_engine)[-1].model_version == "levelA-v2"
    assert reveal["model_level"] == "A"


def test_stays_hidden_in_observation(
    client: TestClient, clock: FakeClock, migrated_url: str, migrated_engine: Engine
) -> None:
    dsa = ready(client, clock, migrated_url, done=4)
    assert create(client, category_id=dsa)["reveal"] is None
    assert not any(r.shown for r in rows(migrated_engine))


def test_no_reveal_without_a_guess_or_a_category(
    client: TestClient, clock: FakeClock, migrated_url: str
) -> None:
    dsa = ready(client, clock, migrated_url)
    assert create(client, category_id=dsa, estimate_min=None)["reveal"] is None
    assert create(client)["reveal"] is None


def test_a_retry_returns_the_same_reveal(
    client: TestClient, clock: FakeClock, migrated_url: str
) -> None:
    dsa = ready(client, clock, migrated_url)
    first = create(client, category_id=dsa, client_key="k1")["reveal"]
    assert create(client, category_id=dsa, client_key="k1")["reveal"] == first


def test_reading_a_task_never_carries_a_prediction(
    client: TestClient, clock: FakeClock, migrated_url: str
) -> None:
    dsa = ready(client, clock, migrated_url)
    tid = create(client, category_id=dsa)["id"]
    assert client.get(f"/api/tasks/{tid}").json().get("reveal") is None


def test_a_reveal_that_fails_still_saves_the_task(
    client: TestClient, clock: FakeClock, migrated_url: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    dsa = ready(client, clock, migrated_url)

    def broken(*_: object) -> None:
        raise ValueError("bad stored row")

    monkeypatch.setattr("app.timer.service.reveal", broken)
    assert create(client, category_id=dsa)["reveal"] is None


def test_an_edit_is_predicted_but_never_marked_shown(
    client: TestClient, clock: FakeClock, migrated_url: str, migrated_engine: Engine
) -> None:
    dsa = ready(client, clock, migrated_url)
    tid = create(client, category_id=dsa)["id"]
    clock.advance(1)
    client.patch(f"/api/tasks/{tid}", json={"estimate_min": 30})
    assert rows(migrated_engine)[-1].shown is False


def test_a_retry_never_reveals_numbers_for_the_old_guess(
    client: TestClient, clock: FakeClock, migrated_url: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    dsa = ready(client, clock, migrated_url)
    assert create(client, category_id=dsa, client_key="k")["reveal"] is not None

    def broken(*_: object, **__: object) -> None:
        raise ValueError("no new row")

    monkeypatch.setattr("app.timer.service.record_prediction", broken)
    assert create(client, category_id=dsa, client_key="k", estimate_min=30)["reveal"] is None


def part_ids(client: TestClient) -> dict[str, str]:
    return {p["key"]: p["id"] for p in client.get("/api/part-types").json()}


def lines(client: TestClient, clock: FakeClock, second: str | None = None) -> None:
    dsa, types = ids(client)["DSA"], part_ids(client)
    for i, qty in enumerate([1, 2, 3, 1, 2, 3]):
        parts = [{"part_type_id": types["practice_problem"], "planned_qty": qty}]
        if second:
            parts.append({"part_type_id": types[second], "planned_qty": 1 + i % 2 * 3})
        finish(client, clock, dsa, f"line {i}", minutes=5 + 5 * qty, parts=parts)


def test_rates_stay_hidden_in_observation(client: TestClient, clock: FakeClock) -> None:
    lines(client, clock)
    assert {c["rates"] is None for c in calibration(client)["categories"]} == {True}


def test_rates_appear_in_prediction_mode(client: TestClient, clock: FakeClock) -> None:
    lines(client, clock)
    clock.advance(8 * 24 * 60)
    body = calibration(client)
    rates = by_name(body, "DSA")["rates"]
    assert rates["setup_min"] == pytest.approx(5)
    assert rates["parts"] == [
        {"label": "Practice problem", "unit": "problems", "min_per_unit": pytest.approx(5)}
    ]
    assert by_name(body, "Admin")["rates"] is None


def test_a_zero_rate_is_left_out(client: TestClient, clock: FakeClock) -> None:
    lines(client, clock, second="notes")
    clock.advance(8 * 24 * 60)
    rates = by_name(calibration(client), "DSA")["rates"]
    assert [p["label"] for p in rates["parts"]] == ["Practice problem"]
