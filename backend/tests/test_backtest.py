import math
from pathlib import Path
from statistics import median

import pytest
from sqlmodel import Session, select

from app.calib.backtest import evaluate, main, metrics, synthetic
from app.calib.level_b import fit
from app.calib.level_c import History, part_sample
from app.db.engine import make_engine
from app.db.models import Prediction, Task
from app.timer.inputs import StopIn, TaskCreate
from app.timer.service import TaskService
from tests.fakeclock import FakeClock

LN2 = math.log(2)


def test_metrics_of_a_known_table() -> None:
    actual = [10.0, 20.0, 40.0]
    guess = [5.0, 10.0, 10.0]
    points = [10 / math.sqrt(2), 20 / math.sqrt(2), 40.0]
    ranges = [(5.0, 10.0), (15.0, 25.0), (50.0, 60.0)]
    gut = metrics(actual, guess, guess)
    model = metrics(actual, guess, points, ranges)
    assert gut.count == 3
    assert (gut.median_error, gut.bias) == pytest.approx((LN2, LN2))
    assert gut.coverage is None
    assert model.median_error == pytest.approx(LN2 / 2)
    assert model.bias == pytest.approx(LN2 / 2)
    assert model.coverage == pytest.approx(2 / 3)
    assert model.improvement == pytest.approx(0.5)
    assert metrics([10.0], [10.0], [20.0]).improvement is None


def test_noiseless_synthetic_data_gives_back_the_true_rates() -> None:
    rows = synthetic(7, noise=0)
    rates = fit([part_sample(h, h.stopped_at) for h in rows])
    assert rates is not None
    assert rates.setup_min == pytest.approx(5, abs=1e-6)
    assert rates.per_unit == pytest.approx({"video_watch": 1.8, "handwrite_code": 15}, abs=1e-6)


@pytest.mark.parametrize("seed", [1, 2, 3, 7, 11])
def test_on_synthetic_data_the_levels_beat_the_gut(seed: int) -> None:
    history: list[History] = synthetic(seed)
    rows = [(h, s) for h, s in evaluate(history, 3, 21) if s.b is not None]

    def error(points: list[float]) -> float:
        return median(
            abs(math.log(h.actual_min / p)) for (h, _), p in zip(rows, points, strict=True)
        )

    gut = error([h.estimate_min for h, _ in rows])
    a = error([s.a.point_min for _, s in rows])
    c = error([s.c.point_min for _, s in rows])
    covered = sum(s.c.low_min <= h.actual_min <= s.c.high_min for h, s in rows) / len(rows)
    assert c < a < gut
    assert 0.70 <= covered <= 0.90


def test_synthetic_report_shows_true_and_fitted_rates(capsys: pytest.CaptureFixture[str]) -> None:
    main(["--data", "synthetic", "--seed", "7"])
    out = capsys.readouterr().out
    assert "All evaluated tasks" in out and "Level B was active" in out
    assert "true" in out and "video_watch" in out


def test_real_data_is_only_read_and_never_named(
    migrated_url: str, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setenv("KABTAK_DB_URL", migrated_url)
    engine = make_engine(migrated_url)
    clock = FakeClock()
    svc = TaskService(engine, clock)
    tid = svc.create_task(TaskCreate(title="secret title", estimate_min=10)).task.id
    svc.start(tid)
    clock.advance(20)
    svc.stop(tid, StopIn(outcome="done"))

    def counts() -> tuple[int, int]:
        with Session(engine) as s:
            return len(s.exec(select(Task)).all()), len(s.exec(select(Prediction)).all())

    before = counts()
    main(["--data", "real"])
    out = capsys.readouterr().out
    assert "All evaluated tasks" in out and "secret title" not in out
    assert counts() == before
    engine.dispose()


def test_a_missing_database_is_not_created(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    path = tmp_path / "nowhere" / "data.db"
    monkeypatch.setenv("KABTAK_DB_URL", f"sqlite:///{path.as_posix()}")
    main(["--data", "real"])
    assert "No finished tasks to test yet." in capsys.readouterr().out
    assert not path.parent.exists()


def test_a_database_without_tables_says_so(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    path = tmp_path / "empty.db"
    path.write_bytes(b"")
    monkeypatch.setenv("KABTAK_DB_URL", f"sqlite:///{path.as_posix()}")
    main(["--data", "real"])
    assert "No finished tasks to test yet." in capsys.readouterr().out
