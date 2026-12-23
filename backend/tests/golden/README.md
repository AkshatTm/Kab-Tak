# Golden data: the Python backend's behaviour, frozen

Captured from the Python backend (`backend/app`, since removed) at commit d7b7006; it cannot be regenerated. All files are UTF-8. Deterministic: fake clock starting `2026-01-01T12:00:00Z`, local zone `+05:30`, throwaway databases, fake LLM.

## durations.json
- `cases[]`: `{text, spans[], stated_estimate[]}`
  - `spans[]` = `find_durations(text)`: `{minutes, start, end, material}`. **`start`/`end` count Unicode code points, not bytes.**
  - `stated_estimate[]`: `{estimate, video_quantities, result}` = `stated_estimate(estimate, text, video_quantities)`.
- `strip_unsaid[]`: `{title, text, result}`.
- `fastpath[]`: `{text, command}`; `command` null means not a command.

## calib.json
History row: `{category_id, estimate_min, created_at, planned{type: qty}, stopped_at, actual_min, did{type: qty}, partly, retro}`.
- `level_a[]`: `{samples[{category_id, estimate_min, actual_min, age_days, retro}], category_id, estimate_min, k, half_life, bias, forecast{point_min, low_min, high_min}}`.
- `weighted_quantile[]`: `{pairs[[value, weight]], q, result}`. `alpha[]`: `{pairs[[err_a, err_b]], result}`.
- `nnls[]`: `{name, a (rows), b, x, rnorm}` from `scipy.optimize.nnls`. Includes rank-deficient systems; where several `x` are optimal, this is SciPy's.
- `level_b_fit[]`: `{name, half_life, samples[{parts, minutes, age_days, retro}], rates{setup_min, per_unit}|null, point_x3}` (`point_x3` = `point(rates, {"x": 3})`).
- `monte_carlo_no_residuals[]`: `{name, items[{point_min, low_priority}], available_min, buffer_min, outcome{check, drop, after}}`. Items have no residuals, so no random numbers are involved.
- `walk[]`: `{name, k, half_life, history[], extra_targets[{category_id, estimate_min, created_at, planned}], steps[], latest_rates{category: rates|null}}`.
  Targets = history rows with neither `partly` nor `retro` (in history order), then `extra_targets`. `walk` sorts them by `created_at`; `steps[].target` is the index into that unsorted target list. `steps[]`: `{target, a, b|null, c, rates|null}`. `latest_rates` uses `now = max(stopped_at)`.
- `synthetic{"1","2","3","7","11"}`: same shape as `walk[]` plus `report` (the backtest text, true rates `setup 5, video_watch 1.8, handwrite_code 15`, no category names). `history` is the output of Python's `synthetic(seed)`: use it as **input**; a SplitMix64 generator will not reproduce those rows.

## http.json
`{token, clock_start, utc_offset, steps[]}`. Replay in order against one database (all migrations; category `created_at` and `installed_at` = `clock_start`).

A step is either an action:
- `advance {minutes}`: move the clock only.
- `work {minutes}`: that many times: advance 1 minute, then `heartbeat()`.
- `restart`: stop the server (writes a last heartbeat), start a new one on the same DB and clock.
- `set_setting {key, value}`: upsert `settings`, `value` JSON-encoded, directly in the DB.
- `note`: ignore.

or a request: `{clock, request{method, path, token|null, headers, body|null}, status, headers, response, rng_dependent?}`.
- `token` goes in `X-KabTak-Token`; null = header not sent.
- `headers` of the response: only `content-type`, `content-disposition`, `vary`, `access-control-*`.
- `<id:N>` is a UUID. Bind each placeholder to the real value the first time it appears in a response; substitute it into later paths, bodies and expected responses (also inside strings such as `detail`). Order inside arrays of seeded rows is stable (categories by name, part types by key).
- `response` `"<binary>"` = export body (see export files for the content format). Non-JSON bodies are strings.
- `rng_dependent`: that plan check draws random residuals. Compare shape, `buffer_min`, `face_value`, `drop` and `p_fit`; `median_min`/`p80_min` will differ with another RNG.
- Compare floats at 1e-9 relative.

The fake LLM used (looks only at the last message, `text`; `stated` = first `(\d+)\s*min`):
1. outcome schema: `{"parts":[{"index":0,"completed_qty":1}]}`
2. `stated` and starts with `"I did "`: `retro_log`, task `{title: text after "I did " up to " for ", category: "DSA", actual_min: stated}`
3. lower-case starts with `"plan "`: `plan_check`; every `([^,:]+?)\s+(\d+)\s*min` in `text[5:]` gives `{title (trimmed), category: "DSA", estimate_min}`; first is `task`, rest `extra_tasks`
4. `stated`: `create_task`, `{title: text up to first ",", category: "DSA", estimate_min: stated, parts: [{type: "practice_problem", quantity: 2}]}`
5. else `{"intent":"unknown"}`

## validation.json
- `http[]`: `{method, path, body|null, status, response?}`. `body` is the exact raw string sent with `content-type: application/json`; null = no body. Each case runs on a fresh copy of a DB holding one `ready` task (estimate 30, one part, `planned_qty` 2, first part type by key), clock at `clock_start`, server started normally. `{task}`, `{taskpart}`, `{cat}` (first category by name), `{part}` (first part type by key) are placeholders to substitute in `path` and `body`; other UUIDs in responses are `<id>`. `response` is stored only for status >= 400: `detail` is a list of `{type, loc, msg}` or a string.
- `llm[]`: `{schema: "ParseResult"|"OutcomeParse", reply, ok}` (parsed model with defaults filled) or `{schema, reply, errors[{type, loc, msg}], error_text}` (`error_text` is pydantic's `str(exc)`, what the repair prompt quoted).

## alembic_0001.sql, alembic_0002.sql
`sqlite3` `iterdump()` of an Alembic-made DB with rows, at revision 0001 and 0002. Both start with `PRAGMA foreign_keys=OFF;` (bundled SQLite enables them by default); run with `execute_batch`. Seeded UUIDs are sequential fakes; other rows have short ids (`task-1`). Numeric settings are stored as bare INTEGER/REAL.

## export.json, export_csv.json
Export of a DB loaded from `alembic_0002.sql`. `export.json` is the exact response body (one line, no trailing newline). `export_csv.json` is `{file name in the zip: file text}`, each starting with U+FEFF and using CRLF. Note Python float text (`1e-05`, `1e+16`, `25.0`) and JSON spacing (`", "`, `": "`).

## prompts.json
`<id:N>` placeholders as above (`categories`, `part_types` map name/key to them). Real prompts contain names, not ids.
- `system_no_corrections`: parse system prompt on a fresh DB. `system_with_corrections`: after adding `corrections_oldest_first` (12 rows; only the 10 newest are used). `user_message`: the second message.
- `parse[]`: `{name, text, llm_reply|null, response}` = full chat response for that reply (null = all providers failed, with a completer that has no `has_any_key`).
- `outcome`: `{text, planned[], system, cases[{llm_reply, response}]}`.
- `chain`: two `complete_json(ParseResult)` calls with keys `gsk-SECRET-one`, `csk-SECRET-two`, `gem-SECRET-three` and base messages `system "S"`, `user "U"`. `requests[]` are the HTTP calls in order. Replies served, in order: (1) 200 content `{"intent":"create_task","task":{"title":"t","estimate_min":"soon"}}`; (2) 200 content `not json`; (3) 401 `{"error":{"message":"bad key gsk-SECRET-one zzz…(600 z)"}}`; (4) 200 `application/json` body `{oops`; (5) 200 `text/html` `<html></html>`; (6) 200 content `{"intent":"unknown"}`, usage 11/3. `llm_calls[].error` text is Python-specific: match redaction, the 500-char cut and which rows fail, not the wording.

## Not captured
- Random draws (`synthetic`, plan check residuals): different RNG in Rust.
- Exact wording of transport/SDK errors in `llm_calls.error`.
- 60 s heartbeat timer, shutdown drain, real clock, Windows vault: not part of this data.
