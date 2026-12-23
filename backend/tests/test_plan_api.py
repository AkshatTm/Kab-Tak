from typing import Any

from fastapi.testclient import TestClient
from sqlalchemy import Engine

from tests.fakeclock import FakeClock
from tests.test_calibration_api import (
    client,
    clock,
    finish,
    ids,
    migrated_engine,
    put,
    ready,
)
from tests.test_shadow import rows

__all__ = ["client", "clock", "migrated_engine"]


def task(minutes: int = 10, **extra: object) -> dict[str, object]:
    return {"estimate_min": minutes, **extra}


def check(client: TestClient, tasks: list[dict[str, object]], available: int = 60) -> Any:
    r = client.post("/api/plan/check", json={"tasks": tasks, "available_min": available})
    assert r.status_code == 200, r.text
    return r.json()


def test_counts_guesses_at_face_value_in_observation(client: TestClient, clock: FakeClock) -> None:
    dsa = ids(client)["DSA"]
    for n in range(5):
        finish(client, clock, dsa, f"t{n}")
    got = check(client, [task(20, category_id=dsa), task(30)])
    assert (got["median_min"], got["p80_min"], got["buffer_min"]) == (55, 55, 5)
    assert got["p_fit"] == 1
    assert got["face_value"] == [0, 1]


def test_calibrates_categories_in_prediction_mode(
    client: TestClient, clock: FakeClock, migrated_url: str, migrated_engine: Engine
) -> None:
    dsa = ready(client, clock, migrated_url)
    admin = ids(client)["Admin"]
    before = len(rows(migrated_engine))
    got = check(client, [task(10, category_id=dsa), task(10, category_id=admin)], available=30)
    assert round(got["median_min"]) == 35
    assert got["face_value"] == [1]
    assert got["p_fit"] == 0
    assert got["drop"] == [0]
    assert got["after"] == {"median_min": 10, "p80_min": 10, "p_fit": 1}
    assert len(rows(migrated_engine)) == before


def test_tentative_tasks_are_left_out(client: TestClient) -> None:
    got = check(client, [task(20, tentative=True), task(30), task(40)])
    assert (got["median_min"], got["buffer_min"]) == (75, 5)
    assert got["face_value"] == [1, 2]
    assert got["drop"] == [2]


def test_the_buffer_is_a_setting(client: TestClient, migrated_url: str) -> None:
    put(migrated_url, "transition_buffer_min", 0)
    assert check(client, [task(), task(), task()])["median_min"] == 30


def test_a_guess_is_required(client: TestClient) -> None:
    for tasks, available in (([{}], 60), ([task(0)], 60), ([], 60), ([task()], 0)):
        body: dict[str, object] = {"tasks": tasks, "available_min": available}
        assert client.post("/api/plan/check", json=body).status_code == 422


def test_it_needs_the_token(client: TestClient) -> None:
    assert TestClient(client.app).post("/api/plan/check", json={}).status_code == 401
