import math
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import datetime

from app.calib.level_a import PRIOR, Forecast, Sample, forecast, log_ratio, weighted_quantile
from app.calib.level_b import PartSample, Rates, fit, point

MODEL_VERSION = "levelC-v1"
RECENT_STEPS = 60
_PAIRS = 30
_PRIOR_PAIRS = 5
_MIN_ERRORS = 10


@dataclass(frozen=True)
class Target:
    category_id: str | None
    estimate_min: float
    created_at: datetime
    planned: dict[str, float]


@dataclass(frozen=True)
class History(Target):
    stopped_at: datetime
    actual_min: float
    did: dict[str, float]
    partly: bool
    retro: bool


@dataclass(frozen=True)
class Step:
    target: Target
    a: Forecast
    b: Forecast | None
    c: Forecast
    rates: Rates | None


def evaluated(h: History) -> bool:
    return not h.partly and not h.retro


def _age_days(h: History, now: datetime) -> float:
    return (now - h.stopped_at).total_seconds() / 86_400


def part_sample(h: History, now: datetime) -> PartSample:
    minutes = (
        h.actual_min
        if h.partly
        else h.estimate_min * math.exp(log_ratio(h.estimate_min, h.actual_min))
    )
    return PartSample(h.did, minutes, _age_days(h, now), h.retro)


def alpha(pairs: list[tuple[float, float]]) -> float:
    def mean_square(errors: list[float]) -> float:
        prior = _PRIOR_PAIRS * PRIOR**2
        return (sum(e * e for e in errors) + prior) / (len(errors) + _PRIOR_PAIRS)

    a = mean_square([a for a, _ in pairs])
    b = mean_square([b for _, b in pairs])
    return b / (a + b)


def _ranged(point_min: float, a: Forecast, errors: list[float]) -> Forecast:
    if len(errors) >= _MIN_ERRORS:
        equal = [(e, 1.0) for e in errors]
        low = point_min * math.exp(weighted_quantile(equal, 0.1))
        high = point_min * math.exp(weighted_quantile(equal, 0.9))
    else:
        low = point_min * a.low_min / a.point_min
        high = point_min * a.high_min / a.point_min
    return Forecast(point_min, min(point_min, low), max(point_min, high))


def _pairs(steps: list[Step], target: Target) -> list[tuple[History, Step]]:
    found = [
        (s.target, s)
        for s in steps
        if s.b
        and s.target.category_id == target.category_id
        and isinstance(s.target, History)
        and evaluated(s.target)
        and s.target.stopped_at <= target.created_at
    ]
    return sorted(found, key=lambda pair: pair[0].stopped_at)[-_PAIRS:]


def walk(
    history: list[History], targets: Sequence[Target], k: float, half_life: float
) -> list[Step]:
    steps: list[Step] = []
    for target in sorted(targets, key=lambda t: t.created_at):
        now = target.created_at
        past = [h for h in history if h.stopped_at <= now]
        samples = [
            Sample(h.category_id, h.estimate_min, h.actual_min, _age_days(h, now), h.retro)
            for h in past
            if not h.partly
        ]
        a = forecast(target.estimate_min, target.category_id, samples, k, half_life)
        rates = None
        if target.category_id is not None:
            own = [part_sample(h, now) for h in past if h.category_id == target.category_id]
            rates = fit(own, half_life)
        raw = point(rates, target.planned) if rates else None
        if raw is None:
            steps.append(Step(target, a, None, a, rates))
            continue
        b_point = min(max(raw, target.estimate_min / 5), target.estimate_min * 5)
        errors = [
            (
                log_ratio(s.a.point_min, h.actual_min),
                log_ratio(s.b.point_min, h.actual_min),
                log_ratio(s.c.point_min, h.actual_min),
            )
            for h, s in _pairs(steps, target)
            if s.b
        ]
        share = alpha([(ea, eb) for ea, eb, _ in errors])
        c_point = math.exp(share * math.log(a.point_min) + (1 - share) * math.log(b_point))
        b = _ranged(b_point, a, [eb for _, eb, _ in errors])
        c = _ranged(c_point, a, [ec for _, _, ec in errors])
        steps.append(Step(target, a, b, c, rates))
    return steps
