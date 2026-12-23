use kabtak_backend::Error;
use kabtak_backend::api::schemas::{ChatIn, CorrectionIn, OutcomeIn};
use kabtak_backend::plan::service::PlanIn;
use kabtak_backend::time::At;
use kabtak_backend::timer::inputs::{
    KeepGoingIn, PartIn, PauseIn, RetroIn, StopIn, TaskCreate, TaskPatch,
};
use kabtak_backend::validate::{
    Validate, from_json, parse_body, parse_optional_body, query_date, query_literal,
};
use serde_json::{Value, json};

fn detail<T: Validate + std::fmt::Debug>(body: &str) -> Value {
    let error = parse_body::<T>(body.as_bytes()).unwrap_err();
    assert_eq!(error.status(), 422);
    error.body()["detail"].clone()
}

fn kinds<T: Validate + std::fmt::Debug>(body: &str) -> Vec<String> {
    detail::<T>(body)
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let loc: Vec<String> = e["loc"]
                .as_array()
                .unwrap()
                .iter()
                .map(|part| part.as_str().map_or_else(|| part.to_string(), String::from))
                .collect();
            format!("{} {}", e["type"].as_str().unwrap(), loc.join("."))
        })
        .collect()
}

#[test]
fn body_shape_errors() {
    assert_eq!(
        detail::<TaskCreate>(""),
        json!([{"type": "missing", "loc": ["body"], "msg": "Field required"}])
    );
    for body in ["null", "[]", "\"s\""] {
        assert_eq!(
            detail::<TaskCreate>(body),
            json!([{"type": "model_attributes_type", "loc": ["body"], "msg": "Input should be a valid dictionary or object to extract fields from"}])
        );
    }
    assert_eq!(
        detail::<TaskCreate>("{bad"),
        json!([{"type": "json_invalid", "loc": ["body", 1], "msg": "JSON decode error"}])
    );
}

#[test]
fn all_errors_come_together_in_field_order() {
    assert_eq!(
        kinds::<TaskCreate>(
            r#"{"title":5,"raw_text":1,"estimate_min":"x","tentative":2,"familiarity":"z","parts":{}}"#
        ),
        [
            "string_type body.title",
            "string_type body.raw_text",
            "int_parsing body.estimate_min",
            "bool_parsing body.tentative",
            "literal_error body.familiarity",
            "list_type body.parts",
        ]
    );
    assert_eq!(
        kinds::<TaskCreate>(
            r#"{"title":null,"estimate_min":5.5,"tentative":null,"client_key":"","source":null,"parts":[1,{"planned_qty":0}]}"#
        ),
        [
            "string_type body.title",
            "int_from_float body.estimate_min",
            "bool_type body.tentative",
            "literal_error body.source",
            "model_attributes_type body.parts.0",
            "missing body.parts.1.part_type_id",
            "greater_than body.parts.1.planned_qty",
            "too_short body.client_key",
        ]
    );
    let long = format!(
        r#"{{"title":"","estimate_min":10001,"client_key":"{}","parts":[{{"part_type_id":"a","planned_qty":"inf"}}]}}"#,
        "x".repeat(65)
    );
    assert_eq!(
        kinds::<TaskCreate>(&long),
        [
            "string_too_short body.title",
            "less_than_equal body.estimate_min",
            "finite_number body.parts.0.planned_qty",
            "too_long body.client_key",
        ]
    );
}

#[test]
fn messages_are_pydantic_ones() {
    let got = detail::<TaskCreate>(r#"{"title":"t","source":"x","estimate_min":0}"#);
    assert_eq!(got[0]["msg"], "Input should be greater than 0");
    assert_eq!(got[1]["msg"], "Input should be 'chat', 'retro' or 'manual'");
    let got = detail::<PlanIn>(r#"{"tasks":[],"available_min":0}"#);
    assert_eq!(
        got[0]["msg"],
        "List should have at least 1 item after validation, not 0"
    );
    assert_eq!(got[0]["type"], "too_short");
}

#[test]
fn lax_coercion() {
    let task: TaskCreate =
        parse_body(br#"{"title":"t","estimate_min":" 5 ","tentative":"OFF","nonsense":1}"#)
            .unwrap();
    assert_eq!(
        (task.estimate_min, task.tentative, task.source.as_str()),
        (Some(5), false, "manual")
    );
    let task: TaskCreate =
        parse_body(br#"{"title":"t","estimate_min":"5.0","tentative":1.0}"#).unwrap();
    assert_eq!((task.estimate_min, task.tentative), (Some(5), true));
    let task: TaskCreate = parse_body(br#"{"title":"t","estimate_min":1e3}"#).unwrap();
    assert_eq!(task.estimate_min, Some(1000));
    let task: TaskCreate = parse_body(br#"{"title":"t","estimate_min":true}"#).unwrap();
    assert_eq!(task.estimate_min, Some(1));
    let part: PartIn = parse_body(br#"{"part_type_id":"p","planned_qty":" 2.5 "}"#).unwrap();
    assert_eq!(part.planned_qty, 2.5);
}

#[test]
fn surrogates_are_refused() {
    let got = detail::<TaskCreate>(r#"{"title":"t","raw_text":"a\ud800"}"#);
    assert_eq!(got[0]["type"], "value_error");
    let got = detail::<TaskCreate>(r#"{"title":"a\ud800"}"#);
    assert_eq!(got[0]["type"], "string_unicode");
    assert_eq!(got[0]["loc"], json!(["body", "title"]));
    let pair: TaskCreate = parse_body(br#"{"title":"\ud83d\ude00 \\ud800"}"#).unwrap();
    assert_eq!(pair.title, "\u{1F600} \\ud800");
}

#[test]
fn patch_keeps_absent_and_null_apart() {
    let patch: TaskPatch = parse_body(br#"{"category_id":null,"title":"n"}"#).unwrap();
    assert_eq!(patch.category_id, Some(None));
    assert_eq!(patch.title, Some(Some("n".into())));
    assert_eq!(patch.estimate_min, None);
    assert_eq!(patch.parts, None);
    assert_eq!(
        kinds::<TaskPatch>(r#"{"title":""}"#),
        ["too_short body.title"]
    );
}

#[test]
fn optional_bodies_and_times() {
    assert_eq!(parse_optional_body::<PauseIn>(b"").unwrap(), None);
    assert_eq!(parse_optional_body::<PauseIn>(b"null").unwrap(), None);
    let keep: KeepGoingIn = parse_body(b"{}").unwrap();
    assert!(keep.answers_recovery);
    let pause: PauseIn = parse_body(br#"{"at":1767225600.5}"#).unwrap();
    assert!(matches!(pause.at, Some(At::Aware(_))));
    assert_eq!(
        detail::<PauseIn>(r#"{"at":"nope"}"#)[0]["msg"],
        "Input should be a valid datetime or date, input is too short"
    );
    assert_eq!(kinds::<PauseIn>(r#"{"at":[1]}"#), ["datetime_type body.at"]);
}

#[test]
fn stop_retro_chat_and_correction() {
    assert_eq!(
        kinds::<StopIn>(r#"{"completed_parts":[{}]}"#),
        [
            "missing body.outcome",
            "missing body.completed_parts.0.part_id",
            "missing body.completed_parts.0.completed_qty",
        ]
    );
    assert_eq!(
        kinds::<RetroIn>(r#"{"title":"t","active_min":null}"#),
        ["int_type body.active_min"]
    );
    assert_eq!(
        kinds::<ChatIn>(r#"{"text":"   "}"#),
        ["string_too_short body.text"]
    );
    let chat: ChatIn = parse_body(br#"{"text":"  hi "}"#).unwrap();
    assert_eq!(chat.text, "hi");
    let long = format!(r#"{{"text":"{}"}}"#, "ढ".repeat(4001));
    assert_eq!(kinds::<ChatIn>(&long), ["string_too_long body.text"]);
    assert_eq!(
        kinds::<CorrectionIn>(r#"{"raw_text":"a","llm_output_json":[],"corrected_json":1}"#),
        [
            "dict_type body.llm_output_json",
            "model_attributes_type body.corrected_json"
        ]
    );
}

#[test]
fn query_values() {
    assert_eq!(
        query_date("2026-01-01T00:00:00Z").unwrap().to_string(),
        "2026-01-01"
    );
    for (text, kind) in [
        ("x", "date_from_datetime_parsing"),
        ("2026-13-01", "date_from_datetime_parsing"),
        ("2026-01-01T01:00:00", "date_from_datetime_inexact"),
    ] {
        let body = query_date(text).unwrap_err().body();
        assert_eq!(body["detail"][0]["type"], kind, "{text}");
        assert_eq!(body["detail"][0]["loc"], json!(["query", "date"]));
    }
    assert_eq!(
        query_literal("format", "csv", &["json", "csv"]).unwrap(),
        "csv"
    );
    let error: Error = query_literal("format", "xml", &["json", "csv"]).unwrap_err();
    assert_eq!(
        error.body()["detail"][0]["msg"],
        "Input should be 'json' or 'csv'"
    );
}

#[test]
fn llm_replies_report_every_error_by_type() {
    let error = from_json::<PartIn>(r#"{"planned_qty":"z"}"#).unwrap_err();
    assert!(
        error.starts_with("2 validation errors for PartIn\n"),
        "{error}"
    );
    assert!(
        error.contains("part_type_id\n  Field required [type=missing]"),
        "{error}"
    );
    assert!(error.contains("[type=float_parsing]"), "{error}");
    assert!(
        from_json::<PartIn>("nope")
            .unwrap_err()
            .contains("type=json_invalid")
    );
    assert!(
        from_json::<PartIn>("[1]")
            .unwrap_err()
            .contains("type=model_type")
    );
}

fn outcome<T: Validate + std::fmt::Debug>(body: Option<&str>, optional: bool) -> Option<Error> {
    let bytes = body.unwrap_or_default().as_bytes();
    if optional {
        parse_optional_body::<T>(bytes).err()
    } else {
        parse_body::<T>(bytes).err()
    }
}

#[test]
fn golden_request_validation() {
    let golden: Value = serde_json::from_str(include_str!("../golden/validation.json")).unwrap();
    let mut wrong = Vec::new();
    for case in golden["http"].as_array().unwrap() {
        let method = case["method"].as_str().unwrap();
        let path = case["path"].as_str().unwrap();
        let body = case["body"].as_str().map(|b| {
            b.replace("{cat}", "c")
                .replace("{part}", "p")
                .replace("{taskpart}", "tp")
                .replace("{task}", "t")
        });
        let body = body.as_deref();
        let error = if let Some(text) = path.strip_prefix("/api/tasks?date=") {
            query_date(text).err()
        } else if let Some(text) = path.strip_prefix("/api/export?format=") {
            query_literal("format", text, &["json", "csv"]).err()
        } else {
            match (method, path.rsplit('/').next().unwrap()) {
                ("POST", "tasks") => outcome::<TaskCreate>(body, false),
                ("POST", "retro") => outcome::<RetroIn>(body, false),
                ("PATCH", _) => outcome::<TaskPatch>(body, false),
                ("POST", "pause" | "request-stop") => outcome::<PauseIn>(body, true),
                ("POST", "keep-going") => outcome::<KeepGoingIn>(body, true),
                ("POST", "stop") => outcome::<StopIn>(body, false),
                ("POST", "check") => outcome::<PlanIn>(body, false),
                ("POST", "chat") => outcome::<ChatIn>(body, false),
                ("POST", "outcome") => outcome::<OutcomeIn>(body, false),
                ("POST", "corrections") => outcome::<CorrectionIn>(body, false),
                other => panic!("unmapped {other:?}"),
            }
        };
        let expected = &case["response"]["detail"];
        let got = error.map(|e| e.body()["detail"].clone());
        let matches = match (case["status"] == 422 && expected.is_array(), &got) {
            (true, Some(got)) => got == expected,
            (false, None) => true,
            _ => false,
        };
        if !matches {
            wrong.push(format!(
                "{method} {path} {body:?}\n  want {expected}\n  got {got:?}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{}\n{} wrong",
        wrong.join("\n"),
        wrong.len()
    );
}
