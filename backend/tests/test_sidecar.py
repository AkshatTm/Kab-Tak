import os
import queue
import socket
import sqlite3
import subprocess
import sys
import threading
from collections.abc import Callable, Iterator
from dataclasses import dataclass
from pathlib import Path

import httpx
import pytest

BACKEND = Path(__file__).resolve().parents[1]
EXE = os.environ.get("KABTAK_SIDECAR_EXE")
TOKEN = "sidecar-test-token"
KEY_NAMES = ("GROQ_API_KEY", "CEREBRAS_API_KEY", "GEMINI_API_KEY")
WAIT_S = 60
NO_KEYS_SHIM = (
    "import runpy, app.llm.config as c;"
    "c.vault_key = lambda name: '';"
    "c.ProviderKeys.model_config['env_file'] = None;"
    "runpy.run_path('sidecar.py', run_name='__main__')"
)


@dataclass
class Sidecar:
    proc: subprocess.Popen[bytes]
    lines: "queue.Queue[bytes | None]"

    def ready_port(self) -> int | None:
        while True:
            line = self.lines.get(timeout=WAIT_S)
            if line is None:
                return None
            text = line.decode(errors="replace").strip()
            if text.startswith("KABTAK_READY port="):
                return int(text.removeprefix("KABTAK_READY port="))

    def send(self, data: bytes | None) -> None:
        assert self.proc.stdin
        if data is not None:
            self.proc.stdin.write(data)
            self.proc.stdin.flush()
        else:
            self.proc.stdin.close()


Launch = Callable[..., Sidecar]


@pytest.fixture
def launch(tmp_path: Path) -> Iterator[Launch]:
    started: list[subprocess.Popen[bytes]] = []

    def start(command: list[str] | None = None, **overrides: str) -> Sidecar:
        env = {k: v for k, v in os.environ.items() if k != "KABTAK_LLM_FAKE"}
        env["APPDATA"] = str(tmp_path / "appdata")
        env["KABTAK_TOKEN"] = TOKEN
        env["KABTAK_DB_URL"] = f"sqlite:///{(tmp_path / 'sidecar.db').as_posix()}"
        env.update(overrides)
        proc = subprocess.Popen(
            command or ([EXE] if EXE else [sys.executable, "sidecar.py"]),
            cwd=BACKEND,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        started.append(proc)
        lines: queue.Queue[bytes | None] = queue.Queue()

        def pump() -> None:
            assert proc.stdout
            for line in proc.stdout:
                lines.put(line)
            lines.put(None)

        threading.Thread(target=pump, daemon=True).start()
        return Sidecar(proc, lines)

    yield start
    for proc in started:
        proc.kill()
        proc.wait()


def client(port: int, token: str | None = TOKEN) -> httpx.Client:
    headers = {"X-KabTak-Token": token} if token else {}
    return httpx.Client(
        base_url=f"http://127.0.0.1:{port}", headers=headers, timeout=20, trust_env=False
    )


def test_ready_line_then_serves_a_migrated_db(launch: Launch) -> None:
    port = launch().ready_port()
    assert port
    with client(port) as api:
        health = api.get("/api/health")
        assert (health.status_code, health.json()["db"]) == (200, "ok")
        assert api.get("/api/categories").json()
    with client(port, token=None) as anonymous:
        assert anonymous.get("/api/health").status_code == 401


@pytest.mark.parametrize("data", [None, b"quit\n"], ids=["eof", "quit"])
def test_stdin_stops_the_backend(launch: Launch, data: bytes | None) -> None:
    sidecar = launch()
    port = sidecar.ready_port()
    assert port
    sidecar.send(data)
    assert sidecar.proc.wait(timeout=WAIT_S) == 0
    with pytest.raises(OSError):
        socket.create_connection(("127.0.0.1", port), timeout=5)


def test_without_a_token_it_refuses_to_start(launch: Launch) -> None:
    sidecar = launch(KABTAK_TOKEN="")
    assert sidecar.ready_port() is None
    assert sidecar.proc.wait(timeout=WAIT_S) != 0


def test_unusable_db_path_never_reports_ready(launch: Launch, tmp_path: Path) -> None:
    blocker = tmp_path / "a-file"
    blocker.write_text("x", encoding="utf-8")
    sidecar = launch(KABTAK_DB_URL=f"sqlite:///{(blocker / 'x.db').as_posix()}")
    assert sidecar.ready_port() is None
    assert sidecar.proc.wait(timeout=WAIT_S) != 0


def test_chat_is_wired_up(launch: Launch) -> None:
    command = None if EXE else [sys.executable, "-c", NO_KEYS_SHIM]
    port = launch(command, **dict.fromkeys(KEY_NAMES, "")).ready_port()
    assert port
    with client(port) as api:
        assert api.post("/api/chat", json={"text": "today"}).json()["command"] == "today"
        if not EXE:
            parsed = api.post("/api/chat", json={"text": "graph problems 40 min"})
            assert parsed.status_code == 200
            assert "no API key is configured" in parsed.json()["reply"]


@pytest.mark.skipif(not EXE, reason="only the bundled exe refuses the fake LLM")
def test_exe_refuses_the_fake_llm(launch: Launch) -> None:
    sidecar = launch(KABTAK_LLM_FAKE="1")
    assert sidecar.ready_port() is None
    assert sidecar.proc.wait(timeout=WAIT_S) != 0


def test_every_level_is_computed_by_the_running_backend(launch: Launch, tmp_path: Path) -> None:
    port = launch().ready_port()
    assert port
    with client(port) as api:
        dsa = next(c["id"] for c in api.get("/api/categories").json() if c["name"] == "DSA")
        kind = api.get("/api/part-types").json()[0]["id"]
        body = {
            "title": "t",
            "estimate_min": 10,
            "category_id": dsa,
            "parts": [{"part_type_id": kind, "planned_qty": 1}],
        }
        for _ in range(3):
            tid = api.post("/api/tasks", json=body).json()["id"]
            assert api.post(f"/api/tasks/{tid}/start").status_code == 200
            stopped = api.post(f"/api/tasks/{tid}/stop", json={"outcome": "done"})
            assert stopped.status_code == 200
        last = api.post("/api/tasks", json=body).json()["id"]
    db = sqlite3.connect(tmp_path / "sidecar.db")
    try:
        got = db.execute(
            "select model_level, point_min from predictions where task_id = ? order by 1", (last,)
        ).fetchall()
    finally:
        db.close()
    assert [level for level, _ in got] == ["A", "B", "C"]
    assert [point for _, point in got] == pytest.approx([2, 2, 2])
