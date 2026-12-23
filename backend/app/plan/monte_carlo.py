import math
import random
from collections.abc import Sequence
from dataclasses import dataclass

SAMPLES = 2000
SEED = 0
FIT_TARGET = 0.8


@dataclass(frozen=True)
class Item:
    point_min: float
    residuals: Sequence[tuple[float, float]] = ()
    low_priority: bool = False


@dataclass(frozen=True)
class Totals:
    median_min: float
    p80_min: float
    p_fit: float


@dataclass(frozen=True)
class Outcome:
    check: Totals
    drop: list[int]
    after: Totals | None


def _draw(item: Item, rng: random.Random) -> list[float]:
    if not item.residuals:
        return [item.point_min] * SAMPLES
    values, weights = zip(*item.residuals, strict=True)
    return [item.point_min * math.exp(e) for e in rng.choices(values, weights, k=SAMPLES)]


def _totals(drawn: list[list[float]], available_min: float, buffer_min: float) -> Totals:
    buffer = buffer_min * max(len(drawn) - 1, 0)
    totals = sorted(sum(row) + buffer for row in zip(*drawn, strict=True)) or [0.0] * SAMPLES
    return Totals(
        median_min=(totals[SAMPLES // 2 - 1] + totals[SAMPLES // 2]) / 2,
        p80_min=totals[math.ceil(0.8 * SAMPLES) - 1],
        p_fit=sum(t <= available_min + 1e-9 for t in totals) / SAMPLES,
    )


def _width(row: list[float]) -> float:
    ordered = sorted(row)
    return ordered[math.ceil(0.9 * SAMPLES) - 1] - ordered[math.ceil(0.1 * SAMPLES) - 1]


def simulate(
    items: Sequence[Item], available_min: float, buffer_min: float, seed: int = SEED
) -> Outcome:
    rng = random.Random(seed)
    drawn = [_draw(item, rng) for item in items]
    check = _totals(drawn, available_min, buffer_min)
    order = sorted(
        range(len(items)),
        key=lambda i: (not items[i].low_priority, -_width(drawn[i]), -items[i].point_min),
    )
    kept = set(range(len(items)))
    drop: list[int] = []
    after = check
    for i in order:
        if after.p_fit >= FIT_TARGET or len(kept) == 1:
            break
        kept.remove(i)
        drop.append(i)
        after = _totals([drawn[j] for j in sorted(kept)], available_min, buffer_min)
    if not drop or after.p_fit <= check.p_fit:
        return Outcome(check, [], None)
    return Outcome(check, drop, after)
