import math
from collections import defaultdict
from collections.abc import Iterable
from datetime import datetime, timedelta
from typing import Literal

from pydantic import BaseModel
from sqlalchemy import literal_column
from sqlmodel import Session, col, select

from app.calib import level_a, level_b, level_c
from app.calib.level_a import _POOL_BELOW, Sample, bias, log_ratio, weight
from app.calib.level_c import History, Target, evaluated, part_sample, walk
from app.db.models import Category, PartType, Prediction, Setting, Task, TaskPart

Mode = Literal["observation", "prediction"]

K, HALF_LIFE = 3, 21
OBSERVATION_DAYS, MIN_DONE = 7, 5
_RECENT = 5
_SMALLEST_SHOWN_MIN = 0.05


class RecentOut(BaseModel):
    task_id: str
    title: str
    estimate_min: int
    active_min: float


class RevealOut(BaseModel):
    category: str
    point_min: float
    low_min: float
    high_min: float
    done_count: int
    recent: list[RecentOut]
    model_level: str


class PartRateOut(BaseModel):
    label: str
    unit: str
    min_per_unit: float


class RatesOut(BaseModel):
    setup_min: float | None
    parts: list[PartRateOut]


class CategoryProgressOut(BaseModel):
    category_id: str
    name: str
    done_count: int
    mode: Mode
    multiplier: float | None
    recent: list[RecentOut]
    rates: RatesOut | None


class CalibrationOut(BaseModel):
    min_done: int
    observing_until: datetime
    categories: list[CategoryProgressOut]


def training_tasks(s: Session) -> list[Task]:
    rows = s.exec(select(Task).where(col(Task.outcome) == "done")).all()
    return [t for t in rows if t.estimate_min and t.active_min and t.active_min > 0]


def samples(s: Session, now: datetime) -> list[Sample]:
    return [
        Sample(
            category_id=t.category_id,
            estimate_min=float(t.estimate_min or 0),
            actual_min=float(t.active_min or 0),
            age_days=(now - (t.stopped_at or t.created_at)).total_seconds() / 86_400,
            retro=t.source == "retro",
        )
        for t in training_tasks(s)
    ]


def _total(quantities: Iterable[tuple[str, float]]) -> dict[str, float]:
    total: dict[str, float] = {}
    for part_type_id, qty in quantities:
        total[part_type_id] = total.get(part_type_id, 0) + qty
    return total


def _planned(parts: Iterable[TaskPart]) -> dict[str, float]:
    return _total((p.part_type_id, p.planned_qty) for p in parts)


def history(s: Session) -> list[History]:
    finished = col(Task.outcome).in_(["done", "partly"])
    parts: dict[str, list[TaskPart]] = defaultdict(list)
    for p in s.exec(
        select(TaskPart).join(Task, col(Task.id) == col(TaskPart.task_id)).where(finished)
    ).all():
        parts[p.task_id].append(p)
    rows = []
    for t in s.exec(select(Task).where(finished)).all():
        if not t.estimate_min or not t.active_min or t.active_min <= 0:
            continue
        own = parts.get(t.id, [])
        partly = t.outcome == "partly"
        if partly and (not own or any(p.completed_qty is None for p in own)):
            continue
        rows.append(
            History(
                category_id=t.category_id,
                estimate_min=float(t.estimate_min),
                created_at=t.created_at,
                planned=_planned(own),
                stopped_at=t.stopped_at or t.created_at,
                actual_min=float(t.active_min),
                did=_total(
                    (p.part_type_id, p.planned_qty if p.completed_qty is None else p.completed_qty)
                    for p in own
                ),
                partly=partly,
                retro=t.source == "retro",
            )
        )
    return rows


def setting(s: Session, key: str, default: float) -> float:
    row = s.get(Setting, key)
    return float(row.value_json) if row else default


def mode(
    done: int, installed_at: datetime | None, now: datetime, days: float, min_done: float
) -> Mode:
    if installed_at is None or now - installed_at < timedelta(days=days) or done < min_done:
        return "observation"
    return "prediction"


def _rules(s: Session) -> tuple[datetime | None, float, int]:
    stored = s.get(Setting, "installed_at")
    installed = datetime.fromisoformat(stored.value_json) if stored else None
    days = setting(s, "observation_days", OBSERVATION_DAYS)
    return installed, days, int(setting(s, "observation_min_done", MIN_DONE))


def _newest_done(s: Session, category_id: str) -> list[Task]:
    own = [t for t in training_tasks(s) if t.category_id == category_id]
    return sorted(own, key=lambda t: t.stopped_at or t.created_at, reverse=True)


def _recent(tasks: list[Task]) -> list[RecentOut]:
    return [
        RecentOut(
            task_id=t.id,
            title=t.title,
            estimate_min=t.estimate_min or 0,
            active_min=t.active_min or 0,
        )
        for t in tasks[:_RECENT]
    ]


def spread(
    s: Session, category_id: str | None, now: datetime
) -> tuple[float, list[tuple[float, float]]] | None:
    installed, days, min_done = _rules(s)
    if category_id is None:
        return None
    if mode(len(_newest_done(s, category_id)), installed, now, days, min_done) != "prediction":
        return None
    train = samples(s, now)
    k = setting(s, "shrinkage_k", K)
    half_life = setting(s, "half_life_days", HALF_LIFE)
    own = [x for x in train if x.category_id == category_id]
    chosen = own if len(own) >= _POOL_BELOW else train
    centre = {c: bias(train, c, k, half_life) for c in {x.category_id for x in chosen}}
    residuals = [
        (
            log_ratio(x.estimate_min, x.actual_min) - centre[x.category_id],
            weight(x.age_days, x.retro, half_life),
        )
        for x in chosen
    ]
    return math.exp(bias(train, category_id, k, half_life)), [r for r in residuals if r[1] > 0]


def _rates(
    past: list[History],
    category_id: str,
    types: dict[str, PartType],
    now: datetime,
    half_life: float,
) -> RatesOut | None:
    own = [part_sample(h, now) for h in past if h.category_id == category_id]
    got = level_b.fit(own, half_life)
    if got is None:
        return None
    setup = got.setup_min if got.setup_min >= _SMALLEST_SHOWN_MIN else None
    parts = [
        PartRateOut(label=types[t].label, unit=types[t].unit, min_per_unit=rate)
        for t, rate in got.per_unit.items()
        if rate >= _SMALLEST_SHOWN_MIN
    ]
    if setup is None and not parts:
        return None
    return RatesOut(setup_min=setup, parts=sorted(parts, key=lambda p: p.label))


def calibration(s: Session, now: datetime) -> CalibrationOut:
    installed, days, min_done = _rules(s)
    train = samples(s, now)
    k = setting(s, "shrinkage_k", K)
    half_life = setting(s, "half_life_days", HALF_LIFE)
    past = history(s)
    types = {p.id: p for p in s.exec(select(PartType)).all()}
    categories = []
    for category in s.exec(select(Category).order_by(col(Category.name))).all():
        own = _newest_done(s, category.id)
        state = mode(len(own), installed, now, days, min_done)
        categories.append(
            CategoryProgressOut(
                category_id=category.id,
                name=category.name,
                done_count=len(own),
                mode=state,
                multiplier=math.exp(bias(train, category.id, k, half_life))
                if state == "prediction"
                else None,
                recent=_recent(own),
                rates=_rates(past, category.id, types, now, half_life)
                if state == "prediction"
                else None,
            )
        )
    return CalibrationOut(
        min_done=min_done,
        observing_until=(installed or now) + timedelta(days=days),
        categories=categories,
    )


def reveal(s: Session, task_id: str) -> RevealOut | None:
    newest = s.exec(
        select(Prediction)
        .where(Prediction.task_id == task_id)
        .order_by(
            col(Prediction.created_at).desc(),
            col(Prediction.shown).desc(),
            literal_column("rowid").desc(),
        )
    ).first()
    task = s.get(Task, task_id)
    if not newest or not newest.shown or not task or not task.category_id:
        return None
    category = s.get(Category, task.category_id)
    own = _newest_done(s, task.category_id)
    return RevealOut(
        category=category.name if category else "this category",
        point_min=newest.point_min,
        low_min=newest.low_min,
        high_min=newest.high_min,
        done_count=len(own),
        recent=_recent(own),
        model_level=newest.model_level,
    )


def record_prediction(s: Session, task: Task, now: datetime, show: bool) -> None:
    if task.estimate_min is None or task.source == "retro":
        return
    installed, days, min_done = _rules(s)
    shown = (
        show
        and task.category_id is not None
        and (
            mode(len(_newest_done(s, task.category_id)), installed, now, days, min_done)
            == "prediction"
        )
    )
    parts = s.exec(select(TaskPart).where(TaskPart.task_id == task.id)).all()
    planned = _planned(parts)
    past = history(s)
    own: list[History] = []
    if task.category_id is not None and planned:
        own = sorted(
            (h for h in past if h.category_id == task.category_id and h.planned and evaluated(h)),
            key=lambda h: h.stopped_at,
        )[-level_c.RECENT_STEPS :]
    new = Target(task.category_id, float(task.estimate_min), now, planned)
    steps = walk(
        past,
        [*own, new],
        setting(s, "shrinkage_k", K),
        setting(s, "half_life_days", HALF_LIFE),
    )
    step = next(x for x in steps if x.target is new)
    levels = [("A", level_a.MODEL_VERSION, step.a)]
    if step.b:
        levels.append(("B", level_b.MODEL_VERSION, step.b))
        levels.append(("C", level_c.MODEL_VERSION, step.c))
    for level, version, got in levels:
        s.add(
            Prediction(
                task_id=task.id,
                model_level=level,
                model_version=version,
                point_min=got.point_min,
                low_min=got.low_min,
                high_min=got.high_min,
                shown=shown and level == levels[-1][0],
                created_at=now,
            )
        )
