use std::collections::HashSet;

use kabtak_backend::chat::durations::stated_estimate;
use serde_json::{Value, json};

use crate::chat_eval::{GoldLine, gold_line, load_gold, provider_table, score};

const CATEGORIES: [&str; 5] = [
    "DSA",
    "Theory subject",
    "Assignment",
    "Project coding",
    "Admin",
];
const PART_TYPES: [&str; 9] = [
    "video_watch",
    "read_theory",
    "handwrite_code",
    "implement_code",
    "practice_problem",
    "notes",
    "assignment",
    "project_coding",
    "other",
];
const SPEC_SENTENCE: &str = "Video 2, 30 min left on backtracking. Then handwrite both problem codes, then implement them on laptop. I think 1.5 hours.";

#[test]
fn fixture_is_valid_and_covers_required_cases() {
    let gold = load_gold();
    let tasks: Vec<_> = gold.iter().flat_map(|line| &line.tasks).collect();
    assert!(gold.len() >= 25);
    let texts: HashSet<&str> = gold.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts.len(), gold.len());
    let unstated = gold
        .iter()
        .filter(|line| line.tasks.iter().any(|t| t.estimate_min.is_none()));
    assert!(unstated.count() >= 6);
    assert!(
        gold.iter()
            .filter(|line| line.lang.as_deref() == Some("hinglish"))
            .count()
            >= 3
    );
    let used: HashSet<&str> = tasks.iter().filter_map(|t| t.category.as_deref()).collect();
    assert_eq!(used, HashSet::from(CATEGORIES));
    assert!(
        tasks
            .iter()
            .flat_map(|t| &t.parts)
            .all(|p| PART_TYPES.contains(&p.kind.as_str()))
    );
    for line in &gold {
        assert_eq!(
            !line.tasks.is_empty(),
            line.intent == "create_task",
            "{}",
            line.text
        );
    }
}

fn gold() -> GoldLine {
    let task = json!({
        "category": "DSA",
        "estimate_min": 90,
        "tentative": false,
        "familiarity": null,
        "parts": [
            {"type": "video_watch", "quantity": 30},
            {"type": "practice_problem", "quantity": 2},
        ],
    });
    let mut second = task.clone();
    second["tentative"] = json!(true);
    gold_line(json!({"text": "t", "intent": "create_task", "tasks": [task, second]}))
}

fn task_of(line: &GoldLine, i: usize) -> Value {
    serde_json::to_value(&line.tasks[i]).unwrap()
}

#[test]
fn score_perfect_match_ignores_part_order_and_extra_keys() {
    let gold = gold();
    let (mut first, second) = (task_of(&gold, 0), task_of(&gold, 1));
    first["title"] = json!("anything");
    let parts = first["parts"].as_array_mut().unwrap();
    parts.reverse();
    parts.iter_mut().for_each(|p| p["unit"] = json!("x"));
    let predicted = json!({"intent": "create_task", "task": first, "extra_tasks": [second]});
    let report = score(&[(gold, Some(predicted))]);
    assert_eq!(report.correct, report.total);
    assert_eq!(report.total, [1, 1, 2, 2, 2, 2, 2]);
    assert_eq!(report.overall(), 1.0);
    assert!(report.mismatches.is_empty());
}

#[test]
fn score_counts_wrong_field_and_missing_task() {
    let gold = gold();
    let mut first = task_of(&gold, 0);
    first["estimate_min"] = json!(60);
    first["parts"] = json!([]);
    let predicted = json!({"intent": "create_task", "task": first, "extra_tasks": []});
    let report = score(&[(gold, Some(predicted))]);
    assert_eq!(report.correct, [1, 0, 1, 0, 1, 1, 0]);
    assert_eq!(report.overall(), 4.0 / 12.0);
    assert_eq!(report.mismatches.len(), 8);
}

#[test]
fn score_failed_parse_counts_everything_wrong() {
    let chatter = gold_line(json!({"text": "hi", "intent": "unknown", "tasks": []}));
    let report = score(&[(gold(), None), (chatter, None)]);
    assert_eq!(report.correct.iter().sum::<u32>(), 0);
    assert_eq!(report.total.iter().sum::<u32>(), 14);
    assert_eq!(report.overall(), 0.0);
}

#[test]
fn gate_fails_when_one_field_is_bad_even_if_overall_passes() {
    let cases: Vec<(GoldLine, Option<Value>)> = load_gold()
        .into_iter()
        .map(|line| {
            let tasks: Vec<Value> = (0..line.tasks.len())
                .map(|i| {
                    let mut task = task_of(&line, i);
                    task["familiarity"] = Value::Null;
                    task
                })
                .collect();
            let predicted = json!({
                "intent": line.intent,
                "task": tasks.first(),
                "extra_tasks": tasks.get(1..).unwrap_or_default(),
            });
            (line, Some(predicted))
        })
        .collect();
    let report = score(&cases);
    assert!(report.overall() >= 0.90 && !report.passes());
}

#[test]
fn fixture_covers_the_review_cases() {
    let gold = load_gold();
    let tasks: Vec<_> = gold.iter().flat_map(|line| &line.tasks).collect();
    assert!(gold.iter().any(|line| line.text == SPEC_SENTENCE));
    let both = tasks
        .iter()
        .filter(|t| t.estimate_min.is_some() && t.parts.iter().any(|p| p.kind == "video_watch"));
    assert!(both.count() >= 7);
    let unsaid = tasks.iter().filter(|t| t.familiarity.is_none()).count();
    assert!((unsaid as f64) < 0.9 * tasks.len() as f64);
    let values: HashSet<Option<&str>> = tasks.iter().map(|t| t.familiarity.as_deref()).collect();
    assert_eq!(values, HashSet::from([None, Some("new"), Some("familiar")]));
}

#[test]
fn every_gold_estimate_survives_the_code_guard() {
    for line in load_gold() {
        let videos: Vec<f64> = line
            .tasks
            .iter()
            .flat_map(|t| &t.parts)
            .filter(|p| p.kind == "video_watch")
            .map(|p| p.quantity)
            .collect();
        for task in &line.tasks {
            let kept = stated_estimate(task.estimate_min, &line.text, &videos);
            assert_eq!(kept, task.estimate_min, "{}", line.text);
        }
    }
}

#[test]
fn provider_table_shows_every_provider() {
    let calls = [
        ("groq", true),
        ("groq", false),
        ("groq", true),
        ("cerebras", false),
    ]
    .map(|(name, ok)| (name.to_owned(), ok));
    let table = provider_table(&calls, &["groq", "cerebras", "gemini"]);
    let rows: Vec<Vec<&str>> = table
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert_eq!(
        rows,
        [
            ["groq", "2", "1"],
            ["cerebras", "0", "1"],
            ["gemini", "0", "0"]
        ]
    );
}
