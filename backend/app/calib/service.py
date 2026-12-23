import math
from datetime import datetime, timedelta
from typing import Literal

from pydantic import BaseModel
from sqlalchemy import literal_column
from sqlmodel import Session, col, select

from app.calib.level_a import (
    _POOL_BELOW,
    MODEL_VERSION,
    Sample,
    bias,
    forecast,
    log_ratio,
    weight,
)
from app.db.models import Category, Prediction, Setting, Task

Mode = Literal["observation", "prediction"]

K, HALF_LIFE = 3, 21
OBSERVATION_DAYS, MIN_DONE = 7, 5
_RECENT = 5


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


class CategoryProgressOut(BaseModel):
    category_id: str
    name: str
    done_count: int
    mode: Mode
    multiplier: float | None
    recent: list[RecentOut]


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


def calibration(s: Session, now: datetime) -> CalibrationOut:
    installed, days, min_done = _rules(s)
    train = samples(s, now)
    k = setting(s, "shrinkage_k", K)
    half_life = setting(s, "half_life_days", HALF_LIFE)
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
        .order_by(col(Prediction.created_at).desc(), literal_column("rowid").desc())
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
    got = forecast(
        task.estimate_min,
        task.category_id,
        samples(s, now),
        k=setting(s, "shrinkage_k", K),
        half_life=setting(s, "half_life_days", HALF_LIFE),
    )
    s.add(
        Prediction(
            task_id=task.id,
            model_level="A",
            model_version=MODEL_VERSION,
            point_min=got.point_min,
            low_min=got.low_min,
            high_min=got.high_min,
            shown=shown,
            created_at=now,
        )
    )
