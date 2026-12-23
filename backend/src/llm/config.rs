use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;

use crate::llm::vault::{CredentialStore, SystemStore, save_key, vault_key};
use crate::{Error, Result};

pub const LLM_TOML: &str = include_str!("../../../config/llm.toml");

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProviderConfig {
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub key_env: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LlmConfig {
    pub timeout_s: f64,
    pub deadline_s: f64,
    pub providers: Vec<ProviderConfig>,
}

pub fn parse_config(text: &str) -> Result<LlmConfig> {
    toml::from_str(text).map_err(|error| Error::Internal(format!("llm.toml: {error}")))
}

pub fn load_config() -> Result<LlmConfig> {
    parse_config(LLM_TOML)
}

#[derive(Clone)]
pub struct ProviderKeys {
    env: HashMap<String, String>,
    store: Arc<dyn CredentialStore>,
}

impl ProviderKeys {
    pub fn new(env: HashMap<String, String>, store: Box<dyn CredentialStore>) -> Self {
        let store = Arc::from(store);
        Self { env, store }
    }

    pub fn from_env() -> Self {
        let env = std::env::vars_os()
            .filter_map(|(name, value)| {
                Some((
                    name.into_string().ok()?.to_ascii_uppercase(),
                    value.into_string().ok()?,
                ))
            })
            .collect();
        Self::new(env, Box::new(SystemStore))
    }

    pub fn save(&self, key_env: &str, key: &str) -> Result<()> {
        save_key(self.store.as_ref(), key_env, key)
            .map_err(|code| Error::Internal(format!("credential manager: error {code}")))
    }

    pub fn get(&self, key_env: &str) -> String {
        match self.env.get(key_env).map(|value| value.trim()) {
            Some(value) if !value.is_empty() => value.to_owned(),
            _ => vault_key(self.store.as_ref(), key_env),
        }
    }
}
