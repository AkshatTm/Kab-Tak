"""Request bodies. Shared by the service and the API (Pydantic for all API I/O)."""

from datetime import datetime
from typing import Annotated, Literal

from pydantic import AfterValidator, BaseModel, Field

MAX_ESTIMATE_MIN = 10_000  # about a week; anything larger is a typo or a bad parse
MAX_QTY = 100_000


def no_surrogates(value: str) -> str:
    if any("\ud800" <= c <= "\udfff" for c in value):  # cannot be stored or sent as UTF-8
        raise ValueError("text contains an unpaired surrogate")
    return value


Text = Annotated[str, AfterValidator(no_surrogates)]


class PartIn(BaseModel):
    part_type_id: str
    planned_qty: float = Field(gt=0, le=MAX_QTY, allow_inf_nan=False)


class TaskCreate(BaseModel):
    title: Text = Field(min_length=1)
    raw_text: Text | None = None
    category_id: str | None = None
    estimate_min: int | None = Field(default=None, gt=0, le=MAX_ESTIMATE_MIN)
    tentative: bool = False
    familiarity: Literal["new", "familiar"] | None = None
    source: Literal["chat", "retro", "manual"] = "manual"
    parts: list[PartIn] = []
    # one per card, resent on retry, so a lost reply cannot create a second task
    client_key: Text | None = Field(default=None, min_length=1, max_length=64)


class RetroCard(BaseModel):
    title: Text = Field(min_length=1)
    raw_text: Text | None = None
    category_id: str | None = None
    estimate_min: int | None = Field(default=None, gt=0, le=MAX_ESTIMATE_MIN)
    active_min: int | None = Field(default=None, gt=0, le=MAX_ESTIMATE_MIN)
    outcome: Literal["done", "partly", "stuck"] = "done"
    parts: list[PartIn] = []


class RetroIn(RetroCard):
    active_min: int = Field(gt=0, le=MAX_ESTIMATE_MIN)
    client_key: Text | None = Field(default=None, min_length=1, max_length=64)


class TaskPatch(BaseModel):
    """Only fields that are sent change. `estimate_min` can be set but not cleared."""

    title: Text | None = Field(default=None, min_length=1)
    raw_text: Text | None = None
    category_id: str | None = None
    estimate_min: int | None = Field(default=None, gt=0, le=MAX_ESTIMATE_MIN)
    tentative: bool | None = None
    familiarity: Literal["new", "familiar"] | None = None
    parts: list[PartIn] | None = None


class PauseIn(BaseModel):
    at: datetime | None = None
    idle: bool = False


class KeepGoingIn(BaseModel):
    answers_recovery: bool = True


class CompletedPart(BaseModel):
    part_id: str
    completed_qty: float = Field(ge=0, le=MAX_QTY, allow_inf_nan=False)


class StopIn(BaseModel):
    outcome: Literal["done", "partly", "stuck"]
    completed_parts: list[CompletedPart] = []
    at: datetime | None = None
    recovered: bool = False
