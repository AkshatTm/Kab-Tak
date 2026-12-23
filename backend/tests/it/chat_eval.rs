use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use kabtak_backend::chat::service::ChatService;
use kabtak_backend::db::rows::LlmCall;
use kabtak_backend::llm::Completer;
use kabtak_backend::llm::chain::LlmChain;
use kabtak_backend::llm::config::{ProviderKeys, load_config};
use kabtak_backend::llm::vault::SystemStore;
use kabtak_backend::timer::service::TaskService;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::common::{FakeClock, temp_db};

const PACE_S: u64 = 15;
const FIXTURE: &str = include_str!("../fixtures/chat_eval.jsonl");
pub const FIELDS: [&str; 7] = [
    "intent",
    "n_tasks",
    "category",
    "estimate_min",
    "tentative",
    "familiarity",
    "parts",
];
const THRESHOLD: f64 = 0.90;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GoldPart {
    #[serde(rename = "type")]
    pub kind: String,
    pub quantity: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GoldTask {
    #[serde(deserialize_with = "Option::deserialize")]
    pub category: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub estimate_min: Option<i64>,
    pub tentative: bool,
    #[serde(deserialize_with = "Option::deserialize")]
    pub familiarity: Option<String>,
    pub parts: Vec<GoldPart>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GoldLine {
    pub text: String,
    pub intent: String,
    pub tasks: Vec<GoldTask>,
    #[serde(default)]
    pub lang: Option<String>,
}

fn checked(line: GoldLine) -> GoldLine {
    assert!(["create_task", "question", "unknown"].contains(&line.intent.as_str()));
    assert!(matches!(line.lang.as_deref(), None | Some("hinglish")));
    for task in &line.tasks {
        assert!(task.estimate_min.is_none_or(|m| m > 0));
        assert!(matches!(
            task.familiarity.as_deref(),
            None | Some("new" | "familiar")
        ));
        assert!(task.parts.iter().all(|p| p.quantity > 0.0));
    }
    line
}

pub fn gold_line(value: Value) -> GoldLine {
    checked(serde_json::from_value(value).unwrap())
}

pub fn load_gold() -> Vec<GoldLine> {
    FIXTURE
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| checked(serde_json::from_str(line).unwrap()))
        .collect()
}

#[derive(Default)]
pub struct Report {
    pub correct: [u32; 7],
    pub total: [u32; 7],
    pub mismatches: Vec<String>,
}

impl Report {
    pub fn overall(&self) -> f64 {
        f64::from(self.correct.iter().sum::<u32>())
            / f64::from(self.total.iter().sum::<u32>().max(1))
    }

    fn add(&mut self, field: usize, text: &str, want: &Value, got: &Value, ok: bool) {
        self.total[field] += 1;
        self.correct[field] += u32::from(ok);
        if !ok {
            self.mismatches.push(format!(
                "{text:?} [{}] want {want}, got {got}",
                FIELDS[field]
            ));
        }
    }

    pub fn passes(&self) -> bool {
        self.overall() >= THRESHOLD
            && self
                .correct
                .iter()
                .zip(self.total)
                .all(|(&c, t)| f64::from(c) >= THRESHOLD * f64::from(t))
    }

    fn table(&self) -> String {
        let overall = (
            "overall",
            self.correct.iter().sum(),
            self.total.iter().sum(),
        );
        let rows = FIELDS
            .iter()
            .enumerate()
            .map(|(i, &name)| (name, self.correct[i], self.total[i]))
            .chain([overall]);
        rows.map(|(name, c, t): (&str, u32, u32)| {
            let share = 100.0 * f64::from(c) / f64::from(t.max(1));
            format!("{name:<13} {c:>3}/{t:<3} {share:5.1}%")
        })
        .collect::<Vec<_>>()
        .join("\n")
    }
}

fn comparable(field: &str, value: &Value) -> Value {
    match field {
        "parts" => {
            let parts: HashSet<String> = value
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| format!("{}:{:?}", p["type"], p["quantity"].as_f64()))
                .collect();
            let mut sorted: Vec<String> = parts.into_iter().collect();
            sorted.sort();
            json!(sorted)
        }
        "category" => value
            .as_str()
            .map_or_else(|| value.clone(), |name| json!(name.to_lowercase())),
        _ => value.clone(),
    }
}

pub fn score(cases: &[(GoldLine, Option<Value>)]) -> Report {
    let mut report = Report::default();
    for (gold, parsed) in cases {
        let mut intent = Value::Null;
        let mut tasks = Vec::new();
        if let Some(parsed) = parsed {
            intent = parsed["intent"].clone();
            let extra = parsed["extra_tasks"].as_array().into_iter().flatten();
            tasks = std::iter::once(&parsed["task"])
                .chain(extra)
                .filter(|t| !t.is_null())
                .collect();
            if intent == "question" || intent == "unknown" {
                tasks.clear();
            }
        }
        let n_tasks = json!(parsed.as_ref().map(|_| tasks.len()));
        let want_intent = json!(gold.intent);
        report.add(0, &gold.text, &want_intent, &intent, intent == want_intent);
        let want_n = json!(gold.tasks.len());
        report.add(1, &gold.text, &want_n, &n_tasks, n_tasks == want_n);
        for (i, want_task) in gold.tasks.iter().enumerate() {
            let want = serde_json::to_value(want_task).unwrap();
            let got = tasks.get(i);
            for (field, name) in FIELDS.iter().enumerate().skip(2) {
                let value = got.map_or(Value::Null, |t| t[*name].clone());
                let ok =
                    got.is_some() && comparable(name, &value) == comparable(name, &want[*name]);
                let shown = got.map_or_else(|| json!("<missing task>"), |_| value);
                let label = format!("{} #{}", gold.text, i + 1);
                report.add(field, &label, &want[*name], &shown, ok);
            }
        }
    }
    report
}

pub fn provider_table(calls: &[(String, bool)], providers: &[&str]) -> String {
    let mut rows = vec![format!("{:<10} {:>4} {:>7}", "provider", "ok", "failed")];
    for name in providers {
        let results: Vec<bool> = calls
            .iter()
            .filter(|(provider, _)| provider == name)
            .map(|&(_, ok)| ok)
            .collect();
        let ok = results.iter().filter(|&&ok| ok).count();
        rows.push(format!("{name:<10} {ok:>4} {:>7}", results.len() - ok));
    }
    rows.join("\n")
}

fn live_keys() -> ProviderKeys {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../.env");
    let mut env: std::collections::HashMap<String, String> = dotenvy::from_path_iter(file)
        .map(|found| found.filter_map(Result::ok).collect())
        .unwrap_or_default();
    env.extend(std::env::vars().filter(|(_, value)| !value.is_empty()));
    ProviderKeys::new(env, Box::new(SystemStore))
}

#[test]
#[ignore = "live: calls the real LLM providers"]
fn live_chat_eval() {
    let (_dir, db, _) = temp_db();
    let config = load_config().unwrap();
    let providers: Vec<String> = config.providers.iter().map(|p| p.name.clone()).collect();
    let chain = Arc::new(LlmChain::new(config, live_keys(), db.clone()));
    assert!(
        chain.has_any_key(),
        "no LLM key: set GROQ_API_KEY, CEREBRAS_API_KEY or GEMINI_API_KEY in .env"
    );
    let tasks = Arc::new(TaskService::new(db.clone(), FakeClock::new()));
    let service = ChatService::new(db.clone(), chain, tasks);

    let mut cases = Vec::new();
    for gold in load_gold() {
        if !cases.is_empty() {
            std::thread::sleep(Duration::from_secs(PACE_S));
        }
        let response = service.parse(&gold.text).unwrap();
        let parsed = response.parse_json.filter(|_| response.parsed);
        cases.push((gold, parsed));
    }

    let report = score(&cases);
    println!("\n{}", report.table());
    let calls: Vec<(String, bool)> = db
        .read(|c| LlmCall::select(c, "", []))
        .unwrap()
        .into_iter()
        .map(|c| (c.provider, c.ok))
        .collect();
    let names: Vec<&str> = providers.iter().map(String::as_str).collect();
    println!("\n{}", provider_table(&calls, &names));
    println!("\n{} mismatches:", report.mismatches.len());
    println!("{}", report.mismatches.join("\n"));
    assert!(
        report.passes(),
        "a field or the overall figure is under {THRESHOLD}"
    );
}
