# PROGRESS

## Resume block
<!-- /resume reads this. /done rewrites it. Keep it short. -->
- **Current work:** S11 Ship for others, on branch `slice/S11-ship`. Not pushed or merged, no tag.
- **Merged on `main`:** S0–S10, the Rust port (#13), the relicense (#14), S8 (#15).
- **Open for S11:** first release (tag `v0.1.0`, then publish the draft release by hand after checking it), install walkthrough on a fresh Windows profile, update `v0.1.0` → `v0.1.1`.
- **Next:** `/ponytail-audit` + `/ponytail-debt`, then the release.
- **Notes:** S4 desktop checks are partly unchecked (see Known gaps from S4). Dev runs should use a tmp `KABTAK_DB_URL`.

## Slice log
| Slice | Model used | PR | Result / evidence | Notes |
|---|---|---|---|---|
| S0 | Sonnet 5.5 (T2/T3 via Sonnet subagents) | #1 | pytest 8 passed; ruff + mypy clean; health 200/401; ui test/typecheck/lint/build green; clippy clean; screenshots `docs/screenshots/S0-health.png`, `S0-tauri.png` | Needed VS Build Tools (C++) for Rust; `beforeDevCommand` is `npm run dev` (Tauri runs it in `ui/`); `%APPDATA%\KabTak\data.db` created empty by a dev run |
| S1 | Sonnet 5.5 (T2/T3 via Sonnet subagents) | #2 | pytest 81 passed (state machine, Hypothesis service model, migrations, API); ruff + mypy clean; tmp-DB lifecycle transcript, 409, restart keeps the running task; ui test/typecheck/lint/build green | Review fixed: backup never overwritten, FK off during migrations, 422 not 500 for bad PATCH/ids, estimate+parts frozen after first start, `now` sampled under the lock |
| S2 | Sonnet 5.5 (T2/T3/T4 via Sonnet subagents; Sonnet review subagent) | #3 | pytest 280 passed; ruff + mypy clean; UI 47 tests, typecheck, lint, build green; live eval 99.4% overall, lowest field `parts` 95.9%, Groq answered all 49; screenshots `docs/screenshots/S2-*.png` | Review fixes: ADR 0004 value-matching guard, deadline, 422 for surrogates, focus stealing, lost input, offline pause, wheel rewriting the guess. Model ids in `config/llm.toml`; Groq and Gemini confirmed by live calls |
| S3 | Sonnet 5.5 (Sonnet review subagent) | #5 | pytest 374 passed; ruff + mypy clean; UI 94 tests, typecheck, lint, build green; Playwright 2 passed; CI green; screenshots `docs/screenshots/S3-*.png` | Closed S2 gaps: duplicate save, UI timeout. Undo targets the newest timer event, not the current task |
| S4 | Opus 5.5 (plan), Sonnet 5.5 (build, Sonnet review subagent) | #6 | pytest 429 passed; ruff + mypy clean; UI 153 tests, typecheck, lint, build green; Playwright 4 passed; cargo test 9 passed, clippy clean; installer 24.87 MiB, install / upgrade / uninstall run on this PC; screenshots `docs/screenshots/S4-*.png` | No Opus escalation. Review fixes: wake race, interrupted backup, hidden-window polling, overrun vs recovery race, prompt reopening, `taskkill` full path |
| S5 | Sonnet 5.5 (Sonnet review subagent) | #7 | CI green including the desktop installer job; pytest 486 passed; ruff + mypy clean; UI 163 tests, typecheck, lint, build green; Playwright 5 passed; cargo test 9 passed, clippy clean; tmp-DB row `levelA-v1`, `shown = 0`; screenshot `docs/screenshots/S5-insights.png` | No Opus escalation. Review fixes: overrun answer replayed after "Still working", Esc silently answered the sleep question, wrong "Paused" message. Impeccable audit 18/20 |
| S5.5 | Sonnet 5.6 | #8 | CI green incl. desktop job; 162 UI tests, 5 Playwright; screenshots `docs/screenshots/S5.5-*.png` | Owner asked for Astryx; light theme added; tabs open on press; recovery time stays a native input |
| S6 | Sonnet 5.6 | #9 | 492 backend tests, 165 UI tests, 6 Playwright; screenshot `docs/screenshots/S6-reveal.png` | Level A range now contains the point (`levelA-v2`) |
| S7 | Opus (plan), Sonnet (build) | #12 | UI 169 tests, 7 Playwright; synthetic backtest in the PR; screenshots `docs/screenshots/S7-*.png` | `--data real` not run; no separate review or design audit |
| S9 | not recorded | #11 | pytest 512 passed; UI 170 tests, 7 Playwright; screenshot `docs/screenshots/S9-plan.png` | Prompt not run against a real LLM; desktop build not checked |
| S10 | not recorded | #10 | pytest 517 passed; vitest 182, Playwright 7, cargo test 13; screenshot `docs/screenshots/S10-retro-card.png` | Nothing run inside the Tauri window |
| Rust port | not recorded | (not yet) | cargo test 333 passed, 1 ignored (live eval); clippy clean; UI 192 tests, typecheck, lint; 9 Playwright; behaviour frozen in `backend/tests/golden/` (`plans/RUST_PORT.md`) | No code comments (owner rule) |
| S8 | Sonnet 5.6 | (not yet) | cargo test (326 in `it`, 1 ignored), clippy clean; UI 198 tests, typecheck, lint, build; 10 Playwright; screenshots `docs/screenshots/S8-*.png` | No separate review or design audit |
| S11 | Sonnet 5.6 | (not yet) | cargo test --workspace green (332 in `it`, 1 ignored), clippy clean; UI 206 tests, typecheck, lint, build; 11 Playwright; installer 6.31 MiB built without signing secrets; screenshots `docs/screenshots/S11-*.png` | First release, fresh-profile walkthrough and update test still open; no separate review or design audit |

## Known gaps from S11
- Never run: writing to the real Credential Manager (tests use a memory store), the release workflow, the update check and install, the installed app's onboarding.
- The update check runs once per launch; an app left in the tray is not told about a release until it is restarted.
- Review fixes (updater failure restart, draft release checks, onboarding banner and skip) have not run in the installed app or in CI. After a failed installer launch the app waits briefly for the toast, then restarts; with notifications off the reason is only in the log.
- A saved key cannot be removed in the app (`cmdkey /delete`). A key set in an environment variable wins over a saved one.
- Thresholds and existing categories cannot be edited in the app.

## Known gaps from S8
- Flaky test on Windows: in full parallel runs an HTTP test can fail with `ConnectionAborted` (10053), seen in `golden_http::golden_session_replays`. One source (tokenless requests in `openapi.rs`) is fixed.
- Not checked: the installed app or the Tauri window (font and charts), a screen reader, hover tooltips on the charts.
- Coverage and model against guess were only seen on seeded throwaway data.
- The trend and figures sit below the per-category sections; the range control does not filter those sections.
- Each insights read loads all finished tasks and predictions; fine for one person.
- The production bundle now warns that a chunk is over 500 kB (Recharts).
- `npm audit`: 4 high left, all `domutils` through `@astryxdesign/cli` (dev tool only; `--omit=dev` reports 0). The only offered fix downgrades the CLI to 0.7.11.

## Decisions made during build
<!-- Small decisions. Big ones get an ADR in docs/adr/. -->
- S1: SQLModel tables have no `relationship()` links, so the service flushes the parent row before children (FK order). Estimate and parts can only change before the first start (SPEC 1.6). `shortcut:` `list_tasks` filters by study day in Python; one process-wide lock for start/resume.
- Health version is the `app.__version__` constant (CI never installs the project). Lockfile must come from the CI npm (11.20); regenerate with `npx npm@11.20.0 install --package-lock-only`.
- `python -m app.openapi [path]` writes LF bytes (path arg avoids PowerShell `>` re-encoding); CI diffs `openapi.json` and `schema.ts`.
- Same linker failure happened twice (no MSVC Build Tools); stopped per rules, user installed them. Not a model escalation.
- S2: the ADR 0004 guard matches the estimate against durations parsed from the text (`app/chat/durations.py`); bare numbers no longer count. The SPEC 1.3 sentence is both a prompt example and an eval row, so that row does not measure generalisation.
- S2: the app is dark only for now (`shortcut:` in `ui/src/index.css`); `PRODUCT.md` is the design authority file that the installed Impeccable plugin writes.
- S4: no code comments in this slice (user rule), so its limits are recorded here instead of `shortcut:` markers.
- S4: `@tauri-apps/api` is pinned `~2.12.0` to match the Rust crate. The Tauri CLI rejects a mismatch.
- S4: keep text files LF. A Python `write_text` on Windows turned 33 files into CRLF; fixed before the PR.
- S5: no code comments (user rule), so limits are listed under Known gaps from S5.
- S5: a prediction runs in its own transaction after the task commits, so it can never roll back a save.
- S5: no migration for `model_version`; the column existed since 0001.
- S5: `keep-going` takes `answers_recovery`; Esc sends false.
- S5: the CI `desktop` job also runs on PRs that touch `backend/`, `ui/`, `src-tauri/`, `config/` or `scripts/` (it was `main` or a `desktop` label only).

## Known limits (`shortcut:` notes carried over from the removed Python code)
- The duration parser is a fixed word list, not a language parser. A missed phrase only nulls the estimate; extend the tables when the eval shows one.
- Two tasks may both claim one stated duration; split by clause if the eval shows it.
- One in-process database lock means one process; use a database-level guard if the backend ever runs as several.
- The task list filters by study day in code, not SQL; push it into SQL if it gets slow.
- Undo relies on SQLite insertion order (`rowid`); add a sequence column if this moves to Postgres.
- Without `APPDATA`, the database goes to `~/.kabtak`.

## Known gaps from S7
- Each create re-walks up to 60 tasks inside the lock; cost grows with total history.
- Quantities that never vary leave setup and rate inseparable.
- α and the B/C ranges ignore recency inside the last 30.
- `read_theory` has one unit for chapters and pages, so its rate mixes them.

## Known gaps from S2
- Duration parsing accepts "30 min break" or "deadline in 2 hours" as the user's estimate.
- Two tasks in one message can share one stated duration.
- Cerebras is untested (no key).
- Tauri window, screen reader and touch are untested.
- Dark theme only.
- The eval row that matches the SPEC 1.3 sentence is also a prompt example, so it does not measure generalisation.

## Known gaps from S3
- An unanswered D / P / S prompt leaves the timer running until `done` is typed again (S4 adds recovery).
- Only the newest paused task can be resumed from chat; there is no picker.
- The `stop_outcome.md` prompt has not been run against a real LLM, only the fake one.

## Known gaps from S4
- Unchecked: toasts (notifications are off on this PC), tray menu clicks and Quit, tray screenshot, a real LLM reply from the installed app, a real sleep and wake, no console window flashing.
- The one-time tray notice counts as shown even when Windows notifications are off.
- The heartbeat shows the backend was alive, not that the user was working.
- A stop asked for after the last heartbeat is not used by the recovery suggestion.
- "Keep going" on the overrun prompt is forgotten when the window reloads.
- A kill in the middle of a migration (not its backup) has not been tested.
- `npm audit` (ui) reports one critical: `cross-spawn` 7.0.6, command injection on Windows when spawning batch files. It was on `main` before S4, comes only through `eslint` (a dev tool, not shipped), and npm reports a fix is available; left for its own change.

## Known gaps from S5
- Not checked: a real sleep and wake, installing the S5 installer (CI builds it), the installed app, a screen reader.
- The mini timer shows the refused pause, but the question is only in the main window.
- A failed prediction leaves a hole in the record, visible only in the log.
- With skewed data the Level A point can fall outside its range; S6 must decide before showing it.
- Calibration reads and filters finished tasks in Python (twice per request); fine for one person.
- Level A defaults (k = 3, half-life 21) are written in both `calib/level_a.py` and `calib/service.py`.
- Insights shows five near-empty bars on a fresh install and redraws once a second.
- `TaskCard` test "returns focus to the guess when saving fails" failed once locally and passed on 3 reruns (it asserts focus right after the alert appears).
