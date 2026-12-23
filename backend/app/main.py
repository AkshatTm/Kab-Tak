import asyncio
import contextlib
import logging
import secrets
from collections.abc import AsyncIterator, Callable
from contextlib import asynccontextmanager
from functools import cache

from fastapi import FastAPI, Request, Response
from fastapi.exceptions import RequestValidationError
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import JSONResponse
from sqlalchemy import Engine
from starlette.middleware.base import RequestResponseEndpoint

from app import paths
from app.api.calibration import router as calibration_router
from app.api.chat import router as chat_router
from app.api.export import router as export_router
from app.api.health import router as health_router
from app.api.plan import router as plan_router
from app.api.tasks import register_errors
from app.api.tasks import router as tasks_router
from app.chat.service import ChatService, Completer
from app.db.engine import make_engine
from app.db.migrate import upgrade_with_backup
from app.llm.chain import LlmChain
from app.llm.config import ProviderKeys, load_config
from app.llm.fake import FakeLlm
from app.settings import Settings
from app.timer.clock import Clock, SystemClock
from app.timer.service import TaskService

ORIGINS = ["http://localhost:5173", "http://tauri.localhost"]
HEARTBEAT_S = 60.0
log = logging.getLogger(__name__)


async def beat_once(beat: Callable[[], None]) -> None:
    try:
        await asyncio.to_thread(beat)
    except Exception:
        log.warning("heartbeat failed", exc_info=True)


async def beat_forever(beat: Callable[[], None]) -> None:
    while True:
        await asyncio.sleep(HEARTBEAT_S)
        await beat_once(beat)


def create_app(
    settings: Settings | None = None,
    clock: Clock | None = None,
    completer: Completer | None = None,
) -> FastAPI:
    settings = settings or Settings()
    if paths.FROZEN and settings.llm_fake:
        raise RuntimeError("KABTAK_LLM_FAKE is not allowed in a release build")

    @asynccontextmanager
    async def lifespan(_: FastAPI) -> AsyncIterator[None]:
        upgrade_with_backup(settings.resolved_db_url())  # failure raises: app must not start
        service = get_service()
        await asyncio.to_thread(service.begin_run)
        beating = asyncio.create_task(beat_forever(service.heartbeat))
        yield
        beating.cancel()
        with contextlib.suppress(asyncio.CancelledError):
            await beating
        await beat_once(service.heartbeat)

    app = FastAPI(title="Kab Tak", lifespan=lifespan)

    @cache  # lazy: building the app (e.g. for openapi) never touches the DB file
    def get_engine() -> Engine:
        return make_engine(settings.resolved_db_url())

    app.state.get_engine = get_engine

    the_clock = clock or SystemClock()

    @cache
    def get_service() -> TaskService:
        return TaskService(get_engine(), the_clock)

    app.state.get_service = get_service

    @cache  # no LLM client is built until the first chat request
    def get_chat() -> ChatService:
        llm = completer or (
            FakeLlm()
            if settings.llm_fake
            else LlmChain(load_config(), ProviderKeys(), get_engine())
        )
        return ChatService(get_engine(), llm, get_service())

    app.state.get_chat = get_chat

    @app.middleware("http")
    async def require_token(request: Request, call_next: RequestResponseEndpoint) -> Response:
        if request.url.path.startswith("/api/"):
            given = request.headers.get("X-KabTak-Token", "")
            if not settings.token or not secrets.compare_digest(
                given.encode(), settings.token.encode()
            ):
                return JSONResponse({"detail": "invalid token"}, status_code=401)
        return await call_next(request)

    # added last = outermost, so CORS answers preflight before the token check
    app.add_middleware(
        CORSMiddleware, allow_origins=ORIGINS, allow_methods=["*"], allow_headers=["*"]
    )
    app.include_router(health_router)
    app.include_router(tasks_router)
    app.include_router(chat_router)
    app.include_router(calibration_router)
    app.include_router(export_router)
    app.include_router(plan_router)
    register_errors(app)

    @app.exception_handler(RequestValidationError)
    async def invalid_request(_: Request, exc: RequestValidationError) -> JSONResponse:
        # without "input": echoing text that is not valid UTF-8 would turn the 422 into a 500
        detail = [{k: e[k] for k in ("type", "loc", "msg")} for e in exc.errors()]
        return JSONResponse({"detail": detail}, status_code=422)

    return app


app = create_app()
