# ADR 0006 — Rust backend inside the Tauri process

**Status:** Accepted · 2026-12-23 · Supersedes [ADR 0003](0003-tauri-python-sidecar.md)

## Context
The project had three languages: Python for the backend, Rust for the shell and TypeScript for the UI.
The owner asked for two. The Python backend also had to be bundled with PyInstaller and supervised as a
second process.

## Decision
- The backend is the Rust crate `kabtak-backend` (`backend/`): axum, tokio, rusqlite with bundled SQLite.
- Tauri runs it in its own process, on `127.0.0.1`, on a free port, with a per-launch token. The HTTP API,
  token header and CORS rules are unchanged.
- `kabtak-dev` is the standalone server for development and browser tests. Only it has the fake LLM.
- Existing databases keep working: the same schema and `alembic_version` table, read by a small migrator
  over SQL files in `backend/migrations/`. This amends ADR 0001's "SQLModel with Alembic".
- API keys are read from the environment, then Windows Credential Manager (targets `KabTak` and
  `NAME@KabTak`), so keys stored by the old `keyring` command still work. This amends ADR 0002.
- The Python backend's behaviour is frozen as test data in `backend/tests/golden/`.

## Consequences
- No sidecar to build, ship, restart or kill. The installer removes the old `kabtak-backend` folder.
- A crash in the backend is a crash in the app; there is no restart.
- NNLS and the random generator are our own code. Seeded plan checks and synthetic backtests give
  different numbers than before.
- The golden data cannot be regenerated; a deliberate behaviour change edits the affected entries.
