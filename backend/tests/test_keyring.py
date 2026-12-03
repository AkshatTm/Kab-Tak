import logging

import pytest

from app.llm import config
from app.llm.config import ProviderKeys, vault_key

SECRET = "sk-very-secret"


def fake_vault(
    monkeypatch: pytest.MonkeyPatch, result: str | None | Exception
) -> list[tuple[str, str]]:
    calls: list[tuple[str, str]] = []

    class FakeVault:
        def get_password(self, service: str, username: str) -> str | None:
            calls.append((service, username))
            if isinstance(result, Exception):
                raise result
            return result

    monkeypatch.setattr("sys.platform", "win32")
    monkeypatch.setattr("keyring.backends.Windows.WinVaultKeyring", FakeVault)
    return calls


def test_vault_value_is_returned(monkeypatch: pytest.MonkeyPatch) -> None:
    calls = fake_vault(monkeypatch, SECRET)
    assert vault_key("GROQ_API_KEY") == SECRET
    assert calls == [("KabTak", "GROQ_API_KEY")]


def test_missing_entry_is_empty(monkeypatch: pytest.MonkeyPatch) -> None:
    fake_vault(monkeypatch, None)
    assert vault_key("GROQ_API_KEY") == ""


def test_broken_vault_is_empty_and_logs_only_the_type(
    monkeypatch: pytest.MonkeyPatch, caplog: pytest.LogCaptureFixture
) -> None:
    fake_vault(monkeypatch, OSError(f"cannot read {SECRET}"))
    with caplog.at_level(logging.WARNING):
        assert vault_key("GROQ_API_KEY") == ""
    assert "OSError" in caplog.text
    assert SECRET not in caplog.text


def test_env_wins_over_the_vault(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(config, "vault_key", lambda name: "from-vault")
    keys = ProviderKeys(_env_file=None, groq_api_key="from-env")
    assert keys.get("GROQ_API_KEY") == "from-env"


def test_vault_is_used_when_env_is_empty(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(config, "vault_key", lambda name: f" {name}-vault ")
    keys = ProviderKeys(_env_file=None, groq_api_key="  ")
    assert keys.get("GROQ_API_KEY") == "GROQ_API_KEY-vault"
