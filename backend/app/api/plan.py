from fastapi import APIRouter

from app.api.tasks import Svc
from app.plan.service import PlanIn, PlanOut, check_plan

router = APIRouter(prefix="/api")


@router.post("/plan/check")
def plan_check(body: PlanIn, svc: Svc) -> PlanOut:
    return check_plan(svc.engine, svc.clock.now(), body)
