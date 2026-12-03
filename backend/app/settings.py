import os
from pathlib import Path

from pydantic_settings import BaseSettings, SettingsConfigDict

from app.paths import ENV_FILE


def default_db_url() -> str:
    # D1: %APPDATA%\KabTak\data.db; shortcut: non-Windows falls back to ~/.kabtak
    base = Path(os.environ.get("APPDATA") or Path.home() / ".kabtak")
    return f"sqlite:///{(base / 'KabTak' / 'data.db').as_posix()}"


class Settings(BaseSettings):
    model_config = SettingsConfigDict(
        env_prefix="KABTAK_",
        env_file=ENV_FILE,
        extra="ignore",
    )

    token: str = ""  # empty token rejects every request
    db_url: str = ""

    llm_fake: bool = False  # KABTAK_LLM_FAKE: canned answers for the browser tests

    def resolved_db_url(self) -> str:
        return self.db_url or default_db_url()
