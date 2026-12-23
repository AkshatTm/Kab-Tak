use fancy_regex::Regex;
use kabtak_backend::Result;
use kabtak_backend::llm::{Check, Completer, Message};
use serde_json::{Value, json};

pub struct FakeLlm;

impl Completer for FakeLlm {
    fn complete_raw(
        &self,
        schema: &'static str,
        messages: &[Message],
        check: &mut Check<'_>,
    ) -> Result<Option<String>> {
        let text = messages.last().map_or("", |m| m.content.as_str());
        let reply = answer(schema, text).to_string();
        Ok(check(&reply).is_ok().then_some(reply))
    }
}

fn answer(schema: &str, text: &str) -> Value {
    if schema == "OutcomeParse" {
        return json!({"parts": [{"index": 0, "completed_qty": 1}]});
    }
    let stated = captures(r"([0-9]+)\s*min", text)
        .first()
        .and_then(|found| found[0].parse::<i64>().ok());
    if let Some(minutes) = stated
        && let Some(done) = text.strip_prefix("I did ")
    {
        let title = done.split(" for ").next().unwrap_or_default();
        let task = json!({"title": title, "category": "DSA", "actual_min": minutes});
        return json!({"intent": "retro_log", "task": task});
    }
    if text.to_lowercase().starts_with("plan ") {
        let rest: String = text.chars().skip(5).collect();
        let mut listed = captures(r"([^,:]+?)\s+([0-9]+)\s*min", &rest)
            .into_iter()
            .map(|found| {
                let minutes = found[1].parse::<i64>().ok();
                json!({"title": found[0].trim(), "category": "DSA", "estimate_min": minutes})
            });
        let first = listed.next();
        let extra: Vec<Value> = listed.collect();
        return json!({"intent": "plan_check", "task": first, "extra_tasks": extra});
    }
    match stated {
        Some(minutes) => json!({"intent": "create_task", "task": {
            "title": text.split(',').next().unwrap_or_default(),
            "category": "DSA",
            "estimate_min": minutes,
            "parts": [{"type": "practice_problem", "quantity": 2}],
        }}),
        None => json!({"intent": "unknown"}),
    }
}

fn captures(pattern: &str, text: &str) -> Vec<Vec<String>> {
    let Ok(pattern) = Regex::new(pattern) else {
        return Vec::new();
    };
    pattern
        .captures_iter(text)
        .filter_map(std::result::Result::ok)
        .map(|found| {
            (1..found.len())
                .filter_map(|i| found.get(i))
                .map(|group| group.as_str().to_owned())
                .collect()
        })
        .collect()
}
