use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use chrono::{DateTime, Utc};
use fancy_regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};

use crate::api::schemas::TaskOut;
use crate::chat::durations::{find_durations, stated_estimate, strip_unsaid};
use crate::chat::fastpath::{Command, match_command};
use crate::chat::schema::{Intent, OutcomeParse, ParseResult, ParsedTask};
use crate::db::Db;
use crate::db::rows::{Category, Correction, PartType, new_id};
use crate::llm::{Completer, Message, complete_json};
use crate::pyjson::dumps;
use crate::time::truncate;
use crate::timer::inputs::{CompletedPart, PartIn, PauseIn, RetroCard, TaskCreate};
use crate::timer::machine::Status;
use crate::timer::service::{TaskService, TaskView};
use crate::{Error, Result};

const FEW_SHOT: i64 = 10;
const TITLE_MAX: usize = 120;
const EXAMPLE_MAX: usize = 500;
const PARTS_MAX: usize = 10;
const FAILED: &str = "Couldn't understand that — fill the card manually";
const PARSE_PROMPT: &str = include_str!("../../prompts/parse_task.md");
const OUTCOME_PROMPT: &str = include_str!("../../prompts/stop_outcome.md");

static TIME_UNIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?<![\p{L}\p{N}_])(?:minutes?|mins?|minat|hours?|hrs?|ghant(?:a|e|ay|o|on))(?![\p{L}\p{N}_])|\d\s*[mh](?![\p{L}\p{N}_])|घंट|मिनट")
        .expect("valid pattern")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Needs {
    Outcome,
    ResolveRunning,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatResponse {
    pub intent: String,
    pub reply: String,
    pub cards: Vec<TaskCreate>,
    pub parsed: bool,
    pub parse_json: Option<Value>,
    pub retro_cards: Vec<RetroCard>,
    pub command: Option<Command>,
    pub needs: Option<Needs>,
    pub preset: Option<String>,
    pub task: Option<TaskOut>,
    pub running_task: Option<TaskOut>,
    #[serde(serialize_with = "crate::time::api_opt")]
    pub stop_at: Option<DateTime<Utc>>,
}

impl ChatResponse {
    fn new(intent: &str, reply: impl Into<String>) -> Self {
        Self {
            intent: intent.into(),
            reply: reply.into(),
            cards: Vec::new(),
            parsed: true,
            parse_json: None,
            retro_cards: Vec::new(),
            command: None,
            needs: None,
            preset: None,
            task: None,
            running_task: None,
            stop_at: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutcomeResponse {
    pub reply: String,
    pub parsed: bool,
    pub parts: Vec<CompletedPart>,
}

pub struct ChatService {
    db: Arc<Db>,
    completer: Arc<dyn Completer>,
    tasks: Arc<TaskService>,
}

impl ChatService {
    pub fn new(db: Arc<Db>, completer: Arc<dyn Completer>, tasks: Arc<TaskService>) -> Self {
        Self {
            db,
            completer,
            tasks,
        }
    }

    pub fn parse(&self, text: &str) -> Result<ChatResponse> {
        if let Some(command) = match_command(text) {
            return self.command(command);
        }
        let categories = self.tasks.categories()?;
        let part_types = self.tasks.part_types()?;
        let corrections = self
            .db
            .read(|c| Correction::select(c, "ORDER BY created_at DESC LIMIT ?1", [FEW_SHOT]))?;
        let messages = [
            Message::new(
                "system",
                system_prompt(&categories, &part_types, &corrections),
            ),
            Message::new("user", text),
        ];
        let Some(mut result) = complete_json::<ParseResult>(self.completer.as_ref(), &messages)?
        else {
            return Ok(self.failed(text));
        };
        drop_unsaid_durations(&mut result, text);

        let tasks: Vec<&ParsedTask> = result.task.iter().chain(&result.extra_tasks).collect();
        let mut intent = result.intent;
        if matches!(intent, Intent::CreateTask | Intent::RetroLog) && tasks.is_empty() {
            intent = Intent::Unknown;
        }
        let question = result
            .clarifying_question
            .as_deref()
            .filter(|q| !q.is_empty() && !TIME_UNIT.is_match(q).unwrap_or(true));
        let category_ids: HashMap<String, &str> = categories
            .iter()
            .map(|c| (c.name.to_lowercase(), c.id.as_str()))
            .collect();
        let part_ids: HashMap<String, &str> = part_types
            .iter()
            .map(|p| (p.key.to_lowercase(), p.id.as_str()))
            .collect();
        let card = |task: &ParsedTask| card(task, text, &category_ids, &part_ids);

        let mut cards = Vec::new();
        let mut retro_cards = Vec::new();
        let reply = match intent {
            Intent::CreateTask => {
                cards = tasks.iter().map(|t| card(t)).collect::<Result<_>>()?;
                question.unwrap_or("Check the card, then confirm.")
            }
            Intent::PlanCheck => {
                cards = tasks.iter().map(|t| card(t)).collect::<Result<_>>()?;
                if cards.is_empty() {
                    "Add your tasks on the Plan tab."
                } else {
                    "Check the list on the Plan tab."
                }
            }
            Intent::RetroLog => {
                retro_cards = tasks
                    .iter()
                    .map(|t| Ok(retro(card(t)?, t)))
                    .collect::<Result<_>>()?;
                question.unwrap_or("Check what you did, then save it.")
            }
            Intent::Question | Intent::Unknown => {
                question.unwrap_or("Tell me the task you want to work on.")
            }
            Intent::UpdateTask | Intent::StopWithOutcome => "That isn't available yet.",
        };
        let name = serde_json::to_value(intent)?;
        let mut response = ChatResponse::new(name.as_str().unwrap_or_default(), reply);
        response.cards = cards;
        response.retro_cards = retro_cards;
        response.parse_json = Some(serde_json::to_value(&result)?);
        Ok(response)
    }

    pub fn parse_outcome(&self, task_id: &str, text: &str) -> Result<OutcomeResponse> {
        let planned = self.tasks.get_task(task_id)?.parts;
        if planned.is_empty() {
            return Err(Error::BadInput("this task has no parts".into()));
        }
        let types = self.tasks.part_types()?;
        let mut listing = Vec::new();
        for (i, part) in planned.iter().enumerate() {
            let kind = types
                .iter()
                .find(|t| t.id == part.part_type_id)
                .ok_or_else(|| Error::Internal("a part has an unknown type".into()))?;
            let qty = general(part.planned_qty);
            listing.push(format!("{i}. {}, planned {qty} {}", kind.key, kind.unit));
        }
        let system = OUTCOME_PROMPT.replace("{{parts}}", &listing.join("\n"));
        let messages = [Message::new("system", system), Message::new("user", text)];
        let Some(result) = complete_json::<OutcomeParse>(self.completer.as_ref(), &messages)?
        else {
            return Ok(OutcomeResponse {
                reply: "Couldn't read that. Fill in what got done.".into(),
                parsed: false,
                parts: Vec::new(),
            });
        };
        let mut parts: Vec<CompletedPart> = Vec::new();
        for found in result.parts {
            let part = usize::try_from(found.index)
                .ok()
                .and_then(|i| planned.get(i));
            if let Some(part) = part
                && !parts.iter().any(|done| done.part_id == part.id)
            {
                parts.push(CompletedPart {
                    part_id: part.id.clone(),
                    completed_qty: found.completed_qty,
                });
            }
        }
        Ok(OutcomeResponse {
            reply: "Check what got done, then save.".into(),
            parsed: true,
            parts,
        })
    }

    pub fn add_correction(
        &self,
        raw_text: &str,
        llm_output: Option<&Value>,
        corrected: &TaskCreate,
    ) -> Result<String> {
        let row = Correction {
            id: new_id(),
            raw_text: raw_text.into(),
            llm_output_json: llm_output.cloned().unwrap_or_else(|| json!({})),
            corrected_json: serde_json::to_value(corrected)?,
            created_at: truncate(Utc::now()),
        };
        self.db.write(|tx| row.insert(tx))?;
        Ok(row.id)
    }

    fn command(&self, command: Command) -> Result<ChatResponse> {
        let tasks = &self.tasks;
        let answer = |reply: String, view: Option<TaskView>| {
            let mut response = ChatResponse::new("command", reply);
            response.command = Some(command);
            response.task = view.map(TaskOut::from);
            response
        };
        match command {
            Command::Today => return Ok(answer("Here's today.".into(), None)),
            Command::Undo => {
                return match tasks.undo() {
                    Ok(undone) => Ok(answer(
                        format!("Undone: {}", undone.task.title),
                        Some(undone),
                    )),
                    Err(Error::InvalidTransition(_)) => Ok(answer("Nothing to undo.".into(), None)),
                    Err(other) => Err(other),
                };
            }
            Command::Start => {
                let Some(ready) = tasks.ready_task()? else {
                    let reply = "No task is ready. Tell me what you're working on.";
                    return Ok(answer(reply.into(), None));
                };
                return match tasks.start(&ready.task.id) {
                    Ok(started) => Ok(answer(
                        format!("Started: {}", started.task.title),
                        Some(started),
                    )),
                    Err(Error::AlreadyRunning(id)) => {
                        let other = tasks.get_task(&id)?;
                        let reply = format!("Still running: {}", other.task.title);
                        let mut response = answer(reply, Some(ready));
                        response.needs = Some(Needs::ResolveRunning);
                        response.running_task = Some(other.into());
                        response.stop_at = Some(tasks.clock().now());
                        Ok(response)
                    }
                    Err(other) => Err(other),
                };
            }
            _ => {}
        }

        let Some(current) = tasks.current_task()? else {
            let reply = if command == Command::Resume {
                "Nothing is paused."
            } else {
                "Nothing is running."
            };
            return Ok(answer(reply.into(), None));
        };
        let id = current.task.id.clone();
        let title = current.task.title.clone();
        let running = current.task.status == Status::Running.as_str();
        Ok(match command {
            Command::Pause if !running => answer(format!("Already paused: {title}"), Some(current)),
            Command::Pause => {
                let paused = tasks.pause(&id, &PauseIn::default())?;
                answer(format!("Paused: {title}"), Some(paused))
            }
            Command::Resume if running => {
                answer(format!("Already running: {title}"), Some(current))
            }
            Command::Resume => answer(format!("Resumed: {title}"), Some(tasks.resume(&id)?)),
            _ => {
                let asked = tasks.request_stop(&id, None)?;
                let stop_at = asked.stop_requested_at;
                let mut response = answer(format!("How did it go: {title}"), Some(asked));
                response.needs = Some(Needs::Outcome);
                response.preset = match command {
                    Command::Stuck => Some("stuck".into()),
                    Command::Partly => Some("partly".into()),
                    _ => None,
                };
                response.stop_at = stop_at;
                response
            }
        })
    }

    fn failed(&self, text: &str) -> ChatResponse {
        let mut reply = FAILED.to_owned();
        if !self.completer.has_any_key() {
            reply.push_str(" (no API key is configured)");
        }
        let mut response = ChatResponse::new("unknown", reply);
        response.parsed = false;
        response.cards = vec![TaskCreate {
            title: title_from(text),
            raw_text: Some(text.into()),
            category_id: None,
            estimate_min: None,
            tentative: false,
            familiarity: None,
            source: "chat".into(),
            parts: Vec::new(),
            client_key: None,
        }];
        response
    }
}

fn first_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn title_from(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = first_chars(&joined, TITLE_MAX).trim_end().to_owned();
    if title.is_empty() {
        "Untitled task".into()
    } else {
        title
    }
}

fn drop_unsaid_durations(result: &mut ParseResult, text: &str) {
    let videos: Vec<f64> = result
        .task
        .iter()
        .chain(&result.extra_tasks)
        .flat_map(|t| &t.parts)
        .filter(|p| p.kind.trim().to_lowercase() == "video_watch")
        .map(|p| p.quantity)
        .collect();
    let found = find_durations(text);
    for task in result.task.iter_mut().chain(&mut result.extra_tasks) {
        task.estimate_min = stated_estimate(task.estimate_min, text, &videos);
        task.actual_min = stated_estimate(task.actual_min, text, &videos);
        let mentions = found
            .iter()
            .filter(|d| Some(d.minutes) == task.estimate_min)
            .count();
        if task.estimate_min == task.actual_min && mentions < 2 {
            task.estimate_min = None;
        }
        task.title = strip_unsaid(&task.title, text);
        if task.title.is_empty() {
            task.title = title_from(text);
        }
    }
}

fn system_prompt(
    categories: &[Category],
    part_types: &[PartType],
    corrections: &[Correction],
) -> String {
    let names: Vec<String> = categories.iter().map(|c| format!("- {}", c.name)).collect();
    let keys: Vec<String> = part_types
        .iter()
        .map(|p| format!("- {} ({})", p.key, p.unit))
        .collect();
    let prompt = PARSE_PROMPT
        .replace("{{categories}}", &names.join("\n"))
        .replace("{{part_types}}", &keys.join("\n"));
    if corrections.is_empty() {
        return prompt;
    }
    let examples: Vec<String> = corrections
        .iter()
        .map(|c| {
            let text = first_chars(&c.raw_text, EXAMPLE_MAX);
            example(&text, &c.corrected_json, categories, part_types)
        })
        .collect();
    format!(
        "{prompt}\n## The user's own fixes, newest first\nLearn the preferred values from these. Always answer in the output schema above.\n\n{}\n",
        examples.join("\n\n")
    )
}

fn example(text: &str, card: &Value, categories: &[Category], part_types: &[PartType]) -> String {
    let mut videos = Vec::new();
    let stored = card["parts"].as_array().into_iter().flatten();
    let parts: Vec<Value> = stored
        .take(PARTS_MAX)
        .map(|part| {
            let kind = part_types
                .iter()
                .find(|t| part["part_type_id"] == t.id.as_str())
                .map_or("other", |t| t.key.as_str());
            let quantity = &part["planned_qty"];
            if kind == "video_watch" {
                videos.extend(quantity.as_f64());
            }
            json!({"type": kind, "quantity": quantity})
        })
        .collect();
    let category = categories
        .iter()
        .find(|c| card["category_id"] == c.id.as_str())
        .map(|c| c.name.as_str());
    let fixed = json!({
        "title": first_chars(card["title"].as_str().unwrap_or_default(), TITLE_MAX),
        "category": category,
        "estimate_min": stated_estimate(card["estimate_min"].as_i64(), text, &videos),
        "familiarity": card["familiarity"],
        "tentative": card.get("tentative").cloned().unwrap_or(Value::Bool(false)),
        "parts": parts,
    });
    format!(
        "Input: {}\nCorrected: {}",
        dumps(&Value::from(text)),
        dumps(&fixed)
    )
}

fn card(
    task: &ParsedTask,
    text: &str,
    category_ids: &HashMap<String, &str>,
    part_ids: &HashMap<String, &str>,
) -> Result<TaskCreate> {
    let category = task.category.as_deref().unwrap_or_default();
    let parts = task
        .parts
        .iter()
        .map(|p| {
            let id = part_ids
                .get(&p.kind.trim().to_lowercase())
                .or_else(|| part_ids.get("other"))
                .ok_or_else(|| Error::Internal("the part type 'other' is missing".into()))?;
            Ok(PartIn {
                part_type_id: (*id).to_owned(),
                planned_qty: p.quantity,
            })
        })
        .collect::<Result<_>>()?;
    Ok(TaskCreate {
        title: task.title.clone(),
        raw_text: Some(text.into()),
        category_id: category_ids
            .get(&category.trim().to_lowercase())
            .map(|id| (*id).to_owned()),
        estimate_min: task.estimate_min,
        tentative: task.tentative,
        familiarity: task.familiarity.clone(),
        source: "chat".into(),
        parts,
        client_key: None,
    })
}

fn retro(card: TaskCreate, task: &ParsedTask) -> RetroCard {
    RetroCard {
        title: card.title,
        raw_text: card.raw_text,
        category_id: card.category_id,
        estimate_min: card.estimate_min,
        active_min: task.actual_min,
        outcome: "done".into(),
        parts: card.parts,
    }
}

fn general(value: f64) -> String {
    let scientific = format!("{value:.5e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or_default();
    let trimmed = |digits: &str| {
        if digits.contains('.') {
            digits
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        } else {
            digits.to_owned()
        }
    };
    if value != 0.0 && !(-4..6).contains(&exponent) {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trimmed(mantissa), exponent.abs())
    } else {
        let places = usize::try_from(5 - exponent).unwrap_or_default();
        trimmed(&format!("{value:.places$}"))
    }
}
