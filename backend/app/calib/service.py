import math
from datetime import datetime, timedelta
from typing import Literal

from pydantic import BaseModel
from sqlmodel import Session, col, select

from app.calib.level_a import MODEL_VERSION, Sample, bias, forecast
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


def calibration(s: Session, now: datetime) -> CalibrationOut:
    days = setting(s, "observation_days", OBSERVATION_DAYS)
    min_done = int(setting(s, "observation_min_done", MIN_DONE))
    stored = s.get(Setting, "installed_at")
    installed = datetime.fromisoformat(stored.value_json) if stored else None
    rows = sorted(training_tasks(s), key=lambda t: t.stopped_at or t.created_at, reverse=True)
    train = samples(s, now)
    k = setting(s, "shrinkage_k", K)
    half_life = setting(s, "half_life_days", HALF_LIFE)
    categories = []
    for category in s.exec(select(Category).order_by(col(Category.name))).all():
        own = [t for t in rows if t.category_id == category.id]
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
                recent=[
                    RecentOut(
                        task_id=t.id,
                        title=t.title,
                        estimate_min=t.estimate_min or 0,
                        active_min=t.active_min or 0,
                    )
                    for t in own[:_RECENT]
                ],
            )
        )
    return CalibrationOut(
        min_done=min_done,
        observing_until=(installed or now) + timedelta(days=days),
        categories=categories,
    )


def record_prediction(s: Session, task: Task, now: datetime) -> None:
    if task.estimate_min is None or task.source == "retro":
        return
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
            shown=False,
            created_at=now,
        )
    )
