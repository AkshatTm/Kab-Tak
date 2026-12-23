use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::Result;
use crate::db::Db;
use crate::db::rows::{LlmCall, new_id};
use crate::llm::config::{LlmConfig, ProviderConfig, ProviderKeys};
use crate::llm::transport::{Request, Response, Transport, TransportError, UreqTransport};
use crate::llm::{Check, Completer, Message};

use crate::time::truncate;

pub const ERROR_MAX: usize = 500;

pub type Monotonic = Box<dyn Fn() -> f64 + Send + Sync>;

pub struct LlmChain {
    config: LlmConfig,
    keys: ProviderKeys,
    db: Arc<Db>,
    transport: Box<dyn Transport>,
    clock: Monotonic,
}

impl LlmChain {
    pub fn new(config: LlmConfig, keys: ProviderKeys, db: Arc<Db>) -> Self {
        let origin = Instant::now();
        let clock = Box::new(move || origin.elapsed().as_secs_f64());
        Self::with_transport(config, keys, db, Box::new(UreqTransport), clock)
    }

    pub fn with_transport(
        config: LlmConfig,
        keys: ProviderKeys,
        db: Arc<Db>,
        transport: Box<dyn Transport>,
        clock: Monotonic,
    ) -> Self {
        Self {
            config,
            keys,
            db,
            transport,
            clock,
        }
    }
}

struct Reply {
    content: String,
    prompt_tokens: Option<i64>,
    completion_tokens: Option<i64>,
}

fn read_reply(
    sent: std::result::Result<Response, TransportError>,
) -> std::result::Result<Reply, String> {
    let response = sent.map_err(|error| format!("{}: {}", error.kind, error.message))?;
    if !(200..300).contains(&response.status) {
        let body = String::from_utf8_lossy(&response.body);
        return Err(format!("HTTP {} - {body}", response.status));
    }
    let media = response.content_type.split(';').next().unwrap_or_default();
    let body: Value = match serde_json::from_slice(&response.body) {
        Ok(body) => body,
        Err(error) if media.trim().ends_with("json") => {
            return Err(format!("invalid JSON body: {error}"));
        }
        Err(_) => Value::Null,
    };
    Ok(Reply {
        content: body["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        prompt_tokens: body["usage"]["prompt_tokens"].as_i64(),
        completion_tokens: body["usage"]["completion_tokens"].as_i64(),
    })
}

impl LlmChain {
    fn log(
        &self,
        provider: &ProviderConfig,
        started: Instant,
        error: Option<String>,
        reply: Option<&Reply>,
    ) -> Result<()> {
        let error = error.map(|mut error| {
            for other in &self.config.providers {
                let key = self.keys.get(&other.key_env);
                if !key.is_empty() {
                    error = error.replace(&key, "***");
                }
            }
            error.chars().take(ERROR_MAX).collect::<String>()
        });
        let call = LlmCall {
            id: new_id(),
            provider: provider.name.clone(),
            model: provider.model.clone(),
            latency_ms: (started.elapsed().as_secs_f64() * 1000.0).round_ties_even() as i64,
            ok: error.is_none(),
            error,
            prompt_tokens: reply.and_then(|r| r.prompt_tokens),
            completion_tokens: reply.and_then(|r| r.completion_tokens),
            created_at: truncate(chrono::Utc::now()),
        };
        self.db.write(|tx| call.insert(tx))
    }
}

impl Completer for LlmChain {
    fn complete_raw(
        &self,
        _schema: &'static str,
        messages: &[Message],
        check: &mut Check<'_>,
    ) -> Result<Option<String>> {
        let deadline = (self.clock)() + self.config.deadline_s;
        for provider in &self.config.providers {
            let api_key = self.keys.get(&provider.key_env);
            if api_key.is_empty() {
                continue;
            }
            let mut conversation = messages.to_vec();
            for _ in 0..2 {
                let remaining = deadline - (self.clock)();
                if remaining <= 0.0 {
                    return Ok(None);
                }
                let started = Instant::now();
                let request = Request {
                    url: format!(
                        "{}/chat/completions",
                        provider.base_url.trim_end_matches('/')
                    ),
                    api_key: api_key.clone(),
                    body: json!({
                        "model": provider.model,
                        "messages": conversation,
                        "response_format": {"type": "json_object"},
                    }),
                    timeout: Duration::from_secs_f64(self.config.timeout_s.min(remaining)),
                };
                let reply = match read_reply(self.transport.post(&request)) {
                    Ok(reply) => reply,
                    Err(error) => {
                        self.log(provider, started, Some(error), None)?;
                        break;
                    }
                };
                let Err(error) = check(&reply.content) else {
                    self.log(provider, started, None, Some(&reply))?;
                    return Ok(Some(reply.content));
                };
                let repair = format!(
                    "That reply failed validation:\n{error}\nReply again with only the corrected JSON object."
                );
                self.log(provider, started, Some(error), Some(&reply))?;
                conversation = messages.to_vec();
                conversation.push(Message::new("assistant", reply.content));
                conversation.push(Message::new("user", repair));
            }
        }
        Ok(None)
    }

    fn has_any_key(&self) -> bool {
        self.config
            .providers
            .iter()
            .any(|provider| !self.keys.get(&provider.key_env).is_empty())
    }
}
