use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use kabtak_backend::Result;
use kabtak_backend::chat::schema::{OutcomeParse, ParseResult};
use kabtak_backend::chat::service::{ChatResponse, ChatService};
use kabtak_backend::db::Db;
use kabtak_backend::db::rows::Correction;
use kabtak_backend::llm::{Check, Completer, Message};
use kabtak_backend::time::from_iso;
use kabtak_backend::timer::inputs::{PartIn, TaskCreate};
use kabtak_backend::timer::service::TaskService;
use kabtak_backend::validate::from_json;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::common::{FakeClock, temp_db};

const VIDEO: &str = "Backtracking Video 2 finish + 2 problems, I think 90 min";
const FALLBACK: &str = "Couldn't understand that — fill the card manually";
const SPEC_SENTENCE: &str = "Video 2, 30 min left on backtracking. Then handwrite both problem codes, then implement them on laptop. I think 1.5 hours.";

#[derive(Default)]
pub struct Scripted {
    pub reply: Mutex<Option<String>>,
    pub messages: Mutex<Vec<Message>>,
    pub calls: AtomicUsize,
    pub keyless: bool,
}

impl Completer for Scripted {
    fn complete_raw(
        &self,
        _schema: &'static str,
        messages: &[Message],
        check: &mut Check<'_>,
    ) -> Result<Option<String>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.messages.lock().unwrap() = messages.to_vec();
        let reply = self.reply.lock().unwrap().clone();
        if let Some(text) = &reply {
            check(text).unwrap();
        }
        Ok(reply)
    }

    fn has_any_key(&self) -> bool {
        !self.keyless
    }
}

pub struct Chat {
    _dir: TempDir,
    pub db: Arc<Db>,
    pub clock: Arc<FakeClock>,
    pub tasks: Arc<TaskService>,
    pub llm: Arc<Scripted>,
    pub service: ChatService,
}

impl Chat {
    pub fn new() -> Self {
        Self::with(Scripted::default())
    }

    pub fn with(llm: Scripted) -> Self {
        let (dir, db, _) = temp_db();
        let clock = FakeClock::new();
        let tasks = Arc::new(TaskService::new(db.clone(), clock.clone()));
        let llm = Arc::new(llm);
        let service = ChatService::new(db.clone(), llm.clone(), tasks.clone());
        Self {
            _dir: dir,
            db,
            clock,
            tasks,
            llm,
            service,
        }
    }

    pub fn script(&self, reply: Option<Value>) {
        *self.llm.reply.lock().unwrap() = reply.map(|r| r.to_string());
    }

    pub fn parse(&self, reply: Value, text: &str) -> ChatResponse {
        self.script(Some(reply));
        self.service.parse(text).unwrap()
    }

    pub fn prompt(&self) -> String {
        self.parse(json!({"intent": "unknown"}), "hello");
        self.llm.messages.lock().unwrap()[0].content.clone()
    }

    pub fn categories(&self) -> HashMap<String, String> {
        let found = self.tasks.categories().unwrap();
        found.into_iter().map(|c| (c.name, c.id)).collect()
    }

    pub fn part_types(&self) -> HashMap<String, String> {
        let found = self.tasks.part_types().unwrap();
        found.into_iter().map(|p| (p.key, p.id)).collect()
    }

    fn correct(&self, raw_text: &str, card: Value, created_at: &str) {
        let row = Correction {
            id: kabtak_backend::db::rows::new_id(),
            raw_text: raw_text.into(),
            llm_output_json: json!({"title": "wrong"}),
            corrected_json: card,
            created_at: from_iso(created_at).unwrap(),
        };
        self.db.write(|tx| row.insert(tx)).unwrap();
    }
}

fn one_task(task: Value) -> Value {
    let mut full = json!({"title": "T"});
    full.as_object_mut()
        .unwrap()
        .extend(task.as_object().unwrap().clone());
    json!({"intent": "create_task", "task": full})
}

fn dumped(reply: &Value) -> Value {
    serde_json::to_value(from_json::<ParseResult>(&reply.to_string()).unwrap()).unwrap()
}

fn estimates(response: &ChatResponse) -> Vec<Option<i64>> {
    response.cards.iter().map(|c| c.estimate_min).collect()
}

fn titles(response: &ChatResponse) -> Vec<&str> {
    response.cards.iter().map(|c| c.title.as_str()).collect()
}

#[test]
fn schema_tolerates_nulls_for_lists_bools_and_confidence() {
    let result = dumped(&json!({
        "intent": "create_task",
        "task": {"title": "x", "parts": null, "tentative": null},
        "extra_tasks": null,
        "confidence": null,
    }));
    assert_eq!(
        (&result["extra_tasks"], &result["confidence"]),
        (&json!([]), &json!(0.0))
    );
    assert_eq!(
        (&result["task"]["parts"], &result["task"]["tentative"]),
        (&json!([]), &json!(false))
    );
}

#[test]
fn schema_rejects_bad_output() {
    let bad = [
        r#"{"intent": "predict"}"#,
        r#"{"intent": null}"#,
        r#"{"intent": "create_task", "task": {"title": "  "}}"#,
        r#"{"intent": "create_task", "task": {"title": "x", "estimate_min": 0}}"#,
        r#"{"intent": "create_task", "task": {"title": "x", "parts": [{"type": "notes", "quantity": 0}]}}"#,
        r#"{"intent": "create_task", "task": {"title": "t", "estimate_min": 100000000000000000000000000}}"#,
        r#"{"intent": "create_task", "task": {"title": "t", "parts": [{"type": "other", "quantity": 1e999}]}}"#,
        r#"{"intent": "create_task", "task": {"title": "t", "parts": [{"type": "other", "quantity": 1e12}]}}"#,
    ];
    for reply in bad {
        assert!(from_json::<ParseResult>(reply).is_err(), "{reply}");
    }
}

#[test]
fn impossible_quantities_are_rejected_by_the_schema() {
    for bad in ["-1", "1e9", "1e999"] {
        let reply = format!(r#"{{"parts": [{{"index": 0, "completed_qty": {bad}}}]}}"#);
        assert!(from_json::<OutcomeParse>(&reply).is_err(), "{bad}");
    }
}

#[test]
fn video_sentence_becomes_one_card_with_ids() {
    let chat = Chat::new();
    let reply = one_task(json!({
        "title": "Backtracking – Video 2 finish + 2 problems",
        "category": "dsa",
        "estimate_min": 90,
        "familiarity": "new",
        "parts": [
            {"type": "video_watch", "quantity": 30, "unit": "content_min"},
            {"type": "Handwrite_Code", "quantity": 2, "unit": "problems"},
            {"type": "implement_code", "quantity": 2},
        ],
    }));
    let response = chat.parse(reply.clone(), VIDEO);
    assert_eq!(
        (response.intent.as_str(), response.parsed),
        ("create_task", true)
    );
    assert!(!response.reply.is_empty());
    assert_eq!(response.cards.len(), 1);
    let card = &response.cards[0];
    assert_eq!(card.title, "Backtracking – Video 2 finish + 2 problems");
    assert_eq!(card.category_id.as_ref(), chat.categories().get("DSA"));
    assert_eq!(
        (card.estimate_min, card.familiarity.as_deref()),
        (Some(90), Some("new"))
    );
    assert_eq!(
        (card.source.as_str(), card.raw_text.as_deref()),
        ("chat", Some(VIDEO))
    );
    let parts = chat.part_types();
    let expected: Vec<PartIn> = [
        ("video_watch", 30.0),
        ("handwrite_code", 2.0),
        ("implement_code", 2.0),
    ]
    .map(|(key, qty)| PartIn {
        part_type_id: parts[key].clone(),
        planned_qty: qty,
    })
    .to_vec();
    assert_eq!(card.parts, expected);
    assert_eq!(response.parse_json, Some(dumped(&reply)));
}

#[test]
fn unknown_category_and_part_type() {
    let chat = Chat::new();
    let reply = one_task(json!({
        "category": "Gardening",
        "parts": [{"type": "juggling", "quantity": 3}],
    }));
    let card = chat.parse(reply, "juggle 3 balls").cards.remove(0);
    assert_eq!(card.category_id, None);
    assert_eq!(card.parts[0].part_type_id, chat.part_types()["other"]);
}

#[test]
fn extra_tasks_become_extra_cards_keeping_tentative() {
    let mut reply = one_task(json!({"title": "A", "estimate_min": 30}));
    reply["extra_tasks"] = json!([{"title": "B", "tentative": true, "estimate_min": 20}]);
    let response = Chat::new().parse(reply, "A 30 min, maybe B 20 min");
    assert_eq!(titles(&response), ["A", "B"]);
    assert_eq!(estimates(&response), [Some(30), Some(20)]);
    assert_eq!(
        response
            .cards
            .iter()
            .map(|c| c.tentative)
            .collect::<Vec<_>>(),
        [false, true]
    );
}

#[test]
fn guard_nulls_invented_estimates() {
    let chat = Chat::new();
    for text in [
        "finish the backtracking video",
        "do my homework",
        "DBMS ka assignment karna hai",
        "kal ke notes banane hain",
        "ek video dekhna hai",
        "mujhe project pe kaam karna hai",
        "do the second assignment today",
    ] {
        let mut reply = one_task(json!({"estimate_min": 45}));
        reply["extra_tasks"] = json!([{"title": "B", "estimate_min": 15}]);
        let response = chat.parse(reply, text);
        assert_eq!(estimates(&response), [None, None], "{text}");
        let stored = response.parse_json.unwrap();
        assert_eq!(stored["task"]["estimate_min"], Value::Null);
        assert_eq!(stored["extra_tasks"][0]["estimate_min"], Value::Null);
    }
}

#[test]
fn guard_keeps_estimates_from_the_users_words() {
    let chat = Chat::new();
    for (text, minutes) in [
        (VIDEO, 90),
        ("DBMS assignment, 1.5 hours", 90),
        ("DBMS assignment ek ghanta", 60),
        ("notes do ghante lagenge", 120),
        ("revision, half an hour", 30),
        ("OS padhna hai, aadha ghanta", 30),
        ("graphs 45m", 45),
        ("fix the bug in a couple of hrs", 120),
        ("das minute ka kaam", 10),
        ("do ghanto lagenge", 120),
        ("kaam ek ghantay ka", 60),
        ("एक घंटा लगेगा", 60),
        ("२० मिनट", 20),
        ("dedh ghanta", 90),
    ] {
        let response = chat.parse(one_task(json!({"estimate_min": minutes})), text);
        assert_eq!(estimates(&response), [Some(minutes)], "{text}");
    }
}

#[test]
fn question_and_unknown_reply_without_cards() {
    let chat = Chat::new();
    for intent in ["question", "unknown"] {
        let asked = json!({"intent": intent, "clarifying_question": "Which one?"});
        let response = chat.parse(asked, "hmm");
        assert_eq!(
            (response.intent.as_str(), response.reply.as_str()),
            (intent, "Which one?")
        );
        assert!(response.cards.is_empty() && response.parsed);
        for silent in [
            json!({"intent": intent}),
            json!({"intent": intent, "clarifying_question": ""}),
        ] {
            assert_eq!(
                chat.parse(silent, "hmm").reply,
                "Tell me the task you want to work on."
            );
        }
    }
}

#[test]
fn unsupported_intents_are_not_available_yet() {
    let chat = Chat::new();
    for intent in ["update_task", "stop_with_outcome"] {
        let response = chat.parse(
            json!({"intent": intent, "task": {"title": "x"}}),
            "something",
        );
        assert_eq!(response.intent, intent);
        assert_eq!(response.reply, "That isn't available yet.");
        assert!(response.cards.is_empty());
    }
}

#[test]
fn a_plan_check_lists_the_tasks_without_saving() {
    let chat = Chat::new();
    let reply = json!({
        "intent": "plan_check",
        "task": {"title": "Graphs", "estimate_min": 40},
        "extra_tasks": [{"title": "Notes", "estimate_min": 25, "tentative": true}],
    });
    let response = chat.parse(reply, "Will graphs 40 min and maybe notes fit in 2 hours?");
    assert_eq!(response.intent, "plan_check");
    assert_eq!(titles(&response), ["Graphs", "Notes"]);
    assert_eq!(estimates(&response), [Some(40), None]);
    assert!(response.cards[1].tentative);
    assert_eq!(response.reply, "Check the list on the Plan tab.");
    assert!(chat.tasks.list_tasks(None).unwrap().is_empty());
    let empty = chat.parse(json!({"intent": "plan_check"}), "will it fit?");
    assert_eq!(empty.reply, "Add your tasks on the Plan tab.");
    assert!(empty.cards.is_empty());
}

#[test]
fn create_task_without_a_task_is_unknown() {
    let response = Chat::new().parse(json!({"intent": "create_task"}), "hmm");
    assert_eq!(response.intent, "unknown");
    assert!(response.cards.is_empty() && !response.reply.is_empty());
}

#[test]
fn completer_failure_gives_a_manual_card() {
    let chat = Chat::new();
    let response = chat.service.parse("  read chapter 4  ").unwrap();
    assert_eq!(
        (
            response.intent.as_str(),
            response.parsed,
            &response.parse_json
        ),
        ("unknown", false, &None)
    );
    assert_eq!(response.reply, FALLBACK);
    assert_eq!(
        response.cards,
        [TaskCreate {
            title: "read chapter 4".into(),
            raw_text: Some("  read chapter 4  ".into()),
            category_id: None,
            estimate_min: None,
            tentative: false,
            familiarity: None,
            source: "chat".into(),
            parts: Vec::new(),
            client_key: None,
        }]
    );
}

#[test]
fn manual_card_title_is_short_and_non_empty() {
    let chat = Chat::new();
    let long = chat.service.parse(&"word ".repeat(200)).unwrap();
    assert!((1..=120).contains(&long.cards[0].title.chars().count()));
    let blank = chat.service.parse("   ").unwrap();
    assert_eq!(blank.cards[0].title, "Untitled task");
}

#[test]
fn failure_without_any_key_says_so() {
    let chat = Chat::with(Scripted {
        keyless: true,
        ..Scripted::default()
    });
    assert_eq!(
        chat.service.parse("x").unwrap().reply,
        format!("{FALLBACK} (no API key is configured)")
    );
}

#[test]
fn prompt_carries_rules_schema_and_lists() {
    let chat = Chat::new();
    let prompt = chat.prompt();
    let messages = chat.llm.messages.lock().unwrap().clone();
    assert_eq!(messages[0].role, "system");
    assert_eq!(messages[1..], [Message::new("user", "hello")]);
    assert!(prompt.contains("Never invent or suggest a duration") && prompt.contains("JSON"));
    for name in chat.categories().keys() {
        assert!(prompt.contains(name.as_str()), "{name}");
    }
    for field in [
        "video_watch (content_min)",
        "other (items)",
        "extra_tasks",
        "estimate_min",
        "clarifying_question",
        "plan_check",
        "shayad",
    ] {
        assert!(prompt.contains(field), "{field}");
    }
    assert!(!prompt.contains("{{") && !prompt.contains("Corrected:"));
}

#[test]
fn few_shot_is_the_latest_ten_corrections_newest_first() {
    let chat = Chat::new();
    for i in 0..12 {
        chat.correct(
            &format!("raw-{i:02}"),
            json!({"title": format!("fixed-{i:02}")}),
            &format!("2026-01-01T00:{i:02}:00+00:00"),
        );
    }
    let prompt = chat.prompt();
    let positions: Vec<usize> = (2..12)
        .rev()
        .map(|i| prompt.find(&format!("Input: \"raw-{i:02}\"")).unwrap())
        .collect();
    assert!(positions.is_sorted());
    for i in 2..12 {
        assert!(prompt.contains(&format!("\"title\": \"fixed-{i:02}\"")));
    }
    for hidden in ["raw-01", "raw-00", "wrong"] {
        assert!(!prompt.contains(hidden), "{hidden}");
    }
}

#[test]
fn an_added_correction_is_stored_and_taught() {
    let chat = Chat::new();
    let card = crate::service::card("fixed", Some(45));
    let id = chat
        .service
        .add_correction("graphs 45 min", None, &card)
        .unwrap();
    let row = chat.db.read(|c| Correction::get(c, &id)).unwrap().unwrap();
    assert_eq!(row.llm_output_json, json!({}));
    assert_eq!(row.corrected_json, serde_json::to_value(&card).unwrap());
    assert!(chat.prompt().contains("Input: \"graphs 45 min\""));
    let second = chat
        .service
        .add_correction("x", Some(&json!({"a": 1})), &card)
        .unwrap();
    let row = chat
        .db
        .read(|c| Correction::get(c, &second))
        .unwrap()
        .unwrap();
    assert_eq!(row.llm_output_json, json!({"a": 1}));
}

#[test]
fn llm_written_durations_never_reach_the_reply() {
    let chat = Chat::new();
    for intent in ["question", "unknown", "create_task"] {
        let task = (intent == "create_task").then(|| json!({"title": "t"}));
        let reply = json!({
            "intent": intent,
            "task": task,
            "clarifying_question": "That usually takes about 45 minutes.",
        });
        let response = chat.parse(reply, "something");
        assert!(!response.reply.contains("45") && !response.reply.is_empty());
    }
    for asked in ["2h?", "कितने घंटे?", "do ghante?", "10 mins?"] {
        let reply = json!({"intent": "question", "clarifying_question": asked});
        assert_ne!(chat.parse(reply, "hmm").reply, asked);
    }
    let question = "How long do you think this will take?";
    let reply = json!({"intent": "question", "clarifying_question": question});
    assert_eq!(chat.parse(reply, "hmm").reply, question);
}

#[test]
fn extra_tasks_alone_still_become_cards() {
    let reply = json!({"intent": "create_task", "extra_tasks": [{"title": "only extra"}]});
    let response = Chat::new().parse(reply, "x 5 min");
    assert_eq!(response.intent, "create_task");
    assert_eq!(titles(&response), ["only extra"]);
}

#[test]
fn huge_stored_correction_does_not_bloat_the_prompt() {
    let chat = Chat::new();
    let parts = vec![json!({"part_type_id": "p", "planned_qty": 1}); 500];
    chat.correct(
        &"y".repeat(100_000),
        json!({"title": "x".repeat(100_000), "parts": parts}),
        "2026-01-01T00:00:00+00:00",
    );
    assert!(chat.prompt().chars().count() < 15_000);
}

fn example_shown(raw_text: &str, card: Value) -> String {
    let chat = Chat::new();
    chat.correct(raw_text, card, "2026-01-01T00:00:00+00:00");
    let prompt = chat.prompt();
    prompt
        .split("## The user's own fixes")
        .nth(1)
        .unwrap()
        .to_owned()
}

#[test]
fn few_shot_estimates_obey_the_guard() {
    let hidden = example_shown(
        "solve the graph sheet",
        json!({"title": "t", "estimate_min": 45}),
    );
    assert!(hidden.contains("\"estimate_min\": null") && !hidden.contains("45"));
    let kept = example_shown(
        "graph sheet, 1 hour",
        json!({"title": "t", "estimate_min": 60}),
    );
    assert!(kept.contains("\"estimate_min\": 60"));
    let chat = Chat::new();
    let id = chat.part_types()["video_watch"].clone();
    chat.correct(
        "watch a 25 min video",
        json!({"title": "t", "estimate_min": 25, "parts": [{"part_type_id": id, "planned_qty": 25}]}),
        "2026-01-01T00:00:00+00:00",
    );
    assert!(chat.prompt().contains("\"estimate_min\": null, \"familiarity\": null, \"tentative\": false, \"parts\": [{\"type\": \"video_watch\""));
}

#[test]
fn estimate_must_equal_a_duration_the_user_gave() {
    let chat = Chat::new();
    let watch = "Watch a 25 minute DSA video on tries";
    let both = "25 min video, total 35 min";
    for (text, answer, video, kept) in [
        (watch, 25, Some(25), None),
        (watch, 25, None, None),
        ("Watch the tries video for 30 min", 30, Some(30), None),
        ("Solve 3 problems", 40, None, None),
        ("Solve 3 problems in 1 hour", 40, None, None),
        (SPEC_SENTENCE, 90, Some(30), Some(90)),
        (SPEC_SENTENCE, 30, Some(30), None),
        (both, 25, Some(25), None),
        (both, 35, Some(25), Some(35)),
    ] {
        let parts: Vec<Value> = video
            .iter()
            .map(|qty| json!({"type": "video_watch", "quantity": qty}))
            .collect();
        let reply = one_task(json!({"estimate_min": answer, "parts": parts}));
        let response = chat.parse(reply, text);
        assert_eq!(estimates(&response), [kept], "{text} {answer}");
        assert_eq!(
            response.parse_json.unwrap()["task"]["estimate_min"],
            json!(kept)
        );
    }
}

#[test]
fn video_length_of_one_task_is_not_the_estimate_of_another() {
    let mut reply =
        one_task(json!({"title": "A", "parts": [{"type": "video_watch", "quantity": 20}]}));
    reply["extra_tasks"] = json!([{"title": "B", "estimate_min": 20}]);
    let response = Chat::new().parse(reply, "watch for 20 min, then B");
    assert_eq!(estimates(&response), [None, None]);
}

#[test]
fn titles_never_carry_a_duration_the_user_did_not_say() {
    let chat = Chat::new();
    let text = "Watch a 25 minute video on tries";
    for (title, shown) in [
        ("Backtracking (45 min)", "Backtracking"),
        ("Backtracking - about 2 hours", "Backtracking"),
        ("1 hour graph revision", "graph revision"),
        ("Tries 25 min video", "Tries 25 min video"),
        ("45 minutes", text),
    ] {
        let response = chat.parse(one_task(json!({"title": title})), text);
        assert_eq!(titles(&response), [shown]);
        assert_eq!(response.parse_json.unwrap()["task"]["title"], shown);
    }
}

#[test]
fn prompt_examples_are_valid_and_follow_adr_0004() {
    let chat = Chat::new();
    let prompt = chat.prompt();
    let block = prompt.split("## Worked examples").nth(1).unwrap();
    let block = block.split("\n## ").next().unwrap();
    let lines = |prefix: &str| -> Vec<&str> {
        block
            .lines()
            .filter_map(|l| l.strip_prefix(prefix))
            .collect()
    };
    let (inputs, outputs) = (lines("Input: "), lines("Output: "));
    assert_eq!(inputs.len(), outputs.len());
    assert!((3..=4).contains(&inputs.len()));
    assert_eq!(
        serde_json::from_str::<String>(inputs[0]).unwrap(),
        SPEC_SENTENCE
    );
    let (categories, part_types) = (chat.categories(), chat.part_types());
    let mut said = Vec::new();
    for (input, output) in inputs.iter().zip(&outputs) {
        let text: String = serde_json::from_str(input).unwrap();
        let reply: Value = serde_json::from_str(output).unwrap();
        let result = dumped(&reply);
        assert_eq!(
            chat.parse(reply, &text).parse_json,
            Some(result.clone()),
            "{text}"
        );
        let extra = result["extra_tasks"].as_array().unwrap();
        for task in std::iter::once(&result["task"]).chain(extra) {
            assert!(categories.contains_key(task["category"].as_str().unwrap()));
            for part in task["parts"].as_array().unwrap() {
                assert!(part_types.contains_key(part["type"].as_str().unwrap()));
            }
            said.push(task["estimate_min"].clone());
        }
    }
    assert_eq!(said[0], json!(90));
    assert!(said.contains(&Value::Null) && inputs.iter().any(|i| i.contains("ghant")));
    for word in [
        "\"both\"",
        "dedh",
        "dhai",
        "aadha",
        "sava",
        "never the estimate",
    ] {
        assert!(prompt.contains(word), "{word}");
    }
}

fn golden() -> Value {
    serde_json::from_str(include_str!("../golden/prompts.json")).unwrap()
}

fn bound(value: &Value, golden: &Value, chat: &Chat) -> String {
    let mut text = value.to_string();
    for (table, actual) in [
        ("categories", chat.categories()),
        ("part_types", chat.part_types()),
    ] {
        for (name, placeholder) in golden[table].as_object().unwrap() {
            text = text.replace(&placeholder.to_string(), &json!(actual[name]).to_string());
        }
    }
    text
}

fn bound_value(value: &Value, golden: &Value, chat: &Chat) -> Value {
    serde_json::from_str(&bound(value, golden, chat)).unwrap()
}

#[test]
fn golden_system_prompts_match() {
    let golden = golden();
    let chat = Chat::new();
    assert_eq!(chat.prompt(), golden["system_no_corrections"]);
    for row in golden["corrections_oldest_first"].as_array().unwrap() {
        chat.correct(
            row["raw_text"].as_str().unwrap(),
            bound_value(&row["corrected_json"], &golden, &chat),
            row["created_at"].as_str().unwrap(),
        );
    }
    chat.parse(json!({"intent": "unknown"}), "next one");
    let messages = chat.llm.messages.lock().unwrap().clone();
    assert_eq!(messages[0].content, golden["system_with_corrections"]);
    assert_eq!(
        serde_json::to_value(&messages[1]).unwrap(),
        golden["user_message"]
    );
}

#[test]
fn golden_parse_cases_match() {
    let golden = golden();
    let chat = Chat::new();
    for case in golden["parse"].as_array().unwrap() {
        chat.script(Some(case["llm_reply"].clone()).filter(|r| !r.is_null()));
        let response = chat.service.parse(case["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(response).unwrap(),
            bound_value(&case["response"], &golden, &chat),
            "{}",
            case["name"]
        );
    }
}
