import math
from dataclasses import replace
from datetime import UTC, datetime, timedelta

import pytest

from app.calib.backtest import synthetic
from app.calib.level_c import MODEL_VERSION, History, Step, Target, alpha, walk

LN2 = math.log(2)
T0 = datetime(2026, 1, 1, tzinfo=UTC)


def at(hours: float) -> datetime:
    return T0 + timedelta(hours=hours)


def done(
    hour: float,
    guess: float,
    qty: float,
    actual: float,
    *,
    planned: float | None = None,
    stopped: float | None = None,
    category: str | None = "c",
    kind: str = "p",
    partly: bool = False,
    retro: bool = False,
) -> History:
    return History(
        category,
        guess,
        at(hour),
        {kind: qty if planned is None else planned},
        at(hour) + timedelta(minutes=actual) if stopped is None else at(stopped),
        actual,
        {kind: qty},
        partly,
        retro,
    )


def target(hour: float, guess: float, qty: float | None, kind: str = "p") -> Target:
    return Target("c", guess, at(hour), {} if qty is None else {kind: qty})


LINE = [done(0, 10, 1, 10), done(1, 10, 2, 15), done(2, 10, 3, 20)]


def last(history: list[History], new: Target) -> Step:
    return walk(history, [new], 3, 21)[-1]


def test_model_version() -> None:
    assert MODEL_VERSION == "levelC-v1"


@pytest.mark.parametrize(
    ("pairs", "expected"),
    [
        ([], 0.5),
        ([(0, LN2)] * 30, 0.94881),
        ([(LN2, 0)] * 30, 0.05119),
        ([(0, LN2)] * 5, 0.79685),
    ],
)
def test_alpha_trusts_the_level_that_missed_less(
    pairs: list[tuple[float, float]], expected: float
) -> None:
    assert alpha(pairs) == pytest.approx(expected, abs=1e-5)


def test_blends_in_log_space_and_borrows_the_range_of_level_a() -> None:
    got = last(LINE, target(3, 20, 4))
    assert got.b is not None
    assert got.b.point_min == pytest.approx(25)
    assert got.c.point_min == pytest.approx(math.sqrt(got.a.point_min * 25))
    assert got.c.point_min == pytest.approx(26.858, abs=0.001)
    assert got.c.low_min / got.c.point_min == pytest.approx(got.a.low_min / got.a.point_min)
    assert got.b.high_min / got.b.point_min == pytest.approx(got.a.high_min / got.a.point_min)


@pytest.mark.parametrize("new", [target(3, 20, None), target(3, 20, 4, kind="unseen")])
def test_without_level_b_the_blend_is_level_a(new: Target) -> None:
    got = last(LINE, new)
    assert got.b is None
    assert got.c == got.a


def test_nothing_after_a_target_reaches_it() -> None:
    history = synthetic(3, n=40)
    cut = history[25].created_at
    changed = [
        replace(h, actual_min=h.actual_min * 3, did={k: v * 3 for k, v in h.did.items()})
        if h.stopped_at > cut
        else h
        for h in history
    ]
    before = walk(history, history, 3, 21)
    after = walk(changed, changed, 3, 21)
    assert [(s.a, s.b, s.c) for s in before[:26]] == [(s.a, s.b, s.c) for s in after[:26]]


def test_a_task_still_running_at_the_time_is_not_used() -> None:
    overlap = done(2.5, 10, 9, 900, stopped=4)
    assert last([*LINE, overlap], target(3, 20, 4)) == last(LINE, target(3, 20, 4))


def test_a_task_is_predicted_from_the_plan_and_trains_on_what_was_done() -> None:
    half = done(0, 10, 2, 15, planned=4)
    history = [done(-3, 10, 1, 10), done(-2, 10, 2, 15), done(-1, 10, 3, 20), half]
    own, later = walk(history, [half, target(3, 20, 4)], 3, 21)
    assert own.b is not None and own.b.point_min == pytest.approx(25)
    assert later.rates is not None
    assert later.rates.per_unit["p"] == pytest.approx(5)


def test_level_b_stays_within_five_times_the_guess() -> None:
    got = last(LINE, target(3, 2, 4))
    assert got.b is not None and got.b.point_min == pytest.approx(10)


def exact(n: int, factor: float) -> list[History]:
    history = [done(i, 10, 1 + i % 3, 5 + 5 * (1 + i % 3)) for i in range(3)]
    for i in range(3, 3 + n):
        qty = 1 + i % 3
        history.append(done(i, 10, qty, (5 + 5 * qty) * factor))
    return history


def test_ten_pairs_give_level_b_its_own_range(monkeypatch: pytest.MonkeyPatch) -> None:
    import app.calib.level_c as level_c
    from app.calib.level_b import Rates

    monkeypatch.setattr(level_c, "fit", lambda rows, half_life: Rates(5, {"p": 5}))
    factor = math.exp(0.1)
    history = [done(i, 10, 2, 15 * factor) for i in range(10)]
    got = walk(history, [*history, target(100, 10, 2)], 3, 21)[-1]
    assert got.b is not None
    assert got.b.low_min == pytest.approx(got.b.point_min)
    assert got.b.high_min == pytest.approx(got.b.point_min * factor)


@pytest.mark.parametrize(
    "extra",
    [
        done(2.5, 10, 1, 50, retro=True, stopped=2.6),
        done(2.5, 10, 1, 50, partly=True, stopped=2.6),
        done(2.5, 10, 1, 50, category="other", stopped=2.6),
    ],
    ids=["retro", "partly", "other category"],
)
def test_only_honest_tasks_of_the_category_become_pairs(
    extra: History, monkeypatch: pytest.MonkeyPatch
) -> None:
    import app.calib.level_c as level_c

    seen: list[int] = []
    real = level_c.alpha

    def counting(pairs: list[tuple[float, float]]) -> float:
        seen.append(len(pairs))
        return real(pairs)

    monkeypatch.setattr(level_c, "alpha", counting)
    history = [*exact(2, 1), extra]
    walk(history, [*history, target(100, 10, 1)], 3, 21)
    assert seen[-1] == 2


def test_the_last_sixty_tasks_are_enough() -> None:
    history = synthetic(5, n=70)
    new = Target("synthetic", 40, history[-1].stopped_at, {"video_watch": 30, "handwrite_code": 2})
    recent = walk(history, [*history[-60:], new], 3, 21)[-1]
    assert recent == walk(history, [*history, new], 3, 21)[-1]
