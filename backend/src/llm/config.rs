use std::collections::HashMap;

use serde::Deserialize;

use crate::Result;
use crate::llm::vault::CredentialStore;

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
    todo!()
}

pub fn load_config() -> Result<LlmConfig> {
    parse_config(LLM_TOML)
}

pub struct ProviderKeys {
    env: HashMap<String, String>,
    store: Box<dyn CredentialStore>,
}

impl ProviderKeys {
    pub fn new(env: HashMap<String, String>, store: Box<dyn CredentialStore>) -> Self {
        Self { env, store }
    }

    pub fn from_env() -> Self {
        todo!()
    }

    pub fn get(&self, key_env: &str) -> String {
        todo!()
    }
}
