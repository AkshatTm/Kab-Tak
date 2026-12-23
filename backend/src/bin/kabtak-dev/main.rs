mod fake;

use std::collections::HashMap;
use std::sync::Arc;

use kabtak_backend::llm::config::ProviderKeys;
use kabtak_backend::llm::vault::{CredentialStore, MemoryStore, SystemStore};
use kabtak_backend::{Config, Error, Result, start};

const ENV_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../.env");
const PORT: u16 = 8765;

struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}: {}", record.level(), record.args());
        }
    }

    fn flush(&self) {}
}

fn environment() -> HashMap<String, String> {
    let mut env: HashMap<String, String> = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .map(|(name, value)| (name.to_ascii_uppercase(), value))
        .filter(|(_, value)| !value.trim().is_empty())
        .collect();
    if let Ok(pairs) = dotenvy::from_path_iter(ENV_FILE) {
        for (name, value) in pairs.flatten() {
            env.entry(name.to_ascii_uppercase()).or_insert(value);
        }
    }
    env
}

fn port(mut args: impl Iterator<Item = String>) -> Result<u16> {
    let usage = || Error::BadInput("usage: kabtak-dev [--port N]".into());
    match args.next().as_deref() {
        None => Ok(PORT),
        Some("--port") => args.next().and_then(|n| n.parse().ok()).ok_or_else(usage),
        Some(_) => Err(usage()),
    }
}

fn main() -> Result<()> {
    if log::set_logger(&Stderr).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    let env = environment();
    let value = |name: &str| env.get(name).cloned().unwrap_or_default();
    let mut config = Config::new(value("KABTAK_TOKEN"));
    config.db_url = value("KABTAK_DB_URL");
    config.port = port(std::env::args().skip(1))?;
    let fake = value("KABTAK_LLM_FAKE").to_ascii_lowercase();
    if matches!(fake.as_str(), "1" | "true" | "yes" | "on") {
        config.completer = Some(Arc::new(fake::FakeLlm));
        let store = MemoryStore::default();
        store
            .write("GROQ_API_KEY@KabTak", "GROQ_API_KEY", b"fake")
            .map_err(|code| Error::Internal(format!("fake vault: error {code}")))?;
        config.keys = Some(ProviderKeys::new(HashMap::new(), Box::new(store)));
    } else {
        config.keys = Some(ProviderKeys::new(env, Box::new(SystemStore)));
    }
    let running = start(config)?;
    println!("listening on http://127.0.0.1:{}", running.port);
    loop {
        std::thread::park();
    }
}
