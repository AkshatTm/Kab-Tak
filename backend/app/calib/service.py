from datetime import datetime, timedelta
from typing import Literal

from sqlmodel import Session, col, select

from app.calib.level_a import MODEL_VERSION, Sample, forecast
from app.db.models import Prediction, Setting, Task

Mode = Literal["observation", "prediction"]

K, HALF_LIFE = 3, 21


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
