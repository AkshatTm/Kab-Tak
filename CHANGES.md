# CHANGES (spec change log)

One entry per change to SPEC.md: what changed and why. Newest first.

## 2026-12-23 — S11: ship for others
- SPEC §1.5: F15 says when onboarding opens and what it requires; new F17 (in-app updates).
- SPEC §2.2: release row. §3.3: `GET /settings` returns key status, `PUT /settings` saves keys and adds a category.
- The installer stays unsigned (owner decision).

## 2026-12-23 — S8: insights
- SPEC §3.3: `GET /insights` response, default range and which tasks each figure counts. Per-category bias and the model figures leave out categories in observation.
- UI font: Schibsted Grotesk, bundled, with the old system fonts as fallback (owner choice).

## 2026-12-23 — Rust backend
- SPEC §2.1–§2.3: the Python sidecar is replaced by a Rust backend inside the Tauri process (ADR 0006, owner's request: Rust and TypeScript only). No handshake, restart schedule or PyInstaller bundle; a startup failure is shown in the UI.
- SPEC §2.2: `openapi.json` is the hand-edited contract the server is tested against.
- SPEC §2.4, §3.1, §3.2, §3.4: prompt path and library names. The HTTP API, data and model maths are unchanged.

## 2026-12-23 — S10: retro log, idle detection, export
- SPEC §2.4: `retro_log` is handled with a card. §3.3: `POST /tasks/retro` body, `pause` takes `idle`, `GET /settings` returns the idle threshold.
- SPEC §1.5 F16, §3.1: `idle_after_min` setting (default 10).

## 2026-12-23 — S9: plan check
- SPEC §2.4: `plan_check` lists the tasks and opens the Plan screen.
- SPEC §3.3: request and response of `POST /plan/check`.
- SPEC §3.1/§3.4: `transition_buffer_min`; observation categories count at the user's own guess so no calibrated number leaks; drop rule; plan checks are not stored.

## 2026-12-23 — S7: content rates, blend and backtest
- SPEC §3.4: defined Level B training rows, activation and clipping, the Level C weight and range fallback, and what the backtest counts as "before".
- SPEC §3.4: one row per available level, only C (else A) shown; a change of parts predicts again.
- SPEC §3.3: `GET /calibration` gains `rates`; `reveal` gains `model_level`.
- SPEC §2.2: removed `statsmodels` (unused).

## 2026-12-23 — S6: guess-first reveal
- SPEC §3.3/§3.4: `POST /tasks` answers with `reveal` in prediction mode; `shown` is true only then.
- SPEC §3.4: the range always contains the point, so `model_version` is now `levelA-v2`.

## 2026-12-23 — S5.5: Astryx design system
- SPEC §2.2: the UI is built on Astryx instead of Tailwind (owner's request); a light theme joins the dark one.

## 2026-12-04 — S5: observation dashboard and shadow Level A
- SPEC §1.5 F6, §3.3: pause and stop that would count an unanswered long gap answer 422.
- SPEC §3.3: removed `POST /predict` (predictions are made inside task creation, D9); described `GET /calibration`.
- SPEC §3.1: four optional calibration settings.
- SPEC §3.4: Level A training rows, residuals and quantiles; when predictions are stored, `model_version = levelA-v1`, `shown` false, a failed prediction never blocks a save. No migration: `predictions.model_version` already existed.
- D9 widened: a category change before the first start also predicts again.
- SPEC §3.3: `keep-going` takes `answers_recovery`; Esc on an outcome prompt no longer answers "Were you still working?".

## 2026-12-03 — S4: desktop shell
- SPEC §2.1: one-folder backend started by the shell; handshake, stdin lifetime, restart rule, hide to tray.
- SPEC §2.2: keys come from the environment, else Windows Credential Manager (read side of D17 moved from S11).
- SPEC §2.4: a stop request is saved; Esc means keep going.
- SPEC §1.5 F6: also asks after a sleep; the suggestion is the last heartbeat.
- SPEC §3.1: settings `last_seen_at`, `activity_gap`; events `stop_requested`, `stop_kept`. No migration.
- SPEC §3.3: `request-stop`, `keep-going`, `recovery`, `recovered`, `stop_requested_at`.

## 2026-12-03 — S3: chat-driven timer
- SPEC §2.4: command words, whole-message rule, which task each command acts on, undo (newest timer event, once; not a stop).
- SPEC §3.3: `POST /chat` command fields, `POST /chat/outcome`, `GET /tasks/current`, `client_key` on `POST /tasks`.
- SPEC §3.1: `tasks.client_key` (migration 0002).

## 2026-11-27 — S2 review fixes
- SPEC §2.3: added the whole-request deadline (`deadline_s`).
- SPEC §3.2: the ADR 0004 code guard now matches the estimate's value against durations in the user's text (was: any digit or time word passed), and covers titles and correction examples.

## 2026-11-25 — S2 chat contract
- SPEC §3.3: `/chat` returns `cards[]` (task bodies) with `parsed` and `parse_json`; added `POST /corrections`.
- SPEC §2.4/§3.2: intents handled in S2; ADR 0004 code guard on `estimate_min`.

## 2026-11-22 — S1 data core
- SPEC §3.1: `active_min`/`wall_min` are float minutes; settings keys `day_starts_at`, `installed_at`.
- SPEC §3.3: added `GET /categories`, `GET /part-types`; optional `at` on pause/stop; 409 body on start/resume; stop legal from paused.
- SPEC §2.1: backup before upgrade, failed migration stops the app (D2).

## 2026-11-22 — S0 doc fixes
- ADR 0001: data path is `%APPDATA%\KabTak\data.db` (was the old project name); added the `KABTAK_DB_URL` override (D1).
- SPEC §3.3: auth header is `X-KabTak-Token`; CORS origins listed (D12).
- Removed MASTER_PROMPT.md (its job is done).

## 2026-11-22 — Initial spec
- Created SPEC.md, ROADMAP.md, ADRs 0001–0005 from the discovery chat.
- Key choices: chat-first capture, 7-day observation mode with shadow predictions, SQLite, Groq → Cerebras → Gemini, Tauri + Python sidecar, Sonnet-default build.

## 2026-11-22 — Renamed project
- "Time Calibrator" renamed to **Kab Tak** (repo: AkshatTm/Kab-Tak).
