from fastapi import APIRouter

from app.api.tasks import Svc
from app.calib.service import CalibrationOut

router = APIRouter(prefix="/api")


@router.get("/calibration")
def calibration(svc: Svc) -> CalibrationOut:
    return svc.calibration()
