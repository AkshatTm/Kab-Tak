import math
from dataclasses import dataclass

MODEL_VERSION = "levelA-v2"
PRIOR = math.log(1.5)
_MIN_R, _MAX_R = math.log(0.2), math.log(5)
_POOL_BELOW = 15


@dataclass(frozen=True)
class Sample:
    category_id: str | None
    estimate_min: float
    actual_min: float
    age_days: float
    retro: bool = False


@dataclass(frozen=True)
class Forecast:
    point_min: float
    low_min: float
    high_min: float


def log_ratio(estimate_min: float, actual_min: float) -> float:
    return min(max(math.log(actual_min / estimate_min), _MIN_R), _MAX_R)


def weight(age_days: float, retro: bool, half_life: float) -> float:
    return float(0.5 ** (max(age_days, 0) / half_life)) * (0.5 if retro else 1)


def weighted_quantile(pairs: list[tuple[float, float]], q: float) -> float:
    ordered = sorted(pairs)
    target = q * sum(w for _, w in ordered) * (1 - 1e-9)
    seen = 0.0
    for value, w in ordered:
        seen += w
        if seen >= target:
            return value
    return ordered[-1][0]


def _weighted(samples: list[Sample], half_life: float) -> list[tuple[Sample, float]]:
    rows = [(x, weight(x.age_days, x.retro, half_life)) for x in samples]
    return [(x, w) for x, w in rows if w > 0]


def _bias(rows: list[tuple[Sample, float]], category_id: str | None, k: float) -> float:
    total = sum(w for _, w in rows)
    overall = (
        sum(w * log_ratio(x.estimate_min, x.actual_min) for x, w in rows) / total
        if total
        else PRIOR
    )
    own = [(x, w) for x, w in rows if category_id is not None and x.category_id == category_id]
    mass = sum(w for _, w in own)
    if mass + k <= 0:
        return overall
    summed = sum(w * log_ratio(x.estimate_min, x.actual_min) for x, w in own)
    return (summed + k * overall) / (mass + k)


def bias(
    samples: list[Sample], category_id: str | None, k: float = 3, half_life: float = 21
) -> float:
    return _bias(_weighted(samples, half_life), category_id, k)


def forecast(
    estimate_min: float,
    category_id: str | None,
    samples: list[Sample],
    k: float = 3,
    half_life: float = 21,
) -> Forecast:
    rows = _weighted(samples, half_life)
    own = [(x, w) for x, w in rows if category_id is not None and x.category_id == category_id]
    chosen = own if len(own) >= _POOL_BELOW else rows
    centre = {c: _bias(rows, c, k) for c in {x.category_id for x, _ in chosen}}
    residuals = [
        (log_ratio(x.estimate_min, x.actual_min) - centre[x.category_id], w) for x, w in chosen
    ]
    low, high = (
        (weighted_quantile(residuals, 0.1), weighted_quantile(residuals, 0.9))
        if residuals
        else (0.0, 0.0)
    )
    b = _bias(rows, category_id, k)
    point = estimate_min * math.exp(b)
    return Forecast(
        point,
        min(point, estimate_min * math.exp(b + low)),
        max(point, estimate_min * math.exp(b + high)),
    )
