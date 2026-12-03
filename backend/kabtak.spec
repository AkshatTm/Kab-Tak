a = Analysis(
    ["sidecar.py"],
    pathex=["."],
    datas=[
        ("migrations/env.py", "migrations"),
        ("migrations/script.py.mako", "migrations"),
        ("migrations/versions/*.py", "migrations/versions"),
        ("../config/llm.toml", "config"),
        ("app/chat/prompts/*.md", "app/chat/prompts"),
    ],
    hiddenimports=["sqlalchemy.dialects.sqlite", "keyring.backends.Windows"],
    excludes=["tkinter", "pytest", "hypothesis", "mypy"],
)
pyz = PYZ(a.pure)
exe = EXE(
    pyz, a.scripts, [], exclude_binaries=True, name="kabtak-backend", console=True, upx=False
)
COLLECT(exe, a.binaries, a.datas, name="kabtak-backend", upx=False)
