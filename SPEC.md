# Kab Tak — SPEC (living spec, single source of truth)

> Phase 1 of a 4-phase series (Kab Tak → Brain Dump → Nudge/Initiator → AI Body Double).
> Edit this file when the product changes and add an entry to `CHANGES.md`. Never create a parallel spec.

---

## 1. Product

### 1.1 Problem
Time blindness: I estimate 20 minutes, the task takes 50, and the day collapses. To-do apps trust my
estimates. This app assumes my estimates are wrong **in a consistent, measurable way** and learns the
correction from my own history.

### 1.2 Users
- **Primary:** me (Akshat), a CSE student on Windows, logging study work (DSA lectures, coding practice,
  theory subjects, assignments, project coding).
- **Later:** anyone who installs the app on Windows and brings their own free API key.

### 1.3 Core loop
1. **Tell it the task in chat**, in plain words, including my own time guess.
   > "Video 2, 30 min left on backtracking. Then handwrite both problem codes, then implement them on
   > laptop. I think 1.5 hours."
2. The app shows a **task card** it parsed from the message: title, category, parts with quantities,
   my estimate. I confirm or correct it in one click.
3. **"start"** starts the timer. **"break" / "back"** pause and resume. **"done"** stops it.
4. On stop, one tap: **Done / Partly / Stuck**. For *Partly* I can say what got finished
   ("only implemented one") and the parts' completed quantities are updated.
5. The app stores estimate vs actual, and (after the observation period) shows a calibrated prediction.

### 1.4 Two modes
| Mode | When | What the user sees |
|---|---|---|
| **Observation** | First 7 days after install (default), and any category with < 5 completed tasks | Estimate vs actual only. No predictions shown. Predictions are still computed and stored silently ("shadow mode") so accuracy can be evaluated later |
| **Prediction** | After 7 days, per category that has ≥ 5 completed tasks | After I type my guess, the app reveals: "Likely 2h 20m (2h–2h 50m)" plus my last 5 similar tasks |

Both thresholds live in settings. The UI shows per-category progress: "Learning DSA (3/5)".

### 1.5 Features (Phase 1 scope)
- **F1 Chat capture** — natural-language task creation and timer control.
- **F2 Task card** — parsed, editable, confirm before saving.
- **F3 Timer** — start / pause / resume / stop, wall time and active time, survives app restart.
- **F4 Outcome** — Done / Partly / Stuck, with completed-quantity updates for Partly.
- **F5 Overrun check-in** — when my estimate runs out: "Still on it?" (keep going / done / stuck). Timer keeps counting.
- **F6 Forgotten timer recovery** (until the question is answered after a gap longer than 5 minutes, pause and stop that would count the gap are refused) — if a timer was running across a gap in backend activity (a sleep, a shutdown or a crash, on launch or after waking): "Were you still working? Stop at ___". The suggested time is the last backend heartbeat before the gap and stays editable. A window hidden in the tray is not a gap.
- **F7 Retro log** — "I did CN unit 1 for about 40 min" → logged with `source=retro` and lower weight.
- **F8 Today view** — list of tasks with guess vs actual and ratio.
- **F9 Calibration** — category multipliers (Level A), content rates (Level B), blend + range (Level C).
- **F10 Guess-first reveal** — prediction is shown only *after* my own estimate is entered.
- **F11 Insights** — per-category bias, my raw-guess error trend, interval coverage, model vs gut.
- **F12 Plan check** — paste a list of tasks with guesses → realistic total, chance it fits in available hours, what to drop.
- **F13 Mini timer** — small always-on-top window with time used vs my guess.
- **F14 Export** — all data as JSON and CSV.
- **F15 Onboarding** — first-run setup for other users: API keys, category list, observation explanation. It opens only when no provider key is configured and needs one key to finish (the key is not checked over the network, so this works offline); if Windows refuses to store it, the user may continue without one. Keys and categories stay editable on the Settings tab.
- **F17 Updates** — at launch the installed app asks GitHub for a newer release. A failed check is silent. Nothing is downloaded or installed until the user presses *Install and restart*; the download's signature is verified against the key built into the app.
- **F16 Idle detection** — after N minutes of no keyboard/mouse input with a timer running: keep / discard / split (only while the app runs on Windows; a stretch that spans a sleep is left to F6).

### 1.6 Product rules (non-negotiable)
1. **Guess first, then reveal.** Never show a prediction before the user's own estimate is captured.
2. **The LLM never predicts duration.** It only converts chat into structured data. All numbers come from the user's own history.
3. **Every shown or shadow prediction is stored at the moment it is made**, with model version, so evaluation is honest.
4. **Logging must take seconds.** Simple commands ("start", "break", "back", "done") are handled without an LLM call.
5. **Tentative items** ("maybe I'll start video 3") are stored as tentative and never count toward a plan until started.
6. Tone is neutral and kind. No streaks, no shame language.

---

## 2. Architecture

### 2.1 Overview
```
┌──────────────────────── Tauri 2 app (Windows) ────────────────────────┐
│  React + Vite + TS UI  (chat, task card, today, insights, settings)   │
│  Rust shell: tray, mini-timer window, notifications, idle detection   │
│                                                                       │
│  Rust backend (crate `kabtak-backend`, axum), in the same process     │
│    api/        routes                                                 │
│    chat/       fast-path command parser + LLM parser                  │
│    llm/        provider chain: Groq → Cerebras → Gemini               │
│    timer/      session state machine, recovery                        │
│    calib/      Level A / B / C models, backtest, metrics              │
│    plan/       Monte Carlo plan check                                 │
│    db/         rusqlite + SQL migrations, SQLite file in %APPDATA%    │
└───────────────────────────────────────────────────────────────────────┘
      UI → backend: HTTP on 127.0.0.1:<random free port>, per-launch token
```
- During development the UI runs in the browser (`vite dev`) against the `kabtak-dev` binary, which also reads the repo's `.env`. `tauri dev` uses that server too.
- Before a migration of an existing database at startup, `data.db` is copied to `data.db.bak-<current-revision>` (an existing backup is never overwritten); a failed migration or an unknown revision stops the backend and leaves the file untouched.
- In release, the shell starts the backend inside its own process and stops it on exit.
  - The backend binds port 0; the shell hands the port and a per-launch token to the UI with `get_backend_info`.
  - If the backend cannot start, the UI shows the reason.
  - The X button hides the app to the tray (told once with a notification). Quit is in the tray menu. A second launch focuses the first.
- The backend is the long-term "time data core". Later phases (Telegram bot, Rust daemon, agent/MCP)
  talk to the same API.

### 2.2 Stack
| Layer | Choice |
|---|---|
| Desktop | Tauri 2, Windows only |
| UI | React 19, Vite, TypeScript, Astryx (`@astryxdesign/core`) with the Kab Tak theme (dark default, light), Recharts |
| Backend | Rust: axum, tokio, rusqlite (bundled SQLite), serde, ureq |
| DB | SQLite (WAL mode), Postgres-safe schema (UUID text keys, UTC timestamps, no SQLite-only types) |
| LLM | OpenAI-compatible HTTP client; Groq → Cerebras → Gemini (AI Studio) fallback chain |
| Modelling | own Lawson–Hanson NNLS and seeded random generator |
| Secrets | Environment (`.env` in dev), else Windows Credential Manager (service `KabTak`). The installed app reads no `.env` |
| Tests | cargo test, proptest, Playwright; Vitest for UI units |
| Release | Unsigned NSIS installer; a `v*` tag builds it and publishes a GitHub Release with signed updater files and `latest.json` |
| Lint | cargo clippy (Rust); eslint, tsc (UI) |
| CI | GitHub Actions on `windows-latest` |

The API contract is `ui/src/api/openapi.json`: it is edited by hand with the route it describes, the backend's tests check the server against it, and `npm run gen:api` generates the TypeScript types from it.

### 2.3 LLM provider chain
- Order: **Groq (primary) → Cerebras → Gemini**. Move to the next provider on 429, 5xx, timeout (8 s), or
  invalid JSON after one repair retry.
- One chat request also has an overall deadline (`deadline_s`, 12 s): after it, no further provider or
  repair call is made, and each request waits at most for the time left.
- All providers are called through the OpenAI-compatible chat-completions format; base URL, model id and
  key come from config.
- Default model ids are in `config/llm.toml` and **must be verified against each provider's current docs
  when implementing** (model lists change).
- Request JSON output; validate it against the expected schema. On validation failure: one retry that includes the
  validation error, then fall through to the next provider.
- Every call is logged to `llm_calls` (provider, model, latency, ok/error, token counts). No silent failures.
- If all providers fail: show "Couldn't understand that — fill the card manually" with an empty editable card.

### 2.4 Chat pipeline
1. **Fast path (no LLM):** the **whole message** is one command word (case- and punctuation-insensitive):
   `start|shuru|शुरू`, `break|pause|ruko|रुको`, `back|resume`, `done|stop|ho gaya|hogaya|हो गया`,
   `stuck`, `partly`, `undo`, `today`.
   - `start` takes the newest `ready` task. If another task is running, the user picks *pause it and start*
     or *stop it first* (the normal outcome step).
   - `break`, `done`, `stuck`, `partly` act on the running task, else the most recently paused one;
     `back` resumes the most recently paused one and the reply names it.
   - `done`, `stuck`, `partly` stop the task only once the outcome is known, with `at` = the moment the
     command was typed. That moment is saved as a `stop_requested` event, so a restart keeps it and the
     running banner offers *Finish stopping*. Esc on the outcome question means keep going.
   - `undo` reverses the newest timer event of any task, once. A stop cannot be undone.
2. **LLM path:** everything else goes to the parser with the system prompt in `backend/prompts/parse_task.md`,
   the list of categories and part types, and up to 10 recent correction examples (few-shot from the user's own fixes).
3. Output is an **intent**: `create_task | update_task | stop_with_outcome | retro_log | plan_check | question | unknown`.
`create_task`, `question`, `unknown`, `retro_log` (a card for finished work: time taken, and optionally the guess made beforehand, both only if the user wrote them) and `plan_check` are handled; the other intents are recognised and answered "not available yet". For `plan_check` the parser lists the tasks with the user's own guesses; nothing is saved and the list opens on the Plan screen, where the user enters the available time.
4. Anything that creates or changes data is shown as a card and needs confirmation (except fast-path timer commands).

### 2.5 Timer state machine
`draft → ready → running ⇄ paused → stopped`. Stop is legal from `running` or `paused`. Only one task can be `running` at a time; starting a second one
asks to pause or stop the first. Each running stretch is a `session` row. Active time = Σ sessions; wall time =
stop − first start.

---

## 3. Data & API contract

### 3.1 Tables
| Table | Key columns |
|---|---|
| `categories` | id, name (unique), parent_id (nullable, for subcategories), created_at |
| `part_types` | id, key (e.g. `video_watch`), unit (`content_min`, `problems`, `units`, `pages`, `items`), label |
| `tasks` | id, title, raw_text, category_id, estimate_min, status, outcome (`done/partly/stuck/null`), tentative (bool), familiarity (`new/familiar/null`), source (`chat/retro/manual`), created_at, started_at, stopped_at, active_min, wall_min (both float minutes), client_key (unique, nullable) |
| `task_parts` | id, task_id, part_type_id, planned_qty, completed_qty, order |
| `sessions` | id, task_id, start_at, end_at (nullable while running), end_reason (`pause/stop/idle/recovered`) |
| `predictions` | id, task_id, model_level (`A/B/C`), model_version, point_min, low_min, high_min, shown (bool), created_at |
| `corrections` | id, raw_text, llm_output_json, corrected_json, created_at — used as few-shot examples |
| `llm_calls` | id, provider, model, latency_ms, ok, error, prompt_tokens, completion_tokens, created_at |
| `settings` | key, value_json. Keys so far: `day_starts_at` (`"04:00"`), `installed_at` (UTC ISO, written at first DB init), `last_seen_at` (heartbeat, once a minute), `activity_gap` (`{from, to}` of the gap still to be answered), and, optional with a default in code, `observation_days` (7), `observation_min_done` (5), `shrinkage_k` (3), `half_life_days` (21), `transition_buffer_min` (5), `idle_after_min` (10, 0 turns idle detection off) |
| `events` | id, task_id (nullable), type, payload_json, created_at — append-only audit log. Includes `stop_requested` (`{at}`) and `stop_kept` |

Seed part types: `video_watch (content_min)`, `read_theory (units|pages)`, `handwrite_code (problems)`,
`implement_code (problems)`, `practice_problem (problems)`, `notes (pages)`, `assignment (items)`,
`project_coding (items)`, `other (items)`.
Seed categories: `DSA`, `Theory subject`, `Assignment`, `Project coding`, `Admin`.

### 3.2 LLM parse schema
```json
{
  "intent": "create_task",
  "task": {
    "title": "Backtracking – Video 2 finish + 2 problems",
    "category": "DSA",
    "estimate_min": 90,
    "familiarity": "new",
    "tentative": false,
    "parts": [
      {"type": "video_watch",    "quantity": 30, "unit": "content_min"},
      {"type": "handwrite_code", "quantity": 2,  "unit": "problems"},
      {"type": "implement_code", "quantity": 2,  "unit": "problems"}
    ]
  },
  "extra_tasks": [],
  "confidence": 0.86,
  "clarifying_question": null
}
```
- `estimate_min` is null if the user gave no guess → the card asks for one (it is required to start).
- Multiple tasks in one message go into `extra_tasks`; tentative ones are flagged.
- `clarifying_question` is used only when a required field is missing.
- Code guard (ADR 0004): durations are parsed from the user's text (English, Hinglish, Devanagari). `estimate_min` is kept only if it equals one of them and that mention is not just a video's length; otherwise it is null. Titles lose durations the user did not write, and correction examples sent to the LLM show an estimate only under the same rule.

### 3.3 REST API (all JSON, prefix `/api`)
| Method & path | Purpose |
|---|---|
| `GET /health` | liveness + DB + version |
| `POST /chat` | `{text}` → `{intent, reply, cards[], parsed, parse_json}`; each card is a valid `POST /tasks` body. A command word answers `intent="command"` plus `command`, `task`, `needs` (`outcome` / `resolve_running`), `preset`, `running_task`, `stop_at` |
| `POST /chat/outcome` | `{task_id, text}` → `{reply, parsed, parts: [{part_id, completed_qty}]}` for the *Partly* card; saves nothing |
| `POST /corrections` | `{raw_text, llm_output_json, corrected_json}`, sent when a card was edited before confirm |
| `POST /tasks` | create from confirmed card. Optional `client_key`: a retry with the same key returns the same task (updated if it has not been started) |
| `PATCH /tasks/{id}` | edit fields / parts |
| `POST /tasks/{id}/start` · `/pause` · `/resume` | timer control. `start`/`resume` return 409 `{detail, running_task_id}` when another task is running. `pause` takes optional `{at, idle}`; `idle` sets the session's end reason |
| `POST /tasks/{id}/stop` | `{outcome, completed_parts?, at?, recovered?}` (legal from running or paused); `recovered` marks the session's end reason |
| `POST /tasks/{id}/request-stop` | optional `{at}`: remember when the user asked to stop; the timer keeps running until the outcome is given |
| `POST /tasks/{id}/keep-going` | `{answers_recovery}` (default true): withdraw a pending stop request and, when true, answer the recovery question with "still working". Esc on an outcome prompt sends false |
| `GET /tasks/recovery` | `null`, or `{task, suggested_at, reason, gap_end, long_gap}` for a timer that ran across a gap. Task bodies carry `stop_requested_at` |
| `GET /categories` · `GET /part-types` | seeded lookup lists (ids needed to create tasks) |
| `POST /tasks/retro` | log finished work: `{title, active_min, category_id?, estimate_min?, outcome, parts, client_key?}`; `source=retro`, `status=stopped`, no sessions, no prediction |
| `GET /tasks?date=YYYY-MM-DD` | today/any day view |
| `GET /tasks/current` | the running task, else the most recently paused one; `closed_min` + `open_session_start` give elapsed time |
| `GET /tasks/running` | current running task (for recovery + mini timer) |
| `GET /calibration` | `{min_done, observing_until, categories[]}`; each category has `category_id, name, done_count, mode` (`observation`/`prediction`), `multiplier` (null in observation) `recent` (its newest 5 finished tasks: `task_id, title, estimate_min, active_min`) and `rates` (`{setup_min, parts: [{label, unit, min_per_unit}]}`, parts sorted by label; null in observation or when Level B is inactive; a rate or setup under 0.05 min is omitted, `setup_min` becoming null) |
| `GET /insights?range=7d|30d|all` | `{range, window, categories[], trend[], model}` (default `all`; the range is on the stop time). `categories`: `{category_id, name, count, median_r}`, only categories in prediction mode. `trend`: `{at, error}`, the median \|r\| of the last `window` (10) guesses up to each task, all categories, reaching back before the range. `model`: `{count, coverage, gut_error, model_error, improvement}` over evaluated tasks of prediction-mode categories that have a stored prediction: the newest A or C row saved before the first start (C wins), shown or not; all null when `count` is 0 |
| `POST /plan/check` | `{tasks: [{estimate_min, category_id?, tentative?, low_priority?}], available_min}` → `{median_min, p80_min, p_fit, buffer_min, face_value, drop, after}`; `face_value` and `drop` are positions in `tasks`, `after` is the totals without the dropped tasks. Saves nothing |
| `GET /export?format=json|csv` | full export |
| `GET /settings` | `{idle_after_min, keys}`; `keys` is `{provider: configured}`, never a key |
| `PUT /settings` | `{keys?: {provider: key}, new_category?}` → the same body as `GET`. Keys (printable ASCII, up to 512 characters) go to Windows Credential Manager and take effect without restart; a key set in the environment still wins. A category name is up to 60 characters and unique ignoring case. Thresholds are not editable yet |

Auth: the Tauri shell passes a random per-launch token; the backend rejects requests without it and binds to 127.0.0.1 only. The token travels in the `X-KabTak-Token` header on every `/api/*` request. CORS allows only `http://localhost:5173` (dev) and `http://tauri.localhost` (release).

### 3.4 Calibration model
Notation: `E` = user estimate (min), `A` = actual active minutes, `r = ln(A / E)`.

**Training data rules**
- Use tasks with outcome `done`. Use `partly` only in Level B and only if completed quantities are known.
- Exclude `stuck` from fitting (actual time is a lower bound — censored). Keep them for later survival modelling.
- `source=retro` gets weight 0.5. Recency weight `w = 0.5 ** (age_days / half_life)`, `half_life = 21` (setting).
- Clip `r` to [ln(0.2), ln(5)] before fitting to limit outliers.

**Level A — category multiplier (empirical-Bayes shrinkage)**
- Global bias `b_g` = weighted mean of `r` across all categories (prior `ln(1.5)` when there is no data).
- Category bias `b_c = (Σw·r_c + k·b_g) / (Σw + k)`, `k = 3` (setting).
- Point prediction `P_A = E · exp(b_c)`.
- Interval: weighted 10th/90th percentiles of residuals `r − b_c` (category residuals pooled with global
  residuals when the category has < 15 samples) → `[E·exp(b_c+q10), E·exp(b_c+q90)]`.

**Level A details**
- Training rows: outcome `done`, active minutes above zero, an estimate. A row without a category counts toward the global bias only.
- The range is widened when needed so that it always contains the point.
- Residuals are each row's `r` minus its own category's bias. A weighted quantile is the smallest value whose cumulative weight reaches that share of the total. With no rows the range is the point itself.

**Stored predictions**
- A prediction is made when a task with an estimate is created, and again when the estimate, the category or the parts change before the first start. Rows are appended, never changed. Retro logs get none.
- Each save writes one row per available level with the same `created_at`, in one transaction: always A; B and C only when B can predict the task.
- `model_version` names the formula that made the row: `levelA-v2`, `levelB-v1`, `levelC-v1`. A changed formula gets a new value; changing A or B also changes C.
- `shown` is true only when the row is returned to the screen: the task has a category that is in prediction mode. At most one row of a save is shown, C if it exists, else A; B never is. `POST /tasks` then answers with `reveal` (point, range, `model_level`, finished-task count, last 5 similar tasks); it is null otherwise and no other route carries a prediction.
- Prediction runs after the task is saved. If it fails, the error is logged, no row is written and the save stands.

**Level B — content rates (activates when tasks-with-parts ≥ 3 × number of active part types in a category)**
- Model: `A ≈ c₀ + Σ_k rate_k · qty_k`, solved with weighted non-negative least squares (Lawson–Hanson
  on √w-scaled rows). `c₀` = per-task setup overhead.
- Uses `completed_qty` when present, otherwise `planned_qty` for `done` tasks.
- Output example: "1 content-min of lecture ≈ 1.8 min; handwrite 1 problem ≈ 15 min".
- Training rows: same category, total quantity above zero, active minutes above zero, an estimate. `partly` counts only if every part has `completed_qty`. Parts of one type are summed.
- The target is `E·exp(clipped r)` for `done` and the raw active minutes for `partly`, whose guess covered more work than was done.
- Active when rows ≥ 3 × distinct part types in those rows. It predicts a task only if the task has parts, every type was seen in those rows and the sum is above zero. The point is clipped to `[E/5, 5E]`.
- A new task is predicted from planned quantities. If the solver gives up, Level B is unavailable and Level A is still stored.

**Level C — blend + range**
- Blend in log space: `ln P = α·ln P_A + (1−α)·ln P_B`, with `α` set by inverse variance of each level's
  walk-forward log error over the last 30 eligible tasks.
- Range from the empirical quantiles of the blended model's walk-forward residuals.
- Pairs are evaluated tasks of the same category for which both A and B had a forecast, newest 30 by stop time. With `v = (Σe² + 5·ln(1.5)²) / (n + 5)` for each level, `α = v_B / (v_A + v_B)`, so it starts at 0.5. Errors are `r` against the prediction, clipped like `r`.
- The ranges of B and C are the 10th and 90th percentiles of that level's own pair errors with equal weights; under 10 pairs they borrow A's `low/point` and `high/point`. Every range contains its point.
- Without Level B, C equals A and no C row is stored. The app walks the category's last 60 evaluated tasks that have parts, with the same code as the backtest.

**Evaluation (walk-forward, no leakage)**
- For each task in time order, predict using only tasks completed before it: stopped at or before the moment the task was created, with ages measured from that moment.
- Evaluated tasks are `done`, not retro, with a guess and active minutes above zero. Retro logs still train at half weight.
- Metrics: median |r| of the user's raw guess (gut error), median |ln(A/P)| of the model, bias (median r),
  80%-interval coverage, model-vs-gut improvement %.
- `predictions` table is the record of what was actually predicted at the time; backtests recompute separately.

**Plan check (Monte Carlo)**
- For each task: sample 2,000 values of `P · exp(ε)` with ε drawn from that category's residuals.
- Add a transition buffer per task switch (setting, default 5 min).
- Output: median and 80th-percentile total, `P(total ≤ available)`, and a drop suggestion ranked by
  (low priority, widest interval).
- ε and `P` come from Level A; draws are seeded, so the same input gives the same answer. Tentative tasks are excluded. The buffer is counted n − 1 times.
- Observation mode (§1.4): a task whose category is in observation, or that has no category, is counted at the user's own guess with no spread, and the screen says which. No calibrated number is used for it.
- Drop suggestion: only when P(fit) < 80%. Tasks leave in rank order (equal widths: longest first) until it reaches 80% or one task is left; none is suggested if the chance does not improve.
- Plan checks are aggregates with no task, so no `predictions` row is stored.

---

## 4. Non-goals (Phase 1)
- No calendar sync, no scheduling into time slots (Phase 2).
- No Telegram bot, no voice input (Phase 2).
- No app blocking, drift detection or nudges beyond the overrun check-in (Phase 3).
- No conversational companion (Phase 4).
- No accounts, cloud sync, or server database.
- No macOS/Linux/mobile builds.
- No local LLM (Ollama etc.).
- No gamification, streaks or leaderboards.
- The LLM never estimates durations.
