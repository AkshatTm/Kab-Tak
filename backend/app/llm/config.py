import logging
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

from pydantic import SecretStr
from pydantic_settings import BaseSettings, SettingsConfigDict

from app.paths import ENV_FILE, ROOT


@dataclass(frozen=True)
class ProviderConfig:
    name: str
    base_url: str
    model: str
    key_env: str


@dataclass(frozen=True)
class LlmConfig:
    timeout_s: float  # per request
    deadline_s: float  # for the whole chain, repairs included
    providers: tuple[ProviderConfig, ...]  # fallback order (ADR 0002)


def load_config(path: Path | None = None) -> LlmConfig:
    data = tomllib.loads((path or ROOT / "config" / "llm.toml").read_text(encoding="utf-8"))
    providers = tuple(ProviderConfig(**p) for p in data["providers"])
    return LlmConfig(data["timeout_s"], data["deadline_s"], providers)


def vault_key(name: str) -> str:
    if sys.platform != "win32":
        return ""
    try:
        from keyring.backends.Windows import WinVaultKeyring

        return WinVaultKeyring().get_password("KabTak", name) or ""
    except Exception as exc:
        logging.getLogger(__name__).warning("credential manager: %s", type(exc).__name__)
        return ""


class ProviderKeys(BaseSettings):
    model_config = SettingsConfigDict(env_file=ENV_FILE, env_ignore_empty=True, extra="ignore")

    groq_api_key: SecretStr = SecretStr("")
    cerebras_api_key: SecretStr = SecretStr("")
    gemini_api_key: SecretStr = SecretStr("")

    def get(self, key_env: str) -> str:
        key: SecretStr = getattr(self, key_env.lower())
        return key.get_secret_value().strip() or vault_key(key_env).strip()
