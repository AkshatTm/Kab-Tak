import pytest

from app.chat.fastpath import match

WORDS = {
    "start": ["start", "START", "Start.", "shuru", "शुरू"],
    "pause": ["break", "Break!", "pause", "ruko", "रुको"],
    "resume": ["back", "  back. ", "resume"],
    "done": ["done", "Done!", "stop", "ho gaya", "HO  GAYA", "hogaya", "हो गया।"],
    "stuck": ["stuck", "Stuck?"],
    "partly": ["partly"],
    "undo": ["undo", "Undo,"],
    "today": ["today"],
}


@pytest.mark.parametrize(("text", "command"), [(t, c) for c, ts in WORDS.items() for t in ts])
def test_command_words(text: str, command: str) -> None:
    assert match(text) == command


@pytest.mark.parametrize(
    "text",
    [
        "start video 2, 30 min",
        "30 min break",
        "I'm done with graphs, 40 min guess",
        "",
        "...",
        "start start",
        "startt",
    ],
)
def test_anything_longer_is_not_a_command(text: str) -> None:
    assert match(text) is None
