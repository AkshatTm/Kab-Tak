use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kabtak_backend::chat::schema::{Intent, OutcomeParse, ParseResult};
use kabtak_backend::db::Db;
use kabtak_backend::db::rows::LlmCall;
use kabtak_backend::llm::chain::LlmChain;
use kabtak_backend::llm::config::{
    LlmConfig, ProviderConfig, ProviderKeys, load_config, parse_config,
};
use kabtak_backend::llm::transport::{Request, Response, Transport, TransportError, UreqTransport};
use kabtak_backend::llm::vault::{Credential, CredentialStore};
use kabtak_backend::llm::{Completer, Message, complete_json};
use kabtak_backend::validate::{Cx, Validate, from_json};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::common::temp_db;

const KEYS: [&str; 3] = ["sk-secret-aaa", "sk-secret-bbb", "sk-secret-ccc"];
const GOOD: &str = r#"{"answer": 42}"#;

#[derive(Debug, PartialEq)]
struct Answer(i64);

impl Validate for Answer {
    const NAME: &'static str = "Answer";

    fn validate(cx: &mut Cx, value: &Value) -> Option<Self> {
        let map = cx.object(value)?;
        cx.required(map, "answer", |cx, v| cx.int(v)).map(Answer)
    }
}

struct NoStore;

impl CredentialStore for NoStore {
    fn read(&self, _: &str) -> Result<Option<Credential>, u32> {
        Ok(None)
    }
}

fn config() -> LlmConfig {
    let provider = |name: &str, key_env: &str| ProviderConfig {
        name: name.into(),
        base_url: format!("https://{name}.test/v1"),
        model: format!("model-{name}"),
        key_env: key_env.into(),
    };
    LlmConfig {
        timeout_s: 8.0,
        deadline_s: 12.0,
        providers: vec![
            provider("a", "GROQ_API_KEY"),
            provider("b", "CEREBRAS_API_KEY"),
            provider("c", "GEMINI_API_KEY"),
        ],
    }
}

fn keys(values: [&str; 3]) -> ProviderKeys {
    let names = ["GROQ_API_KEY", "CEREBRAS_API_KEY", "GEMINI_API_KEY"];
    let env: HashMap<String, String> = names
        .iter()
        .zip(values)
        .map(|(n, v)| (n.to_string(), v.to_string()))
        .collect();
    ProviderKeys::new(env, Box::new(NoStore))
}

type Step = Result<Response, TransportError>;

fn http(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Step {
    Ok(Response {
        status,
        content_type: content_type.into(),
        body: body.into(),
    })
}

fn reply(status: u16, body: Value) -> Step {
    http(status, "application/json", body.to_string())
}

fn completion(content: Value) -> Step {
    reply(
        200,
        json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": content}}],
            "usage": {"prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18},
        }),
    )
}

fn good() -> Step {
    completion(GOOD.into())
}

fn down(kind: &str) -> Step {
    Err(TransportError {
        kind: kind.into(),
        message: "boom".into(),
    })
}

#[derive(Clone, Default)]
struct Script {
    steps: Arc<Mutex<VecDeque<Step>>>,
    requests: Arc<Mutex<Vec<Request>>>,
    now: Arc<Mutex<f64>>,
    seconds: f64,
}

impl Script {
    fn new(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            steps: Arc::new(Mutex::new(steps.into_iter().collect())),
            ..Self::default()
        }
    }

    fn slow(seconds: f64, steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            seconds,
            ..Self::new(steps)
        }
    }

    fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    fn hosts(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(|r| {
                r.url["https://".len()..]
                    .split('.')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }
}

impl Transport for Script {
    fn post(&self, request: &Request) -> Step {
        *self.now.lock().unwrap() += self.seconds;
        self.requests.lock().unwrap().push(request.clone());
        self.steps
            .lock()
            .unwrap()
            .pop_front()
            .expect("unscripted call")
    }
}

fn chain_with(config: LlmConfig, keys: ProviderKeys, db: Arc<Db>, script: &Script) -> LlmChain {
    let now = script.now.clone();
    LlmChain::with_transport(
        config,
        keys,
        db,
        Box::new(script.clone()),
        Box::new(move || *now.lock().unwrap()),
    )
}

fn setup(script: &Script, values: [&str; 3]) -> (TempDir, Arc<Db>, LlmChain) {
    let (dir, db, _) = temp_db();
    let chain = chain_with(config(), keys(values), db.clone(), script);
    (dir, db, chain)
}

fn messages() -> Vec<Message> {
    vec![Message::new("user", "hello")]
}

fn rows(db: &Db) -> Vec<LlmCall> {
    LlmCall::select(&db.lock(), "ORDER BY rowid", []).unwrap()
}

fn oks(db: &Db) -> Vec<bool> {
    rows(db).iter().map(|r| r.ok).collect()
}

fn ask(chain: &LlmChain) -> Option<Answer> {
    complete_json::<Answer>(chain, &messages()).unwrap()
}

#[test]
fn success_returns_the_model_and_logs_tokens() {
    let script = Script::new([good()]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), Some(Answer(42)));
    let [row] = &rows(&db)[..] else { panic!() };
    assert_eq!(
        (
            row.provider.as_str(),
            row.model.as_str(),
            row.ok,
            &row.error
        ),
        ("a", "model-a", true, &None)
    );
    assert_eq!(
        (row.prompt_tokens, row.completion_tokens),
        (Some(11), Some(7))
    );
    assert!(row.latency_ms >= 0);
    let [request] = &script.requests()[..] else {
        panic!()
    };
    assert_eq!(request.url, "https://a.test/v1/chat/completions");
    assert_eq!(request.api_key, KEYS[0]);
    assert_eq!(request.timeout, Duration::from_secs(8));
    assert_eq!(
        request.body,
        json!({"model": "model-a", "messages": [{"role": "user", "content": "hello"}],
               "response_format": {"type": "json_object"}})
    );
}

#[test]
fn missing_usage_is_fine() {
    let script = Script::new([reply(
        200,
        json!({"choices": [{"message": {"content": GOOD}}]}),
    )]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), Some(Answer(42)));
    let row = &rows(&db)[0];
    assert_eq!((row.prompt_tokens, row.completion_tokens), (None, None));
}

#[test]
fn http_errors_fall_through_without_retry() {
    for status in [400, 401, 403, 404, 429, 500, 503] {
        let script = Script::new([reply(status, json!({"error": "nope"})), good()]);
        let (_dir, db, chain) = setup(&script, KEYS);
        assert_eq!(ask(&chain), Some(Answer(42)));
        assert_eq!(script.hosts(), ["a", "b"]);
        assert_eq!(oks(&db), [false, true]);
        assert!(
            rows(&db)[0]
                .error
                .as_ref()
                .unwrap()
                .contains(&status.to_string())
        );
    }
}

#[test]
fn transport_failures_fall_through() {
    for kind in ["Timeout", "ConnectionError"] {
        let script = Script::new([down(kind), good()]);
        let (_dir, db, chain) = setup(&script, KEYS);
        assert_eq!(ask(&chain), Some(Answer(42)));
        assert_eq!(script.hosts(), ["a", "b"]);
        assert_eq!(oks(&db), [false, true]);
        assert!(rows(&db)[0].error.as_ref().unwrap().contains(kind));
    }
}

#[test]
fn bad_json_is_repaired_with_the_validation_error() {
    let script = Script::new([completion(r#"{"answer": "many"}"#.into()), good()]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), Some(Answer(42)));
    assert_eq!(script.hosts(), ["a", "a"]);
    let repair = script.requests()[1].body["messages"].clone();
    assert_eq!(repair[0], json!({"role": "user", "content": "hello"}));
    assert_eq!(
        repair[1],
        json!({"role": "assistant", "content": r#"{"answer": "many"}"#})
    );
    assert_eq!(repair[2]["role"], "user");
    let content = repair[2]["content"].as_str().unwrap();
    assert!(content.starts_with("That reply failed validation:\n1 validation error for Answer\n"));
    assert!(content.contains("int_parsing"));
    assert!(content.ends_with("\nReply again with only the corrected JSON object."));
    assert_eq!(oks(&db), [false, true]);
    assert!(rows(&db)[0].error.as_ref().unwrap().contains("int_parsing"));
    assert_eq!(rows(&db)[0].prompt_tokens, Some(11));
}

#[test]
fn bad_json_twice_moves_on_with_the_original_messages() {
    let script = Script::new([
        completion("nope".into()),
        completion("still nope".into()),
        good(),
    ]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), Some(Answer(42)));
    assert_eq!(script.hosts(), ["a", "a", "b"]);
    assert_eq!(
        script.requests()[2].body["messages"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(oks(&db), [false, false, true]);
}

#[test]
fn an_http_error_on_the_repair_call_falls_through() {
    let script = Script::new([completion("nope".into()), http(429, "", ""), good()]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), Some(Answer(42)));
    assert_eq!(script.hosts(), ["a", "a", "b"]);
    assert_eq!(oks(&db), [false, false, true]);
}

#[test]
fn a_reply_without_content_is_invalid() {
    let bad: [fn() -> Step; 8] = [
        || completion(Value::Null),
        || completion("".into()),
        || reply(200, json!({"choices": []})),
        || reply(200, json!({"choices": {}})),
        || reply(200, json!({"choices": {"a": 1}})),
        || reply(200, json!({})),
        || reply(200, json!({"choices": [{"index": 0}]})),
        || http(200, "text/html", "<html>gateway</html>"),
    ];
    for step in bad {
        let script = Script::new([step(), step(), good()]);
        let (_dir, db, chain) = setup(&script, KEYS);
        assert_eq!(ask(&chain), Some(Answer(42)));
        assert_eq!(script.hosts(), ["a", "a", "b"]);
        assert_eq!(oks(&db), [false, false, true]);
    }
}

#[test]
fn an_unparseable_json_body_falls_through() {
    let script = Script::new([http(200, "application/json; charset=utf-8", "{"), good()]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), Some(Answer(42)));
    assert_eq!(script.hosts(), ["a", "b"]);
    assert_eq!(oks(&db), [false, true]);
}

#[test]
fn a_provider_without_a_key_is_skipped_without_a_row() {
    let script = Script::new([good()]);
    let (_dir, db, chain) = setup(&script, ["", KEYS[1], KEYS[2]]);
    assert_eq!(ask(&chain), Some(Answer(42)));
    assert_eq!(script.hosts(), ["b"]);
    assert_eq!(rows(&db).len(), 1);
}

#[test]
fn no_keys_at_all() {
    let script = Script::new([]);
    let (_dir, db, chain) = setup(&script, ["", "", ""]);
    assert_eq!(ask(&chain), None);
    assert!(script.requests().is_empty());
    assert!(rows(&db).is_empty());
    assert!(!chain.has_any_key());
    assert!(!setup(&script, ["  ", "", ""]).2.has_any_key());
    assert!(setup(&script, ["", "", KEYS[2]]).2.has_any_key());
}

#[test]
fn all_fail_returns_none_with_a_row_per_call() {
    let script = Script::new([
        http(429, "", ""),
        completion("nope".into()),
        completion("nope".into()),
        down("Timeout"),
    ]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), None);
    assert_eq!(script.hosts(), ["a", "b", "b", "c"]);
    let providers: Vec<String> = rows(&db).iter().map(|r| r.provider.clone()).collect();
    assert_eq!(providers, ["a", "b", "b", "c"]);
    assert!(rows(&db).iter().all(|r| !r.ok && r.error.is_some()));
}

#[test]
fn api_keys_are_never_stored_in_errors() {
    let echo = KEYS.join(" ");
    let quoting = || completion(json!({"answer": KEYS[1]}).to_string().into());
    let script = Script::new([
        reply(401, json!({"error": format!("bad key {echo}")})),
        quoting(),
        quoting(),
        Err(TransportError {
            kind: echo.clone(),
            message: echo,
        }),
    ]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), None);
    assert_eq!(rows(&db).len(), 4);
    for row in rows(&db) {
        let error = row.error.unwrap();
        assert!(!KEYS.iter().any(|key| error.contains(key)), "{error}");
    }
}

#[test]
fn logged_errors_are_cut_to_500_characters_after_redaction() {
    for padding in (470..501).step_by(3) {
        let body = format!("{}{}{}", "ढ".repeat(padding), KEYS[0], "y".repeat(2000));
        let script = Script::new([http(500, "text/plain", body), good()]);
        let (_dir, db, chain) = setup(&script, KEYS);
        assert_eq!(ask(&chain), Some(Answer(42)));
        let error = rows(&db)[0].error.clone().unwrap();
        assert_eq!(error.chars().count(), 500);
        assert!(!error.contains("sk-"), "{error}");
    }
}

#[test]
fn database_errors_are_not_swallowed() {
    let script = Script::new([good()]);
    let (_dir, db, chain) = setup(&script, KEYS);
    db.lock().execute_batch("DROP TABLE llm_calls").unwrap();
    assert!(complete_json::<Answer>(&chain, &messages()).is_err());
}

#[test]
fn the_deadline_stops_the_chain_before_the_next_provider() {
    let script = Script::slow(7.0, [http(500, "", ""), http(500, "", ""), good()]);
    let (_dir, db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), None);
    assert_eq!(script.hosts(), ["a", "b"]);
    assert_eq!(rows(&db).len(), 2);
}

#[test]
fn the_deadline_skips_the_repair_call() {
    let script = Script::slow(13.0, [completion("nope".into()), good()]);
    let (_dir, _db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), None);
    assert_eq!(script.hosts(), ["a"]);
}

#[test]
fn a_request_never_waits_past_the_deadline() {
    let script = Script::slow(7.0, [http(500, "", ""), good()]);
    let (_dir, _db, chain) = setup(&script, KEYS);
    assert_eq!(ask(&chain), Some(Answer(42)));
    let timeouts: Vec<u64> = script
        .requests()
        .iter()
        .map(|r| r.timeout.as_secs())
        .collect();
    assert_eq!(timeouts, [8, 5]);
}

#[test]
fn the_real_config_file() {
    let config = load_config().unwrap();
    assert_eq!((config.timeout_s, config.deadline_s), (8.0, 12.0));
    let names: Vec<&str> = config.providers.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["groq", "cerebras", "gemini"]);
    let envs: Vec<&str> = config
        .providers
        .iter()
        .map(|p| p.key_env.as_str())
        .collect();
    assert_eq!(envs, ["GROQ_API_KEY", "CEREBRAS_API_KEY", "GEMINI_API_KEY"]);
    assert!(
        config
            .providers
            .iter()
            .all(|p| p.base_url.starts_with("https://") && !p.model.is_empty())
    );
    assert!(parse_config("timeout_s = ").is_err());
}

fn without_pydantic_extras(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        .filter(|line| !line.starts_with("    For further information"))
        .map(|line| match line.split_once(", input_value=") {
            Some((head, _)) => format!("{head}]"),
            None => line.to_owned(),
        })
        .collect();
    lines.join("\n")
}

#[test]
fn golden_llm_replies() {
    let golden: Value = serde_json::from_str(include_str!("../golden/validation.json")).unwrap();
    for case in golden["llm"].as_array().unwrap() {
        let reply = case["reply"].as_str().unwrap();
        let got = match case["schema"].as_str().unwrap() {
            "ParseResult" => {
                from_json::<ParseResult>(reply).map(|r| serde_json::to_value(r).unwrap())
            }
            _ => from_json::<OutcomeParse>(reply).map(|r| serde_json::to_value(r).unwrap()),
        };
        match case.get("ok") {
            Some(ok) => assert_eq!(got.as_ref(), Ok(ok), "{reply}"),
            None => {
                let error_text = case["error_text"].as_str().unwrap();
                assert_eq!(got, Err(without_pydantic_extras(error_text)), "{reply}");
            }
        }
    }
}

#[test]
fn golden_chain() {
    let golden: Value = serde_json::from_str(include_str!("../golden/prompts.json")).unwrap();
    let golden = &golden["chain"];
    let secrets = ["gsk-SECRET-one", "csk-SECRET-two", "gem-SECRET-three"];
    let content = |text: &str| {
        reply(
            200,
            json!({"choices": [{"message": {"content": text}}],
                   "usage": {"prompt_tokens": 11, "completion_tokens": 3}}),
        )
    };
    let bare = |text: &str| reply(200, json!({"choices": [{"message": {"content": text}}]}));
    let script = Script::new([
        bare(r#"{"intent": "create_task", "task": {"title": "t", "estimate_min": "soon"}}"#),
        bare("not json"),
        reply(
            401,
            json!({"error": {"message": format!("bad key gsk-SECRET-one {}", "z".repeat(600))}}),
        ),
        http(200, "application/json", "{oops"),
        http(200, "text/html", "<html></html>"),
        content(r#"{"intent":"unknown"}"#),
    ]);
    let (_dir, db, _) = temp_db();
    let chain = chain_with(load_config().unwrap(), keys(secrets), db.clone(), &script);
    let base = [Message::new("system", "S"), Message::new("user", "U")];
    assert_eq!(complete_json::<ParseResult>(&chain, &base).unwrap(), None);
    let second = complete_json::<ParseResult>(&chain, &base)
        .unwrap()
        .unwrap();
    assert_eq!(second.intent, Intent::Unknown);
    assert_eq!(serde_json::to_value(&second).unwrap(), golden["results"][1]);

    let requests = script.requests();
    let wanted = golden["requests"].as_array().unwrap();
    assert_eq!(requests.len(), wanted.len());
    for (request, want) in requests.iter().zip(wanted) {
        assert_eq!(request.url, want["url"].as_str().unwrap());
        let mut body = want["body"].clone();
        for message in body["messages"].as_array_mut().unwrap() {
            let text = without_pydantic_extras(message["content"].as_str().unwrap());
            message["content"] = text.into();
        }
        assert_eq!(request.body, body);
    }

    let logged = rows(&db);
    let wanted = golden["llm_calls"].as_array().unwrap();
    assert_eq!(logged.len(), wanted.len());
    for (row, want) in logged.iter().zip(wanted) {
        assert_eq!(row.provider, want["provider"].as_str().unwrap());
        assert_eq!(row.model, want["model"].as_str().unwrap());
        assert_eq!(row.ok, want["ok"] == 1);
        assert_eq!(row.error.is_none(), want["error"].is_null());
        assert_eq!(row.prompt_tokens, want["prompt_tokens"].as_i64());
        assert_eq!(row.completion_tokens, want["completion_tokens"].as_i64());
    }
    let refused = logged[2].error.as_ref().unwrap();
    assert_eq!(refused.chars().count(), 500);
    assert!(refused.contains("bad key *** zzz"), "{refused}");
}

#[test]
fn the_ureq_transport_sends_the_key_and_keeps_error_statuses() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut seen = Vec::new();
        let mut chunk = [0; 1024];
        while !seen.ends_with(br#"{"a":1}"#) {
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0);
            seen.extend_from_slice(&chunk[..n]);
        }
        stream
            .write_all(b"HTTP/1.1 429 Too Many\r\ncontent-type: text/plain\r\ncontent-length: 4\r\nconnection: close\r\n\r\nslow")
            .unwrap();
        let (_silent, _) = listener.accept().unwrap();
        std::thread::sleep(Duration::from_millis(600));
        String::from_utf8(seen).unwrap().to_lowercase()
    });
    let mut request = Request {
        url,
        api_key: "sk-test".into(),
        body: json!({"a": 1}),
        timeout: Duration::from_secs(5),
    };
    let response = UreqTransport.post(&request).unwrap();
    assert_eq!(
        (
            response.status,
            response.content_type.as_str(),
            &response.body[..]
        ),
        (429, "text/plain", &b"slow"[..])
    );
    request.timeout = Duration::from_millis(200);
    assert_eq!(UreqTransport.post(&request).unwrap_err().kind, "Timeout");
    let seen = server.join().unwrap();
    assert!(seen.starts_with("post /v1/chat/completions "));
    assert!(seen.contains("authorization: bearer sk-test"));
    assert!(seen.contains("content-type: application/json"));
    assert!(seen.contains("user-agent: kabtak/"));
}
