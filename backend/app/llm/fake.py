"""A deterministic stand-in for the LLM chain, for the browser tests (KABTAK_LLM_FAKE=1).

shortcut: test-only; S4 must refuse the flag in release builds.
"""

import re
from typing import Any, TypeVar

from pydantic import BaseModel

from app.chat.schema import OutcomeParse

T = TypeVar("T", bound=BaseModel)


class FakeLlm:
    def complete_json(self, messages: list[dict[str, str]], schema: type[T]) -> T | None:
        text = messages[-1]["content"]
        answer: dict[str, Any]
        stated = re.search(r"(\d+)\s*min", text)
        if schema.__name__ == OutcomeParse.__name__:
            answer = {"parts": [{"index": 0, "completed_qty": 1}]}
        elif stated and text.startswith("I did "):
            title = text.removeprefix("I did ").split(" for ")[0]
            answer = {
                "intent": "retro_log",
                "task": {"title": title, "category": "DSA", "actual_min": int(stated[1])},
            }
        elif text.lower().startswith("plan "):
            listed = [
                {"title": title.strip(), "category": "DSA", "estimate_min": int(minutes)}
                for title, minutes in re.findall(r"([^,:]+?)\s+(\d+)\s*min", text[5:])
            ]
            answer = {"intent": "plan_check", "task": listed[0], "extra_tasks": listed[1:]}
        elif stated:
            answer = {
                "intent": "create_task",
                "task": {
                    "title": text.split(",")[0],
                    "category": "DSA",
                    "estimate_min": int(stated[1]),
                    "parts": [{"type": "practice_problem", "quantity": 2}],
                },
            }
        else:
            answer = {"intent": "unknown"}
        return schema.model_validate(answer)
