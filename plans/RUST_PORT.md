# Rust port of the backend

Owner decision (2026-12-23): the codebase is Rust + TypeScript only. Python is removed once the Rust backend matches it.
Python in `backend/app` is the reference behaviour until the last chunk. **No code comments** in any code (owner rule).

## Shape
- Cargo workspace at repo root: members `backend` (package `kabtak-backend`, lib `kabtak_backend`) and `src-tauri`; `src-tauri/Cargo.lock` moves to root.
- Same HTTP API, token header `X-KabTak-Token`, CORS. axum on 127.0.0.1, run in-process by Tauri. No sidecar supervisor: startup failure is `State::Failed{message}`.
- `ui/src/api/openapi.json` and `schema.ts` stay byte-identical; a contract test (dev-dep `jsonschema`) checks the server against them.
- Fake LLM exists only in the `kabtak-dev` binary (dev + Playwright, `--port`, reads `.env` and `KABTAK_*`); the library takes a `Completer` trait object.
- `tauri dev` keeps `State::External`.

## Layout
```
backend/migrations/{0001_initial,0002_task_client_key}.sql   backend/prompts/{parse_task,stop_outcome}.md
backend/src/ lib.rs (start(Config)->Running{port}, Running::stop) error.rs validate.rs time.rs pyjson.rs
  db/{mod,migrate,rows}.rs  timer/{inputs,machine,recovery,service}.rs
  calib/{level_a,nnls,level_b,level_c,service,backtest}.rs  plan/{monte_carlo,service}.rs
  chat/{durations,fastpath,schema,service}.rs  llm/{config,vault,transport,chain}.rs  export.rs
  api/{mod,schemas,tasks,chat,calibration,plan,export,health}.rs
  bin/kabtak-dev/{main,fake}.rs  bin/backtest.rs (--data real|synthetic --seed)
backend/tests/it/main.rs (one test binary, a module per old test file)  backend/tests/golden/
```
One `Mutex<Connection>` replaces engine + `_LOCK` (recover from poisoning; never held during an LLM call; handlers use `spawn_blocking`). WAL, `foreign_keys=ON`, `busy_timeout=5000`, writes `IMMEDIATE`.

## Dependencies
axum 0.8, tokio, own CORS middleware matching Starlette (outermost, then token, then routes, so 401s carry CORS); rusqlite (`bundled`, `backup`);
own ~80-line migrator on the existing `alembic_version` table (not rusqlite_migration); ureq 3 behind a `Transport` trait;
windows-sys `CredReadW` (not the `keyring` crate: different target naming); own Lawson–Hanson NNLS; own seeded SplitMix64;
chrono; fancy-regex; serde, serde_json (preserve_order), toml, uuid, zip (deflate), csv, getrandom, log, subtle;
dev: proptest, tempfile, tower, jsonschema. `llm.toml` and prompts via `include_str!`; `.gitattributes` forces LF on them and SQL.

Vault: read generic credential `KabTak`, use only if UserName equals the key name; else `{KEY}@KabTak`. Decode UTF-16LE, fall back UTF-8, trim. Non-empty env wins. Log only the error kind.

## Existing database
| State | Action |
|---|---|
| Missing, 0 bytes, no tables | All migrations + seeds in one transaction |
| Revision `0002` | Open |
| Known older revision | Back up (`data.db.bak-<rev>.tmp` then rename, never overwrite a `.bak`), then migrate |
| Unknown revision, or tables without one | Refuse with a clear message, leave untouched |

Each migration + `alembic_version` update in one transaction, FKs off during it. DDL verbatim from `sqlite_master` of an Alembic-made DB. Keep accepting `KABTAK_DB_URL=sqlite:///C:/...`. Never open `%APPDATA%\KabTak\data.db` in tests or checks (copy only).

## Tests
Freeze Python behaviour first into `backend/tests/golden/` (committed outputs only, generator stays outside the repo):
`durations.json` (all test + `chat_eval.jsonl` texts plus Hindi/Hinglish: spans, flags, `stated_estimate`, `strip_unsaid`),
`calib.json` (random histories -> A/B/C forecasts and rates, rank-deficient cases, `synthetic()` seeds 1,2,3,7,11),
`http.json` (scripted fake-clock session covering every route, UUIDs as placeholders),
`validation.json` (bodies -> status + {type,loc,msg}), `alembic_0001.sql`/`0002.sql` (iterdump with rows, numeric settings, Devanagari),
`prompts.json`, export JSON and CSV.
Then port the Python test files one to one (TestClient -> axum oneshot, Hypothesis -> proptest, floats at 1e-9 relative;
monkeypatched failures become real: SQL trigger aborting prediction inserts, corrupt row for reveal, `max_iter=0` for NNLS;
test_sidecar -> start()/stop() over a socket; live eval `#[ignore]` with the same thresholds and pacing).

## Silent-drift traps
- Numeric settings are stored as INTEGER/REAL (column type JSON): read through `ValueRef`.
- NNLS ties: match SciPy (largest dual, first index on ties; setup column first then sorted type ids; 3n iterations).
- Python `round` is half-to-even (`round_ties_even`). Weighted quantile keeps `(1 - 1e-9)` and sorts by (value, weight).
  Monte Carlo: median = mean of indexes 999 and 1000, p80 = `ceil(0.8n)-1`, fit is `<= available + 1e-9`.
- Check `is_finite` before saving a prediction; failure = task saved, `reveal` null.
- Datetimes: DB `YYYY-MM-DD HH:MM:SS.ffffff` (always 6); settings/events/export `+00:00`; API `Z`; last two omit a zero fraction. Truncate clock to microseconds. Zone-less input is 422 with string `detail`.
- Validation: lax coercion (`"5"`, `5.0` ints; `"yes"` bool; `5.5` not int), all errors together, repair prompt names types like `int_parsing`. LLM objects treat null as default; API bodies do not. PATCH: absent != null (null clears `category_id`, ignored for `estimate_min`, 422 for `title`).
- `parse_json` is written after the duration guard. Python JSON spacing `", "`/`": "` (prompts, CSV cells). CSV booleans `True`/`False`, CRLF, BOM.
- Regex: use `[\p{L}\p{N}_]` for Python `\w`; map Devanagari digits before parsing. Lengths/cuts are in chars.
- Catch-up heartbeat commits before the command (survives rejection); `request_stop` does both in one. Create commits the task, then predicts in a second transaction. Shutdown: drain at most 2 s, write a last heartbeat.
- LLM: redact all keys before cutting errors to 500 chars; malformed JSON with JSON content type -> next provider; HTML 200 -> one repair try; set a User-Agent.

## Chunks (only the owner edits its files; only R1 and R9 touch Cargo.toml/lock)
- Wave 0: **R0** golden data (`backend/tests/golden/**`). **R1** skeleton: root + backend Cargo, `.gitattributes`, lib.rs, error, validate, time, pyjson, db/**, migrations, timer/inputs, api/schemas, tests/it/{main,common}, db/time/validation tests, and stubs with final signatures for every other module.
- Wave 1: **R2** maths (calib level_a/nnls/level_b/level_c, plan/monte_carlo). **R3** chat text (durations, fastpath, schema, prompts). **R4** timer (machine, recovery, service). **R5** llm/**. **R6** export.
- Wave 2: **R7** calib service + backtest + plan service + bin/backtest (R2, R4). **R8** chat service + kabtak-dev/fake (R3–R5).
- Wave 3: **R10** api handlers, start/stop, kabtak-dev/main; golden HTTP replay, contract, CORS, lifecycle tests.
- Wave 4: **R9** `src-tauri/**` (in-process start, same four State shapes, stop on exit, drop shell plugin and bundle resources; NSIS hook removes the old `kabtak-backend` folder). **R11** `ui/playwright.config.ts`, `scripts/**`, CI.
- Wave 5: **R12** delete all Python; ADR 0006 supersedes 0003; SPEC 2.1–2.3, 3.4, CHANGES, README, CLAUDE.md commands/conventions, PROGRESS, ROADMAP, IMPLEMENTATION_PLAN D-items, `.gitignore`, `.env.example`.

## Done when
`cargo test --workspace`, clippy `-D warnings`, UI tests and Playwright pass; `openapi.json` and `schema.ts` unchanged; no tracked `*.py`; installer build + install/quit/relaunch check; a copy of the real DB opens.

## After the port
S8 Insights, S11 ship for others (both directly in Rust), then `/ponytail-audit` + `/ponytail-debt` report to the owner.
