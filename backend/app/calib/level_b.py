from dataclasses import dataclass

import numpy as np
from scipy.optimize import nnls

from app.calib.level_a import weight

MODEL_VERSION = "levelB-v1"
_ROWS_PER_TYPE = 3


@dataclass(frozen=True)
class PartSample:
    parts: dict[str, float]
    minutes: float
    age_days: float
    retro: bool = False


@dataclass(frozen=True)
class Rates:
    setup_min: float
    per_unit: dict[str, float]


def fit(samples: list[PartSample], half_life: float = 21) -> Rates | None:
    weighted = [(x, weight(x.age_days, x.retro, half_life)) for x in samples]
    rows = [(x, w) for x, w in weighted if w > 0 and sum(x.parts.values()) > 0]
    types = sorted({t for x, _ in rows for t, qty in x.parts.items() if qty > 0})
    if not rows or len(rows) < _ROWS_PER_TYPE * len(types):
        return None
    root = np.sqrt([w for _, w in rows])
    design = np.array([[1.0, *(x.parts.get(t, 0.0) for t in types)] for x, _ in rows])
    minutes = np.array([x.minutes for x, _ in rows])
    try:
        solution, _ = nnls(design * root[:, None], minutes * root)
    except RuntimeError:
        return None
    per_unit = {t: float(rate) for t, rate in zip(types, solution[1:], strict=True)}
    return Rates(float(solution[0]), per_unit)


def point(rates: Rates, parts: dict[str, float]) -> float | None:
    if not parts or any(t not in rates.per_unit for t in parts):
        return None
    total = rates.setup_min + sum(rates.per_unit[t] * qty for t, qty in parts.items())
    return total if total > 0 else None
