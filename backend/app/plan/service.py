from datetime import datetime

from pydantic import BaseModel, Field
from sqlalchemy import Engine

from app.calib.service import setting, spread
from app.db.session import session_scope
from app.plan.monte_carlo import Item, simulate
from app.timer.inputs import MAX_ESTIMATE_MIN

BUFFER_MIN = 5
_MAX_TASKS = 50


class PlanTaskIn(BaseModel):
    estimate_min: int = Field(gt=0, le=MAX_ESTIMATE_MIN)
    category_id: str | None = None
    tentative: bool = False
    low_priority: bool = False


class PlanIn(BaseModel):
    tasks: list[PlanTaskIn] = Field(min_length=1, max_length=_MAX_TASKS)
    available_min: int = Field(gt=0, le=MAX_ESTIMATE_MIN)


class TotalsOut(BaseModel):
    median_min: float
    p80_min: float
    p_fit: float


class PlanOut(TotalsOut):
    buffer_min: float
    face_value: list[int]
    drop: list[int]
    after: TotalsOut | None


def check_plan(engine: Engine, now: datetime, plan: PlanIn) -> PlanOut:
    counted = [i for i, t in enumerate(plan.tasks) if not t.tentative]
    items: list[Item] = []
    face_value: list[int] = []
    with session_scope(engine) as s:
        buffer = max(setting(s, "transition_buffer_min", BUFFER_MIN), 0)
        for i in counted:
            task = plan.tasks[i]
            known = spread(s, task.category_id, now)
            if known is None:
                face_value.append(i)
            multiplier, residuals = known or (1.0, [])
            items.append(Item(task.estimate_min * multiplier, residuals, task.low_priority))
    got = simulate(items, plan.available_min, buffer)
    return PlanOut(
        **vars(got.check),
        buffer_min=buffer * max(len(items) - 1, 0),
        face_value=face_value,
        drop=[counted[i] for i in got.drop],
        after=TotalsOut(**vars(got.after)) if got.after else None,
    )
