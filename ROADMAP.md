# Kab Tak — Roadmap (vertical slices)

Rules
- Every slice is something a user can do end to end, with a **demo** at the end.
- **No time estimates anywhere.** Slices have an order, not a duration.
- Model tag: **S** = Sonnet 5.5 (default). **O** = Opus 5.5, only where noted. If Sonnet gets stuck on a
  slice (same failure twice, or a design decision it can't settle), escalate that sub-task to Opus and note it in PROGRESS.md.
- Each slice: `/resume` → plan mode → `plans/Sx.md` → execute → tests + evidence → review subagent → `/done`.

| Slice | Tag | What the user can do | Demo / evidence |
|---|---|---|---|
| **S0 Scaffold + GitHub** | S | Clone the repo and run backend, UI and Tauri dev with one command each | `uv run pytest` green, `GET /api/health` 200, Vite page loads, `cargo tauri dev` opens a window, GitHub repo exists with CI passing on `main` |
| **S1 Data core** | S | Create, start, pause, resume, stop a task through the API | pytest for the timer state machine (incl. Hypothesis: active ≤ wall, never two running), Alembic migration, curl transcript |
| **S2 Chat → task card** | S (O for prompt + schema design if eval < 90%) | Type the "Video 2…" sentence in the browser chat, see a parsed card, edit and confirm | Eval set of ≥ 25 sample sentences (`tests/fixtures/chat_eval.jsonl`) with ≥ 90% field accuracy; provider fallback test with mocked 429s; screenshot |
| **S3 Chat-driven timer + Today view** | S | "start" / "break" / "back" / "done" in chat; Done/Partly/Stuck; Today list with guess vs actual | Playwright test of the full loop; fast-path commands make zero LLM calls (asserted) |
| **S4 Windows desktop shell** | O | Install and run as a desktop app: tray, mini timer, overrun "Still on it?", forgotten-timer recovery on launch | PyInstaller sidecar builds; `scripts/build-desktop.ps1` produces an installer; screenshots of tray + mini timer; recovery test |
| **S5 Observation dashboard + shadow Level A** | S | See per-category guess vs actual and "Learning DSA (3/5)"; shadow predictions stored | Unit tests for shrinkage maths; `predictions.shown=false` rows created in observation mode; screenshot |
| **S6 Prediction mode (guess-first reveal)** | S | After observation ends, type a guess → see calibrated time + range + last 5 similar tasks | Test that prediction is never returned before an estimate exists; screenshot |
| **S7 Level B content rates + Level C blend + backtest** | O | See learned rates ("1 lecture-min ≈ 1.8 min") and a blended prediction | Walk-forward backtest report (markdown) on real + synthetic data; NNLS property tests |
| **S8 Insights** | S | Bias by category, gut-error trend, interval coverage, model vs gut | Metrics unit-tested against hand-computed fixtures; screenshot |
| **S9 Plan check** | S | Paste tonight's tasks + available hours → realistic total, P(fit), what to drop | Monte Carlo seeded tests; screenshot |
| **S10 Retro log + idle detection + export** | S | "I did CN unit 1 for ~40 min"; idle keep/discard/split; export JSON/CSV | Tests + screenshot of idle dialog |
| **S11 Ship for others** | S (O for signing/updater issues) | First-run onboarding with API-key setup (stored in Credential Manager), signed installer, GitHub Release, auto-update | Fresh Windows user profile install walkthrough; release artifact on GitHub |

After S11: update SPEC.md for Phase 2 (Brain Dump) — don't create a new doc set.

---

## Beyond Phase 1

Kab Tak is Phase 1 of four tools that become one product. Every phase talks to the **same local FastAPI
backend and SQLite store**; no phase gets its own database. Each phase starts by extending SPEC.md (plus a
CHANGES.md entry and ADRs for new big decisions), then runs in vertical slices with the same rules as above.
The outlines below are direction, not settled scope.

```
Phase 1  Time Calibrator   ── calibrated durations + ranges ──►  Phase 2  Brain Dump
   ▲                                                                │ tiny steps + day schedule
   │ predicted vs actual per session                                ▼
Phase 4  AI Body Double  ◄── start, nudges, recaps ──  Phase 3  Where Was I? + Nudge + Initiator
```

### Phase 2 — Brain Dump + Next Tiny Step (capture → structure → schedule)
| Block | What it does | Builds on |
|---|---|---|
| Capture | Voice or text from anywhere: a global hotkey in the Tauri shell and a Telegram bot | `POST /chat` pipeline, fast path, provider chain |
| Organise | The LLM sorts each item into task, reminder, note or worry and adds dates | Intent schema (§3.2), corrections as few-shot examples |
| Structure | Big tasks become tiny steps, shown one at a time | `task_parts` (parts with quantities) |
| Schedule | Steps go into the day using calibrated times, not raw guesses | Level C predictions and ranges, plan-check Monte Carlo |

Needs from Phase 1: per-category predictions with ranges, `POST /plan/check`, stable parts model.

### Phase 3 — Where Was I? + Nudge + Initiator (staying on track, getting back on track)
| Block | What it does | Builds on |
|---|---|---|
| Initiator | When a scheduled step's time comes, starts you with the first tiny step | Phase 2 schedule and steps |
| Nudge | A local Rust watcher notices drift from the stated intention and nudges gently; nothing is blocked | Running task (`GET /tasks/current`), expected length and overrun timing |
| Where was I? | On switching away, saves a snapshot; on return, a 2-line recap and the next step | Timer events, recovery and heartbeat logic (F6) |

Needs from Phase 1: recoverable timer state across sleeps and crashes, the event log, idle detection (S10).

### Phase 4 — AI Body Double (the layer that connects everything)
| Block | What it does | Builds on |
|---|---|---|
| Session open | Opens with today's plan | Phase 2 schedule |
| Start | Starts you on the first step | Phase 3 Initiator |
| Check-ins | Every N minutes; handles drift with nudges and recaps | Phase 3 Nudge and Where was I? |
| Close | Logs predicted vs actual for the session | Phase 1 `predictions` and tasks, which sharpen the model |

Exposed as an agent over the same API (tools / an MCP server). At this point the four tools are one product.

### Order
Phase 1 (S6 → S11) → SPEC update for Phase 2 → Phase 2 slices → Phase 3 → Phase 4.
