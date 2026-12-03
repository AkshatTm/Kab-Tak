from dataclasses import dataclass
from datetime import datetime
from typing import Literal


@dataclass(frozen=True)
class Suggestion:
    at: datetime
    reason: Literal["stop_requested", "last_seen", "started"]


def suggest_stop(
    *,
    session_start: datetime,
    gap_from: datetime | None,
    gap_to: datetime,
    stop_requested: datetime | None,
) -> Suggestion | None:
    if session_start >= gap_to:
        return None
    if stop_requested is not None and (gap_from is None or stop_requested <= gap_from):
        return Suggestion(stop_requested, "stop_requested")
    if gap_from is not None and session_start < gap_from <= gap_to:
        return Suggestion(gap_from, "last_seen")
    return Suggestion(session_start, "started")
