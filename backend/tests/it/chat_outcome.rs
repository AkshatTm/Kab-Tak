#[path = "../../src/bin/kabtak-dev/fake.rs"]
pub mod fake;

use std::sync::Arc;

use kabtak_backend::Error;
use kabtak_backend::chat::service::{ChatService, OutcomeResponse};
use kabtak_backend::llm::Message;
use kabtak_backend::timer::inputs::{CompletedPart, PartIn};
use kabtak_backend::timer::service::TaskView;
use serde_json::{Value, json};

use crate::chat_service::Chat;
use crate::service::card;

fn task_with(chat: &Chat, parts: &[(&str, f64)]) -> TaskView {
    let types = chat.part_types();
    let mut data = card("t", Some(30));
    data.parts = parts
        .iter()
        .map(|&(key, planned_qty)| PartIn {
            part_type_id: types[key].clone(),
            planned_qty,
        })
        .collect();
    chat.tasks.create_task(&data).unwrap()
}

fn two_parts(chat: &Chat) -> TaskView {
    task_with(chat, &[("handwrite_code", 2.0), ("implement_code", 2.0)])
}

fn ask(chat: &Chat, view: &TaskView, reply: Option<Value>) -> OutcomeResponse {
    chat.script(reply);
    chat.service
        .parse_outcome(&view.task.id, "only implemented one")
        .unwrap()
}

#[test]
fn quantities_map_to_part_ids_and_nothing_is_saved() {
    let chat = Chat::new();
    let view = two_parts(&chat);
    let body = ask(
        &chat,
        &view,
        Some(json!({"parts": [{"index": 1, "completed_qty": 1}]})),
    );
    assert!(body.parsed);
    assert_eq!(body.reply, "Check what got done, then save.");
    assert_eq!(
        body.parts,
        [CompletedPart {
            part_id: view.parts[1].id.clone(),
            completed_qty: 1.0
        }]
    );
    let after = chat.tasks.get_task(&view.task.id).unwrap();
    assert_eq!(after.parts[1].completed_qty, None);
    assert_eq!(after.task.status, "ready");
    let messages = chat.llm.messages.lock().unwrap().clone();
    assert!(
        messages[0]
            .content
            .contains("0. handwrite_code, planned 2 problems")
    );
    assert!(
        messages[0]
            .content
            .contains("1. implement_code, planned 2 problems")
    );
    assert_eq!(
        messages[1..],
        [Message::new("user", "only implemented one")]
    );
    let prompt = messages[0].content.to_lowercase();
    assert!(!prompt.contains("estimate") && !prompt.contains("predict"));
}

#[test]
fn unknown_and_repeated_indices_are_dropped() {
    let chat = Chat::new();
    let view = two_parts(&chat);
    let reply = json!({"parts": [
        {"index": 7, "completed_qty": 1},
        {"index": -1, "completed_qty": 1},
        {"index": 0, "completed_qty": 2},
        {"index": 0, "completed_qty": 1},
    ]});
    assert_eq!(
        ask(&chat, &view, Some(reply)).parts,
        [CompletedPart {
            part_id: view.parts[0].id.clone(),
            completed_qty: 2.0
        }]
    );
}

#[test]
fn llm_failure_is_not_an_error() {
    let chat = Chat::new();
    let body = ask(&chat, &two_parts(&chat), None);
    assert_eq!(
        (body.reply.as_str(), body.parsed),
        ("Couldn't read that. Fill in what got done.", false)
    );
    assert!(body.parts.is_empty());
}

#[test]
fn no_parts_and_unknown_task() {
    let chat = Chat::new();
    let bare = task_with(&chat, &[]);
    assert!(matches!(
        chat.service.parse_outcome(&bare.task.id, "x"),
        Err(Error::BadInput(text)) if text == "this task has no parts"
    ));
    assert!(matches!(
        chat.service.parse_outcome("nope", "x"),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn planned_quantities_are_written_like_pythons_general_format() {
    let chat = Chat::new();
    let view = task_with(
        &chat,
        &[
            ("notes", 2.5),
            ("notes", 100_000.0),
            ("notes", 0.000_01),
            ("notes", 0.000_1),
            ("notes", 1.0 / 3.0),
            ("notes", 99_999.999),
        ],
    );
    ask(&chat, &view, None);
    let prompt = chat.llm.messages.lock().unwrap()[0].content.clone();
    for (i, shown) in ["2.5", "100000", "1e-05", "0.0001", "0.333333", "100000"]
        .iter()
        .enumerate()
    {
        assert!(
            prompt.contains(&format!("{i}. notes, planned {shown} pages")),
            "{shown}"
        );
    }
}

#[test]
fn golden_outcome_cases_match() {
    let golden: Value = serde_json::from_str(include_str!("../golden/prompts.json")).unwrap();
    let outcome = &golden["outcome"];
    let chat = Chat::new();
    let planned = outcome["planned"].as_array().unwrap();
    let names = golden["part_types"].as_object().unwrap();
    let wanted: Vec<(&str, f64)> = planned
        .iter()
        .map(|part| {
            let (key, _) = names
                .iter()
                .find(|(_, id)| **id == part["part_type_id"])
                .unwrap();
            (key.as_str(), part["planned_qty"].as_f64().unwrap())
        })
        .collect();
    let view = task_with(&chat, &wanted);
    for case in outcome["cases"].as_array().unwrap() {
        chat.script(Some(case["llm_reply"].clone()).filter(|r| !r.is_null()));
        let text = outcome["text"].as_str().unwrap();
        let response = chat.service.parse_outcome(&view.task.id, text).unwrap();
        let mut expected = case["response"].clone();
        for part in expected["parts"].as_array_mut().unwrap() {
            let at = planned
                .iter()
                .position(|p| p["id"] == part["part_id"])
                .unwrap();
            part["part_id"] = json!(view.parts[at].id);
        }
        assert_eq!(serde_json::to_value(response).unwrap(), expected);
        let messages = chat.llm.messages.lock().unwrap();
        assert_eq!(messages[0].content, outcome["system"]);
    }
}

#[test]
fn the_dev_fake_answers_as_documented() {
    let chat = Chat::new();
    let service = ChatService::new(chat.db.clone(), Arc::new(fake::FakeLlm), chat.tasks.clone());
    let made = service.parse("Graph problems, 40 min").unwrap();
    assert_eq!(made.cards.len(), 1);
    let graphs = &made.cards[0];
    assert_eq!(
        (graphs.title.as_str(), graphs.estimate_min),
        ("Graph problems", Some(40))
    );
    assert_eq!(graphs.category_id.as_ref(), chat.categories().get("DSA"));
    assert_eq!(
        graphs.parts,
        [PartIn {
            part_type_id: chat.part_types()["practice_problem"].clone(),
            planned_qty: 2.0
        }]
    );
    let view = chat.tasks.create_task(graphs).unwrap();
    let done = service.parse_outcome(&view.task.id, "one").unwrap();
    assert_eq!(done.parts[0].completed_qty, 1.0);

    let retro = service.parse("I did CN unit 1 for about 40 min").unwrap();
    assert_eq!(retro.intent, "retro_log");
    assert_eq!(
        (
            retro.retro_cards[0].title.as_str(),
            retro.retro_cards[0].active_min
        ),
        ("CN unit 1", Some(40))
    );

    let plan = service.parse("Plan graphs 40 min, notes 25 min").unwrap();
    assert_eq!(plan.intent, "plan_check");
    let listed: Vec<_> = plan
        .cards
        .iter()
        .map(|c| (c.title.as_str(), c.estimate_min))
        .collect();
    assert_eq!(listed, [("graphs", Some(40)), ("notes", Some(25))]);

    for text in ["hello", "plan nothing"] {
        let other = service.parse(text).unwrap();
        assert!(other.cards.is_empty(), "{text}");
    }
}
