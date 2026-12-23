"""Chat text -> timer commands or task cards (SPEC §2.3, §2.4). Only commands change data."""

import json
import re
from collections.abc import Sequence
from datetime import UTC, datetime
from importlib.resources import files
from typing import Any, Literal, Protocol, TypeVar

from pydantic import BaseModel
from sqlalchemy import Engine
from sqlmodel import col, select

from app.api.schemas import TaskOut
from app.chat.durations import find_durations, stated_estimate, strip_unsaid
from app.chat.fastpath import Command, match
from app.chat.schema import OutcomeParse, ParsedTask, ParseResult
from app.db.models import Category, Correction, PartType
from app.db.session import session_scope
from app.timer.clock import SystemClock
from app.timer.inputs import CompletedPart, PartIn, PauseIn, RetroCard, TaskCreate
from app.timer.machine import InvalidTransition, Status
from app.timer.service import AlreadyRunning, BadInput, TaskService, TaskView

T = TypeVar("T", bound=BaseModel)

_FEW_SHOT = 10
_TITLE_MAX = 120
_EXAMPLE_MAX = 500
_PARTS_MAX = 10
_FAILED = "Couldn't understand that — fill the card manually"

# a duration needs a time unit; this alone filters free text from the LLM ("Which one?" is fine)
_TIME_UNIT = re.compile(
    r"\b(?:minutes?|mins?|minat|hours?|hrs?|ghant(?:a|e|ay|o|on))\b|\d\s*[mh]\b|घंट|मिनट",
    re.IGNORECASE,
)


class Completer(Protocol):
    def complete_json(self, messages: list[dict[str, str]], schema: type[T]) -> T | None: ...


class ChatResponse(BaseModel):
    intent: str
    reply: str
    cards: list[TaskCreate]
    parsed: bool
    parse_json: dict[str, Any] | None
    retro_cards: list[RetroCard] = []
    # set only when intent is "command"
    command: Command | None = None
    needs: Literal["outcome", "resolve_running"] | None = None
    preset: Literal["stuck", "partly"] | None = None
    task: TaskOut | None = None
    running_task: TaskOut | None = None
    stop_at: datetime | None = None  # the moment the command was typed


class OutcomeResponse(BaseModel):
    reply: str
    parsed: bool
    parts: list[CompletedPart]


class ChatService:
    def __init__(
        self, engine: Engine, completer: Completer, tasks: TaskService | None = None
    ) -> None:
        self.engine = engine
        self.completer = completer
        self.tasks = tasks or TaskService(engine, SystemClock())

    def add_correction(
        self, raw_text: str, llm_output: dict[str, Any] | None, corrected: TaskCreate
    ) -> str:
        row = Correction(
            raw_text=raw_text,
            llm_output_json=llm_output or {},
            corrected_json=corrected.model_dump(),
            created_at=datetime.now(UTC),
        )
        with session_scope(self.engine) as s:
            s.add(row)
        return row.id

    def parse(self, text: str) -> ChatResponse:
        command = match(text)
        if command:
            return self._command(command)
        with session_scope(self.engine) as s:
            categories = s.exec(select(Category).order_by(Category.name)).all()
            part_types = s.exec(select(PartType).order_by(PartType.key)).all()
            corrections = s.exec(
                select(Correction).order_by(col(Correction.created_at).desc()).limit(_FEW_SHOT)
            ).all()
        messages = [
            {"role": "system", "content": _system_prompt(categories, part_types, corrections)},
            {"role": "user", "content": text},
        ]

        result = self.completer.complete_json(messages, ParseResult)
        if result is None:
            return self._failed(text)

        tasks = [t for t in [result.task, *result.extra_tasks] if t is not None]
        _drop_unsaid_durations(tasks, text)

        intent: str = result.intent
        if intent in ("create_task", "retro_log") and not tasks:
            intent = "unknown"

        cards: list[TaskCreate] = []
        retro_cards: list[RetroCard] = []
        # ADR 0004: free text from the LLM must not carry a duration to the user
        question = result.clarifying_question
        if question and _TIME_UNIT.search(question):
            question = None
        category_ids = {c.name.casefold(): c.id for c in categories}
        part_ids = {p.key.casefold(): p.id for p in part_types}
        if intent in ("create_task", "plan_check"):
            cards = [_card(t, text, category_ids, part_ids) for t in tasks]
            reply = question or "Check the card, then confirm."
            if intent == "plan_check":
                reply = (
                    "Check the list on the Plan tab."
                    if cards
                    else "Add your tasks on the Plan tab."
                )
        elif intent == "retro_log":
            retro_cards = [_retro(_card(t, text, category_ids, part_ids), t) for t in tasks]
            reply = question or "Check what you did, then save it."
        elif intent in ("question", "unknown"):
            reply = question or "Tell me the task you want to work on."
        else:
            reply = "That isn't available yet."

        return ChatResponse(
            intent=intent,
            reply=reply,
            cards=cards,
            retro_cards=retro_cards,
            parsed=True,
            parse_json=result.model_dump(),
        )

    def parse_outcome(self, task_id: str, text: str) -> OutcomeResponse:
        """ "Partly" free text -> completed quantities, for the user to confirm. Saves nothing."""
        planned = self.tasks.get_task(task_id).parts
        if not planned:
            raise BadInput("this task has no parts")
        types = {t.id: t for t in self.tasks.part_types()}
        listing = chr(10).join(
            f"{i}. {types[p.part_type_id].key}, planned {p.planned_qty:g} "
            f"{types[p.part_type_id].unit}"
            for i, p in enumerate(planned)
        )
        template = files("app.chat").joinpath("prompts", "stop_outcome.md")
        system = template.read_text(encoding="utf-8").replace("{{parts}}", listing)
        messages = [{"role": "system", "content": system}, {"role": "user", "content": text}]
        result = self.completer.complete_json(messages, OutcomeParse)
        if result is None:
            return OutcomeResponse(
                reply="Couldn't read that. Fill in what got done.", parsed=False, parts=[]
            )
        done: dict[int, float] = {}
        for p in result.parts:
            if 0 <= p.index < len(planned):
                done.setdefault(p.index, p.completed_qty)
        return OutcomeResponse(
            reply="Check what got done, then save.",
            parsed=True,
            parts=[
                CompletedPart(part_id=planned[i].id, completed_qty=qty) for i, qty in done.items()
            ],
        )

    def _command(self, command: Command) -> ChatResponse:
        tasks = self.tasks

        def answer(reply: str, view: TaskView | None = None, **extra: Any) -> ChatResponse:
            return ChatResponse(
                intent="command",
                command=command,
                reply=reply,
                cards=[],
                parsed=True,
                parse_json=None,
                task=TaskOut.of(view) if view else None,
                **extra,
            )

        if command == "today":
            return answer("Here's today.")
        if command == "undo":
            try:
                undone = tasks.undo()
            except InvalidTransition:
                return answer("Nothing to undo.")
            return answer(f"Undone: {undone.task.title}", undone)
        if command == "start":
            ready = tasks.ready_task()
            if ready is None:
                return answer("No task is ready. Tell me what you're working on.")
            try:
                started = tasks.start(ready.task.id)
            except AlreadyRunning as busy:
                other = tasks.get_task(busy.task_id)
                return answer(
                    f"Still running: {other.task.title}",
                    ready,
                    needs="resolve_running",
                    running_task=TaskOut.of(other),
                    stop_at=tasks.clock.now(),
                )
            return answer(f"Started: {started.task.title}", started)

        current = tasks.current_task()
        if current is None:
            return answer("Nothing is paused." if command == "resume" else "Nothing is running.")
        title, running = current.task.title, current.task.status == Status.RUNNING
        if command == "pause":
            if not running:
                return answer(f"Already paused: {title}", current)
            return answer(f"Paused: {title}", tasks.pause(current.task.id, PauseIn()))
        if command == "resume":
            if running:
                return answer(f"Already running: {title}", current)
            return answer(f"Resumed: {title}", tasks.resume(current.task.id))
        # done / stuck / partly: the UI stops it once the outcome is known (D5 `at`)
        asked = tasks.request_stop(current.task.id, None)
        return answer(
            f"How did it go: {title}",
            asked,
            needs="outcome",
            preset=None if command == "done" else command,
            stop_at=asked.stop_requested_at,
        )

    def _failed(self, text: str) -> ChatResponse:
        reply = _FAILED
        has_any_key = getattr(self.completer, "has_any_key", None)
        if has_any_key is not None and not has_any_key():
            reply += " (no API key is configured)"
        title = _title_from(text)
        card = TaskCreate(title=title, raw_text=text, source="chat")
        return ChatResponse(
            intent="unknown", reply=reply, cards=[card], parsed=False, parse_json=None
        )


def _title_from(text: str) -> str:
    return " ".join(text.split())[:_TITLE_MAX].rstrip() or "Untitled task"


def _drop_unsaid_durations(tasks: list[ParsedTask], text: str) -> None:
    """ADR 0004: an estimate or title may only repeat a duration the user wrote."""
    videos = [
        p.quantity for t in tasks for p in t.parts if p.type.strip().casefold() == "video_watch"
    ]
    # shortcut: two tasks may both claim one stated duration; split by clause if the eval shows it
    for task in tasks:
        task.estimate_min = stated_estimate(task.estimate_min, text, videos)
        task.actual_min = stated_estimate(task.actual_min, text, videos)
        mentions = [d for d in find_durations(text) if d.minutes == task.estimate_min]
        if task.estimate_min == task.actual_min and len(mentions) < 2:
            task.estimate_min = None
        task.title = strip_unsaid(task.title, text) or _title_from(text)


def _system_prompt(
    categories: Sequence[Category],
    part_types: Sequence[PartType],
    corrections: Sequence[Correction],
) -> str:
    template = files("app.chat").joinpath("prompts", "parse_task.md").read_text(encoding="utf-8")
    prompt = template.replace("{{categories}}", "\n".join(f"- {c.name}" for c in categories))
    prompt = prompt.replace(
        "{{part_types}}", "\n".join(f"- {p.key} ({p.unit})" for p in part_types)
    )
    if not corrections:
        return prompt
    category_names = {c.id: c.name for c in categories}
    part_keys = {p.id: p.key for p in part_types}
    # In the system prompt, not as assistant turns: a corrected card is not the output schema.
    examples = "\n\n".join(
        _example(c.raw_text[:_EXAMPLE_MAX], c.corrected_json, category_names, part_keys)
        for c in corrections
    )
    return (
        f"{prompt}\n## The user's own fixes, newest first\n"
        "Learn the preferred values from these. Always answer in the output schema above.\n\n"
        f"{examples}\n"
    )


def _example(
    text: str,
    card: dict[str, Any],
    category_names: dict[str, str],
    part_keys: dict[str, str],
) -> str:
    fixed = _named(card, category_names, part_keys)
    # ADR 0004: an estimate typed on the card must not teach the model to invent one
    videos = [p["quantity"] for p in fixed["parts"] if p["type"] == "video_watch"]
    fixed["estimate_min"] = stated_estimate(fixed["estimate_min"], text, videos)
    return (
        f"Input: {json.dumps(text, ensure_ascii=False)}\n"
        f"Corrected: {json.dumps(fixed, ensure_ascii=False)}"
    )


def _named(
    card: dict[str, Any], category_names: dict[str, str], part_keys: dict[str, str]
) -> dict[str, Any]:
    """A stored card in the output schema's terms: names, not database ids."""
    parts = [
        {"type": part_keys.get(p.get("part_type_id"), "other"), "quantity": p.get("planned_qty")}
        for p in (card.get("parts") or [])[:_PARTS_MAX]
    ]
    return {
        "title": str(card.get("title") or "")[:_TITLE_MAX],
        "category": category_names.get(card.get("category_id") or ""),
        "estimate_min": card.get("estimate_min"),
        "familiarity": card.get("familiarity"),
        "tentative": card.get("tentative", False),
        "parts": parts,
    }


def _retro(card: TaskCreate, task: ParsedTask) -> RetroCard:
    shared = card.model_dump(include=set(RetroCard.model_fields))
    return RetroCard(**shared, active_min=task.actual_min)


def _card(
    task: ParsedTask, text: str, category_ids: dict[str, str], part_ids: dict[str, str]
) -> TaskCreate:
    return TaskCreate(
        title=task.title,
        raw_text=text,
        category_id=category_ids.get((task.category or "").strip().casefold()),
        estimate_min=task.estimate_min,
        tentative=task.tentative,
        familiarity=task.familiarity,
        source="chat",
        parts=[
            PartIn(
                part_type_id=part_ids.get(p.type.strip().casefold(), part_ids["other"]),
                planned_qty=p.quantity,
            )
            for p in task.parts
        ],
    )
