"""Timer command words, handled without an LLM call (SPEC 1.6 #4, 2.4)."""

from typing import Literal, get_args

Command = Literal["start", "pause", "resume", "done", "stuck", "partly", "undo", "today"]

_WORDS: dict[Command, tuple[str, ...]] = {
    "start": ("shuru", "शुरू"),
    "pause": ("break", "ruko", "रुको"),
    "resume": ("back",),
    "done": ("stop", "ho gaya", "hogaya", "हो गया"),
}
_COMMANDS: dict[str, Command] = {c: c for c in get_args(Command)} | {
    word: command for command, words in _WORDS.items() for word in words
}
_PUNCTUATION = str.maketrans("", "", ".,!?।")


def match(text: str) -> Command | None:
    """Only a message that is the command word and nothing else."""
    return _COMMANDS.get(" ".join(text.translate(_PUNCTUATION).split()).casefold())
