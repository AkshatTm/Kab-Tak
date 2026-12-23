# Kab Tak?

> *"Kab tak?"* — Hindi for **"how long?"**. It always takes longer than you think, even when you know it will.

[![CI](https://github.com/AkshatTm/Kab-Tak/actions/workflows/ci.yml/badge.svg)](https://github.com/AkshatTm/Kab-Tak/actions/workflows/ci.yml)
![Platform](https://img.shields.io/badge/platform-Windows-0078D6)
![Stack](https://img.shields.io/badge/stack-Tauri%202%20·%20Rust%20·%20React%2FTS%20·%20axum%20·%20SQLite-444)
![License](https://img.shields.io/badge/license-AGPL--3.0-blue)

**Kab Tak is a local-first desktop app that measures how wrong your time estimates are, and corrects them from your own history.**

You type a task and your own guess in plain words. Kab Tak times the work, stores guess vs. actual, and fits a
per-category bias model (empirical-Bayes shrinkage in log space). Once it has enough data it shows a calibrated
prediction with a range, but only *after* you have guessed, so your own estimates get better too.

It is **Phase 1 of a four-phase personal productivity system**. Its backend is the time-data engine that the
next three phases (capture and scheduling, drift nudges, an AI companion) are built on. See [Where this is going](#where-this-is-going).

<p align="center">
  <img src="docs/screenshots/S2-card-edited.png" alt="A plain-English message parsed into an editable task card with category, parts and the user's guess" width="820">
  <br><sub>One message becomes a structured task card: category, parts with quantities, and your guess. The LLM extracts; it never predicts.</sub>
</p>

---

## Contents
- [Why this isn't a to-do app](#why-this-isnt-a-to-do-app)
- [What works today](#what-works-today)
- [Engineering highlights](#engineering-highlights)
- [Architecture](#architecture)
- [The calibration model](#the-calibration-model)
- [Where this is going](#where-this-is-going)
- [How it is built](#how-it-is-built)
- [Getting started](#getting-started)
- [Repo map and docs](#repo-map-and-docs)

---

## Why this isn't a to-do app

To-do apps and time trackers trust your estimate. Kab Tak assumes your estimate is **wrong in a consistent,
measurable way** (the planning fallacy) and treats that error as the thing to model.

| A to-do app / timer | Kab Tak |
|---|---|
| Stores the task | Stores the task, its parts (e.g. *30 video-min + 2 problems*), your guess and the real active time |
| Shows your guess back | Learns your bias per category: *"DSA tasks take you 2.3× your guess"* |
| One number | A point plus a range, from your own residuals |
| Adds estimates for a plan | Monte Carlo over your past errors: *"You planned 4 h; realistically about 6.5 h. Drop or move something."* |
| Prediction first | **Guess first, then reveal**, so your own judgement is trained, not replaced |

Product rules that shape the code ([SPEC §1.6](SPEC.md)):
1. The LLM never predicts a duration. It only turns chat into validated JSON ([ADR 0004](docs/adr/0004-llm-parses-model-predicts.md)).
2. Every prediction, shown or not, is stored at the moment it is made, with its model version, so evaluation is honest.
3. Logging must take seconds. Timer commands never call an LLM.

---

## What works today

Phase 1 is built in vertical slices; each one is a merged PR with tests and screenshots.

| Slice | What you can do | Status |
|---|---|---|
| S0 Scaffold | Backend, UI and Tauri dev each start with one command; CI on Windows | ✅ [#1](https://github.com/AkshatTm/Kab-Tak/pull/1) |
| S1 Data core | Create, start, pause, resume, stop tasks through a REST API; state machine survives restarts | ✅ [#2](https://github.com/AkshatTm/Kab-Tak/pull/2) |
| S2 Chat → task card | Plain English / Hinglish / Devanagari message → parsed, editable card | ✅ [#3](https://github.com/AkshatTm/Kab-Tak/pull/3) |
| S3 Chat-driven timer | `start` · `break` · `back` · `done` · `undo` in chat; Done / Partly / Stuck; Today view | ✅ [#5](https://github.com/AkshatTm/Kab-Tak/pull/5) |
| S4 Desktop shell | Installer, tray, always-on-top mini timer, overrun "Still on it?", forgotten-timer recovery after sleep or crash | ✅ [#6](https://github.com/AkshatTm/Kab-Tak/pull/6) |
| S5 Observation mode | Per-category guess vs actual, "Learning DSA (3/5)", Level A predictions stored silently (shadow mode) | ✅ [#7](https://github.com/AkshatTm/Kab-Tak/pull/7) |
| S6 Prediction mode | Type a guess → see calibrated time, range and your last 5 similar tasks | ✅ [#9](https://github.com/AkshatTm/Kab-Tak/pull/9) |
| S7 Level B + C | Content rates via weighted NNLS, inverse-variance blend, walk-forward backtest | ✅ [#12](https://github.com/AkshatTm/Kab-Tak/pull/12) |
| S8 Insights | Bias by category, gut-error trend, interval coverage, model vs gut | ✅ [#15](https://github.com/AkshatTm/Kab-Tak/pull/15) |
| S9 Plan check | Paste tonight's tasks + hours → realistic total, P(fit), what to drop (Monte Carlo) | ✅ [#11](https://github.com/AkshatTm/Kab-Tak/pull/11) |
| S10 Retro log, idle, export | "I did CN unit 1 for ~40 min"; idle keep / discard / split; JSON/CSV export | ✅ [#10](https://github.com/AkshatTm/Kab-Tak/pull/10) |
| S11 Ship for others | Onboarding, installer, GitHub Release, in-app updates | 🚧 built, not yet released |

The backend was ported from Python to Rust after S10 ([ADR 0006](docs/adr/0006-rust-backend.md)).
The live parser eval set is in `backend/tests/fixtures/chat_eval.jsonl`. Full log: [PROGRESS.md](PROGRESS.md).

<table>
<tr>
<td width="50%"><img src="docs/screenshots/S3-chat-loop.png" alt="Chat-driven timer: start, break, back, undo"><br><sub>Timer control by chat. Command words skip the LLM entirely.</sub></td>
<td width="50%"><img src="docs/screenshots/S4-overrun.png" alt="Overrun check-in when the guess runs out"><br><sub>When your guess runs out: "Still on it?" The timer keeps counting.</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/S4-recovery.png" alt="Forgotten-timer recovery prompt after a sleep"><br><sub>Forgotten-timer recovery after sleep, shutdown or crash, using the last backend heartbeat.</sub></td>
<td align="center"><img src="docs/screenshots/S4-mini.png" alt="Always-on-top mini timer" width="360"><br><sub>Always-on-top mini timer: time used vs. your guess.</sub></td>
</tr>
</table>

---

## Engineering highlights

What is already in the code, with where to look:

- **One process, two languages** — the Tauri 2 shell runs the Rust (axum) backend in its own process on a random
  port with a per-launch token. → `src-tauri/src/backend.rs`, `backend/src/lib.rs`, [ADR 0006](docs/adr/0006-rust-backend.md)
- **Timer state machine with property-based tests** — `draft → ready → running ⇄ paused → stopped`, one running
  task at a time, active vs. wall time from session rows. proptest checks invariants such as *active ≤ wall* and
  *never two running*. → `backend/src/timer/machine.rs`, `backend/tests/it/machine_props.rs`, `service_props.rs`
- **Crash, sleep and forgotten-timer recovery** — a heartbeat in SQLite detects gaps in backend activity; pause and
  stop that would silently count a long gap are refused until the user answers "Were you still working?".
  → `backend/src/timer/recovery.rs`
- **Multi-provider LLM chain** — Groq → Cerebras → Gemini in the OpenAI-compatible format, falling through on 429,
  5xx, timeout or invalid JSON after one repair retry, under a whole-request deadline; every call logged.
  → `backend/src/llm/chain.rs`, `config/llm.toml`, [ADR 0002](docs/adr/0002-llm-provider-chain.md)
- **A code guard on the LLM** — the user's estimate is kept only if it matches a duration actually parsed from their
  text (English, Hinglish, Devanagari), so the model cannot invent a guess. → `backend/src/chat/durations.rs`
- **Zero-LLM fast path** — whole-message command words (`start`, `ruko`, `हो गया`, `undo`…) are handled locally;
  tests assert no LLM call is made. → `backend/src/chat/fastpath.rs`
- **Shadow predictions** — Level A runs from day one but stays hidden during observation; rows are append-only with
  `model_version`, so later accuracy can be measured on what was really predicted.
  → `backend/src/calib/level_a.rs`, [ADR 0005](docs/adr/0005-observation-mode-shadow-predictions.md)
- **A checked contract** — the server is tested against `openapi.json`, which generates the TypeScript types; CI
  fails if the types drift. → `ui/src/api/openapi.json`, `backend/tests/it/openapi.rs`
- **Safe local data** — SQLite in WAL mode with a Postgres-safe schema, SQL migrations, and an automatic backup
  before every upgrade. API keys live in Windows Credential Manager, never in the installed app's files.
  → `backend/src/db/`, [ADR 0001](docs/adr/0001-sqlite-local-storage.md)

---

## Architecture

```
┌──────────────────────── Tauri 2 app (Windows) ────────────────────────┐
│  React + Vite + TS UI  (chat, task card, today, insights, settings)   │
│  Rust shell: tray, mini-timer window, notifications, idle detection   │
│  Rust backend, same process: api, chat, llm, timer, calib, plan, db   │
└───────────────────────────────────────────────────────────────────────┘
      UI → backend: HTTP on 127.0.0.1:<random free port>, per-launch token
```

| Layer | Choice |
|---|---|
| Desktop | Tauri 2 (Rust), Windows |
| UI | React, Vite, TypeScript (strict), Astryx |
| Backend | Rust: axum, tokio, rusqlite, serde, ureq |
| Data | SQLite (WAL), Postgres-safe schema |
| Modelling | Level A, B (own NNLS) and C in Rust |
| LLM | Groq → Cerebras → Gemini, OpenAI-compatible, JSON mode + schema validation |
| Tests | cargo test, proptest, Vitest, Playwright |
| CI | GitHub Actions on `windows-latest`: lint, types, tests, e2e, API-type drift check, installer build |

---

## The calibration model

Notation: `E` = your estimate, `A` = actual active minutes, `r = ln(A / E)`. Errors are modelled as
multipliers in log space, because people usually get relative sizes right and the scale wrong
([RESEARCH.md](RESEARCH.md)).

| Level | Idea | Status |
|---|---|---|
| **A — category bias** | Empirical-Bayes shrinkage: `b_c = (Σw·r_c + k·b_g) / (Σw + k)`, recency-weighted (half-life 21 days). Small categories borrow strength from your global bias. Range from weighted residual quantiles. | ✅ |
| **B — content rates** | `A ≈ c₀ + Σ rate_k · qty_k`, weighted non-negative least squares over task parts: *"1 lecture-minute ≈ 1.8 min; one handwritten problem ≈ 15 min"*. | ✅ |
| **C — blend + range** | Log-space blend of A and B weighted by inverse walk-forward variance; range from blended residuals. | ✅ |
| **Evaluation** | Walk-forward (predict each task only from tasks finished before it), gut error vs. model error, 80 % interval coverage. | ✅ backtest; screen in S8 |
| **Plan check** | 2,000 Monte Carlo samples per task from that category's residuals, plus switch buffers → median, P80, `P(total ≤ available)`, what to drop. | ✅ |

"Stuck" tasks are censored (their time is a lower bound), so they are excluded from fitting.

---

## Where this is going

Kab Tak is the first of four tools that become one product. Every later phase talks to the **same local
backend API** and builds on the time data Phase 1 collects.

```mermaid
flowchart LR
    P1["Phase 1 · Kab Tak<br/>Time Calibrator<br/><i>how long things really take</i>"]
    P2["Phase 2 · Brain Dump<br/>capture → structure → schedule"]
    P3["Phase 3 · Where Was I? + Nudge + Initiator<br/>start, stay on track, recover"]
    P4["Phase 4 · AI Body Double<br/>the companion you talk to"]
    P1 -- "calibrated durations<br/>+ ranges" --> P2
    P2 -- "tiny steps<br/>+ day schedule" --> P3
    P1 -- "expected session length" --> P3
    P2 -- "today's plan" --> P4
    P3 -- "start, nudges, recaps" --> P4
    P4 -- "predicted vs actual<br/>for every session" --> P1
```

| Phase | What it does | What it takes from earlier phases | How it plugs in |
|---|---|---|---|
| **1 · Time Calibrator** (this repo, in progress) | You predict, it logs the real time and learns your multiplier per task type. | — | The Rust backend and SQLite store are the shared *time-data core*. |
| **2 · Brain Dump + Next Tiny Step** | **Capture** voice or text from anywhere (global hotkey, Telegram bot). **Organise**: the LLM sorts each item into task, reminder, note or worry, and adds dates. **Structure**: big tasks become tiny steps, shown one at a time. **Schedule**: steps go into your day using Phase 1's calibrated times, not your guesses. | Calibrated duration + range per step; plan check for "does today fit?" | New capture endpoints on the same API; steps reuse the `task_parts` model; scheduling calls the plan-check engine. |
| **3 · Where Was I? + Nudge + Initiator** | **Initiator**: when a scheduled step's time comes, it starts you with the first tiny step. **Nudge**: a local watcher notices drift from your intention and nudges gently, never blocking. **Where was I?**: on switching away it saves a snapshot; on return you get a 2-line recap and the next step. | Schedule and tiny steps (Phase 2); expected session length and overrun timing (Phase 1). | A small Rust daemon beside the Tauri shell, reading the running task and schedule from the API. |
| **4 · AI Body Double** | The companion you work with during a session: opens with today's plan, starts you on the first step, checks in every N minutes, handles drift with nudges and recaps, and logs predicted vs. actual at the end. | Everything above. | An agent over the same API (exposed as tools / an MCP server). Its end-of-session logs feed back into Phase 1, so predictions keep sharpening. |

Phase 1 already lays the groundwork for this: tasks are stored with parts and quantities (Phase 2's tiny steps),
the backend is a standalone service with a typed API (any later client can use it), and timer state is
recoverable across sleeps and crashes (needed by the Phase 3 watcher). After S11, SPEC.md is extended for Phase 2;
the plan for every phase is in [ROADMAP.md](ROADMAP.md#beyond-phase-1).

---

## How it is built

Built in the terminal with an AI coding assistant (Claude Code), under a written process so the results stay reviewable:

- **Spec first.** [SPEC.md](SPEC.md) is the single source of truth; every change is logged in [CHANGES.md](CHANGES.md).
  Big decisions are ADRs in [`docs/adr/`](docs/adr).
- **Vertical slices.** Each slice gets a written plan (`plans/`), is built test-first on its own branch,
  goes through a review pass, and merges as one squashed PR with evidence (test output, screenshots).
- **Evidence, not claims.** [PROGRESS.md](PROGRESS.md) records per slice what was verified, review fixes, and
  *known gaps*, including things that are not yet tested.
- **`main` is always green.** Conventional commits; CI runs eslint, tsc, Vitest, Playwright,
  clippy, cargo test, an API-type drift check and the installer build.

---

## Getting started

### Install (Windows)
1. Download the `*-setup.exe` from the [latest release](https://github.com/AkshatTm/Kab-Tak/releases/latest), or
   build it yourself with `./scripts/build-desktop.ps1`.
2. Run it. **The installer is not code-signed, so Windows SmartScreen will warn** ("Windows protected your PC"):
   choose *More info* → *Run anyway*. It installs for your user only, without admin rights.
3. On first run, paste one free API key (Groq, Cerebras or Gemini). It is saved in Windows Credential Manager.

When a newer release exists, Kab Tak says so at launch. Nothing is installed until you choose *Install and restart*.
Updates are verified against a signing key built into the app.

- The X button hides Kab Tak to the tray. To quit, use **Quit** in the tray menu.
- Check-ins use Windows notifications. If they are off in Windows Settings → System → Notifications, you only see
  the check-in inside the app.
- Your data is in `%APPDATA%\KabTak\data.db`. Don't run the development backend on that file while the app is open:
  two processes would write one database.

### Run in development
Needs Node LTS, Rust and the Visual Studio Build Tools (C++ workload); install the Tauri CLI once with
`cargo install tauri-cli --locked`. Run each command from the repo root, in its own terminal.
```powershell
copy .env.example .env; copy ui\.env.example ui\.env   # add free Groq / Cerebras / Gemini keys to .env
cargo run -p kabtak-backend --bin kabtak-dev           # backend on 8765; set KABTAK_DB_URL to keep off your real data
cd ui; npm ci; npm run dev
cargo tauri dev
```

### Tests
```powershell
cargo test --workspace; cargo clippy --workspace --all-targets -- -D warnings
cd ui; npm test; npm run typecheck; npm run lint; npm run e2e
```
The live parser eval calls the real providers:
`cargo test -p kabtak-backend --test it live_chat_eval -- --ignored --nocapture`.

### API keys
Add or replace keys on the **Settings** tab; a new key works at once. The app reads each key from an environment
variable first (`GROQ_API_KEY`, `CEREBRAS_API_KEY`, `GEMINI_API_KEY`), then from Windows Credential Manager. To
remove a saved key: `cmdkey /delete:GROQ_API_KEY@KabTak`.

---

## Repo map and docs

```
backend/      Rust backend: src/{api,chat,llm,timer,calib,plan,db}, migrations/, prompts/, tests/
ui/           React + Vite + TS: chat, task card, Today, Insights, mini timer; Vitest + Playwright
src-tauri/    Tauri 2 shell (Rust): tray, mini window, idle detection; runs the backend
config/       llm.toml — provider chain and verified model ids
scripts/      build-desktop.ps1
docs/adr/     architecture decisions · docs/screenshots/ — evidence per slice
plans/        implementation plan and slice plans
```

| Doc | What it holds |
|---|---|
| [SPEC.md](SPEC.md) | Product, architecture, data and API contract, model maths (source of truth) |
| [ROADMAP.md](ROADMAP.md) | Phase 1 slices S0–S11 and the plan for Phases 2–4 |
| [PROGRESS.md](PROGRESS.md) | Slice log with evidence, decisions, known gaps |
| [RESEARCH.md](RESEARCH.md) | Why the design looks like this (planning fallacy, evidence-based scheduling, shrinkage) |
| [CHANGES.md](CHANGES.md) | Every spec change and why |
| [docs/adr/](docs/adr) | ADRs 0001–0006 |
| [PRODUCT.md](PRODUCT.md) · [DESIGN_BRIEF.md](DESIGN_BRIEF.md) | Users, voice, visual direction |

Copyright (C) 2026 AkshatTm. Licensed under the [GNU AGPL v3.0](LICENSE) only: if you reuse or change this code, you must keep this notice and release your source under the same license. Versions published before this change were under MIT.
