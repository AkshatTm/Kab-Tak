use std::sync::Arc;

use crate::Result;
use crate::db::Db;
use crate::llm::config::{LlmConfig, ProviderConfig, ProviderKeys};
use crate::llm::transport::Transport;
use crate::llm::{Check, Completer, Message};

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
        todo!()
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

impl Completer for LlmChain {
    fn complete_raw(
        &self,
        schema: &'static str,
        messages: &[Message],
        check: &mut Check<'_>,
    ) -> Result<Option<String>> {
        todo!()
    }

    fn has_any_key(&self) -> bool {
        todo!()
    }
}
