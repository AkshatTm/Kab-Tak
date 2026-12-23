from collections.abc import Callable
from datetime import date
from typing import Annotated, Any

from fastapi import APIRouter, Depends, FastAPI, Request
from fastapi.responses import JSONResponse

from app.api.schemas import (
    CategoryOut,
    ConflictOut,
    CreatedTaskOut,
    ErrorOut,
    PartTypeOut,
    RecoveryOut,
    SettingsOut,
    TaskOut,
)
from app.timer.inputs import (
    KeepGoingIn,
    PauseIn,
    RetroIn,
    StopIn,
    TaskCreate,
    TaskPatch,
)
from app.timer.machine import InvalidAt, InvalidTransition
from app.timer.service import (
    AlreadyRunning,
    BadInput,
    NotFound,
    RecoveryNeeded,
    TaskService,
)

router = APIRouter(prefix="/api")


def get_service(request: Request) -> TaskService:
    svc: TaskService = request.app.state.get_service()
    return svc


Svc = Annotated[TaskService, Depends(get_service)]
ERR: dict[int | str, dict[str, Any]] = {
    404: {"model": ErrorOut},
    409: {"model": ConflictOut},
}


@router.post("/tasks", status_code=201)
def create_task(body: TaskCreate, svc: Svc) -> CreatedTaskOut:
    view = svc.create_task(body)
    return CreatedTaskOut(**TaskOut.of(view).model_dump(), reveal=view.reveal)


@router.post("/tasks/retro", status_code=201, responses=ERR)
def log_retro(body: RetroIn, svc: Svc) -> TaskOut:
    return TaskOut.of(svc.log_retro(body))


@router.get("/settings")
def settings(svc: Svc) -> SettingsOut:
    return SettingsOut(idle_after_min=svc.idle_after_min())


@router.get("/tasks")
def list_tasks(svc: Svc, date: date | None = None) -> list[TaskOut]:
    return [TaskOut.of(v) for v in svc.list_tasks(date)]


# declared before /tasks/{task_id} so "running" is not read as an id
@router.get("/tasks/running")
def running_task(svc: Svc) -> TaskOut | None:
    v = svc.running_task()
    return TaskOut.of(v) if v else None


@router.get("/tasks/current")
def current_task(svc: Svc) -> TaskOut | None:
    v = svc.current_task()
    return TaskOut.of(v) if v else None


@router.get("/tasks/recovery")
def recovery(svc: Svc) -> RecoveryOut | None:
    found = svc.recovery()
    if found is None:
        return None
    view, suggestion, gap_end, long_gap = found
    return RecoveryOut(
        task=TaskOut.of(view),
        suggested_at=suggestion.at,
        reason=suggestion.reason,
        gap_end=gap_end,
        long_gap=long_gap,
    )


@router.get("/tasks/{task_id}", responses=ERR)
def get_task(task_id: str, svc: Svc) -> TaskOut:
    return TaskOut.of(svc.get_task(task_id))


@router.patch("/tasks/{task_id}", responses=ERR)
def patch_task(task_id: str, body: TaskPatch, svc: Svc) -> TaskOut:
    return TaskOut.of(svc.update_task(task_id, body))


@router.post("/tasks/{task_id}/start", responses=ERR)
def start(task_id: str, svc: Svc) -> TaskOut:
    return TaskOut.of(svc.start(task_id))


@router.post("/tasks/{task_id}/pause", responses=ERR)
def pause(task_id: str, svc: Svc, body: PauseIn | None = None) -> TaskOut:
    return TaskOut.of(svc.pause(task_id, body or PauseIn()))


@router.post("/tasks/{task_id}/resume", responses=ERR)
def resume(task_id: str, svc: Svc) -> TaskOut:
    return TaskOut.of(svc.resume(task_id))


@router.post("/tasks/{task_id}/stop", responses=ERR)
def stop(task_id: str, body: StopIn, svc: Svc) -> TaskOut:
    return TaskOut.of(svc.stop(task_id, body))


@router.post("/tasks/{task_id}/request-stop", responses=ERR)
def request_stop(task_id: str, svc: Svc, body: PauseIn | None = None) -> TaskOut:
    return TaskOut.of(svc.request_stop(task_id, body.at if body else None))


@router.post("/tasks/{task_id}/keep-going", responses=ERR)
def keep_going(task_id: str, svc: Svc, body: KeepGoingIn | None = None) -> TaskOut:
    return TaskOut.of(svc.keep_going(task_id, (body or KeepGoingIn()).answers_recovery))


@router.get("/categories")
def categories(svc: Svc) -> list[CategoryOut]:
    return [CategoryOut(**c.model_dump()) for c in svc.categories()]


@router.get("/part-types")
def part_types(svc: Svc) -> list[PartTypeOut]:
    return [PartTypeOut(**p.model_dump()) for p in svc.part_types()]


def register_errors(app: FastAPI) -> None:
    def handler(status: int) -> Callable[[Request, Exception], JSONResponse]:
        def fn(_: Request, exc: Exception) -> JSONResponse:
            body: dict[str, str | None] = {"detail": str(exc)}
            if isinstance(exc, AlreadyRunning):
                body["running_task_id"] = exc.task_id
            return JSONResponse(body, status_code=status)

        return fn

    app.add_exception_handler(NotFound, handler(404))
    app.add_exception_handler(AlreadyRunning, handler(409))
    app.add_exception_handler(InvalidTransition, handler(409))
    app.add_exception_handler(InvalidAt, handler(422))
    app.add_exception_handler(BadInput, handler(422))
    app.add_exception_handler(RecoveryNeeded, handler(422))
