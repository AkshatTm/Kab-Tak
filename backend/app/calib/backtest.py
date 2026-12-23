import argparse
import math
import random
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from pathlib import Path
from statistics import median

from sqlalchemy import inspect
from sqlalchemy.engine import make_url
from sqlmodel import Session, select

from app.calib.level_a import log_ratio
from app.calib.level_b import Rates, fit
from app.calib.level_c import History, Step, evaluated, part_sample, walk
from app.calib.service import HALF_LIFE, K, history, setting
from app.db.engine import make_engine
from app.db.models import Category, PartType
from app.settings import Settings

_NOTHING = "No finished tasks to test yet."
TRUE_RATES = Rates(5, {"video_watch": 1.8, "handwrite_code": 15})


@dataclass(frozen=True)
class Metrics:
    count: int
    median_error: float
    bias: float
    coverage: float | None
    improvement: float | None


def synthetic(seed: int, n: int = 120, noise: float = 0.25) -> list[History]:
    rng = random.Random(seed)
    start = datetime(2026, 1, 1, tzinfo=UTC)
    rows = []
    for i in range(n):
        video, problems = rng.randint(10, 60), rng.randint(1, 4)
        true = TRUE_RATES.setup_min + 1.8 * video + 15 * problems
        actual = true * math.exp(rng.gauss(0, noise))
        guess = max(1, round(true / 1.6 * math.exp(rng.gauss(0, 0.35))))
        parts = {"video_watch": float(video), "handwrite_code": float(problems)}
        created = start + timedelta(hours=8 * i)
        stopped = created + timedelta(minutes=actual)
        rows.append(
            History("synthetic", guess, created, parts, stopped, actual, parts, False, False)
        )
    return rows


def evaluate(rows: list[History], k: float, half_life: float) -> list[tuple[History, Step]]:
    steps = walk(rows, [h for h in rows if evaluated(h)], k, half_life)
    return [(s.target, s) for s in steps if isinstance(s.target, History)]


def metrics(
    actual: list[float],
    guess: list[float],
    points: list[float],
    ranges: list[tuple[float, float]] | None = None,
) -> Metrics:
    errors = [log_ratio(p, a) for p, a in zip(points, actual, strict=True)]
    error = median(abs(e) for e in errors)
    gut = median(abs(log_ratio(g, a)) for g, a in zip(guess, actual, strict=True))
    covered = None
    if ranges is not None:
        inside = sum(low <= a <= high for a, (low, high) in zip(actual, ranges, strict=True))
        covered = inside / len(actual)
    improvement = 1 - error / gut if gut else None
    return Metrics(len(actual), error, median(errors), covered, improvement)


def _table(title: str, rows: list[tuple[History, Step]], levels: dict[str, str]) -> list[str]:
    actual = [h.actual_min for h, _ in rows]
    guess = [h.estimate_min for h, _ in rows]
    lines = [
        f"## {title}",
        "",
        "| Forecaster | Tasks | Median error | Bias | Coverage | vs gut |",
        "|---|---|---|---|---|---|",
    ]
    for name, level in [("Your guess", ""), *levels.items()]:
        if level:
            got = [getattr(s, level) for _, s in rows]
            m = metrics(
                actual, guess, [f.point_min for f in got], [(f.low_min, f.high_min) for f in got]
            )
        else:
            m = metrics(actual, guess, guess)
        coverage = "n/a" if m.coverage is None else f"{m.coverage:.0%}"
        better = "n/a" if m.improvement is None or not level else f"{m.improvement:.0%}"
        lines.append(
            f"| {name} | {m.count} | {m.median_error:.3f} | {m.bias:+.3f} | {coverage} | {better} |"
        )
    return [*lines, ""]


def _describe(rates: Rates, names: dict[str, str]) -> str:
    parts = [f"{names.get(t, t)} {r:.2f}" for t, r in rates.per_unit.items()]
    return ", ".join([f"setup {rates.setup_min:.2f}", *parts])


def report(
    rows: list[History],
    k: float,
    half_life: float,
    names: dict[str, str],
    truth: Rates | None = None,
) -> str:
    results = evaluate(rows, k, half_life)
    if not results:
        return _NOTHING
    lines = _table("All evaluated tasks", results, {"Level A": "a", "What the app shows": "c"})
    active = [(h, s) for h, s in results if s.b]
    if active:
        levels = {"Level A": "a", "Level B": "b", "Level C": "c"}
        lines += _table("Tasks where Level B was active", active, levels)
    else:
        lines += ["Level B was never active.", ""]
    lines += ["## Latest rates (minutes per unit)", ""]
    now = max(h.stopped_at for h in rows)
    for category in sorted({h.category_id for h in rows if h.category_id}):
        rates = fit([part_sample(h, now) for h in rows if h.category_id == category], half_life)
        if rates:
            lines.append(f"- {names.get(category, category)}: {_describe(rates, names)}")
    if truth:
        lines.append(f"- true: {_describe(truth, names)}")
    return "\n".join(lines)


def _real() -> str:
    url = Settings().resolved_db_url()
    path = make_url(url).database
    if not path or not Path(path).is_file():
        return _NOTHING
    engine = make_engine(url)
    try:
        if not inspect(engine).has_table("tasks"):
            return _NOTHING
        with Session(engine) as s:
            names = {c.id: c.name for c in s.exec(select(Category)).all()}
            names |= {p.id: p.key for p in s.exec(select(PartType)).all()}
            k = setting(s, "shrinkage_k", K)
            half_life = setting(s, "half_life_days", HALF_LIFE)
            return report(history(s), k, half_life, names)
    finally:
        engine.dispose()


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="python -m app.calib.backtest")
    parser.add_argument("--data", choices=["real", "synthetic"], required=True)
    parser.add_argument("--seed", type=int, default=7)
    args = parser.parse_args(argv)
    if args.data == "real":
        print(_real())
    else:
        print(report(synthetic(args.seed), K, HALF_LIFE, {}, TRUE_RATES))


if __name__ == "__main__":
    main()
