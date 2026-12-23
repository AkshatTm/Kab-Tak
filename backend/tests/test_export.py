import csv
import io
import json
import zipfile
from collections.abc import Iterator

import pytest
from fastapi.testclient import TestClient
from sqlmodel import SQLModel

from app.export import safe_cell
from app.main import create_app
from app.settings import Settings

AUTH = {"X-KabTak-Token": "t"}
NASTY = "=HYPERLINK(1), ढाई\nline two"


@pytest.fixture
def client(migrated_url: str) -> Iterator[TestClient]:
    with TestClient(create_app(Settings(token="t", db_url=migrated_url))) as c:
        made = c.post("/api/tasks", json={"title": NASTY, "estimate_min": 5}, headers=AUTH)
        c.post(f"/api/tasks/{made.json()['id']}/start", headers=AUTH)
        c.post(
            "/api/corrections",
            json={"raw_text": "-1", "corrected_json": {"title": "x"}},
            headers=AUTH,
        )
        yield c


def test_json_and_csv_hold_the_same_rows(client: TestClient) -> None:
    res = client.get("/api/export?format=json", headers=AUTH)
    assert "attachment" in res.headers["content-disposition"]
    data = res.json()
    assert set(data) == set(SQLModel.metadata.tables)
    assert data["tasks"][0]["title"] == NASTY
    assert data["tasks"][0]["created_at"].endswith("+00:00")
    assert len(data["sessions"]) == 1 and len(data["corrections"]) == 1

    res = client.get("/api/export?format=csv", headers=AUTH)
    assert res.headers["content-type"] == "application/zip"
    with zipfile.ZipFile(io.BytesIO(res.content)) as z:
        assert set(z.namelist()) == {f"{name}.csv" for name in data}
        for name, rows in data.items():
            text = z.read(f"{name}.csv").decode("utf-8-sig")
            read = list(csv.DictReader(io.StringIO(text, newline="")))
            assert len(read) == len(rows), name
            if name == "tasks":
                assert read[0]["title"] == "'" + NASTY
            if name == "corrections":
                assert read[0]["raw_text"] == "'-1"
                assert json.loads(read[0]["corrected_json"])["title"] == "x"


@pytest.mark.parametrize("text", ["=1", "+1", "-1", "@a", "\t=1", "\r=1", "\n=1", "＝1"])
def test_formula_text_is_defused(text: str) -> None:
    assert safe_cell(text) == "'" + text


def test_numbers_and_plain_text_are_untouched() -> None:
    assert [safe_cell(v) for v in (-1.5, 0, True, None, "a=b")] == [-1.5, 0, True, None, "a=b"]


def test_export_needs_the_token_and_a_known_format(client: TestClient) -> None:
    assert client.get("/api/export?format=json").status_code == 401
    assert client.get("/api/export?format=xml", headers=AUTH).status_code == 422
