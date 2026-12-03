import pytest

from app import paths
from app.main import create_app
from app.settings import Settings


def test_release_build_refuses_the_fake_llm(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(paths, "FROZEN", True)
    with pytest.raises(RuntimeError, match="KABTAK_LLM_FAKE"):
        create_app(Settings(_env_file=None, token="t", llm_fake=True))


def test_release_build_without_the_fake_llm_builds(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(paths, "FROZEN", True)
    create_app(Settings(_env_file=None, token="t", llm_fake=False))


def test_source_root_holds_the_llm_config() -> None:
    assert (paths.ROOT / "config" / "llm.toml").is_file()
