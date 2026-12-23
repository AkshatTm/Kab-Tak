pub mod chain;
pub mod config;
pub mod transport;
pub mod vault;

use serde::Serialize;

use crate::Result;
use crate::validate::{self, Validate};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Message {
    pub role: String,
    pub content: String,
}

impl Message {
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
        }
    }
}

pub type Check<'a> = dyn FnMut(&str) -> std::result::Result<(), String> + 'a;

pub trait Completer: Send + Sync {
    fn complete_raw(
        &self,
        schema: &'static str,
        messages: &[Message],
        check: &mut Check<'_>,
    ) -> Result<Option<String>>;

    fn has_any_key(&self) -> bool {
        true
    }
}

pub fn complete_json<T: Validate>(
    completer: &dyn Completer,
    messages: &[Message],
) -> Result<Option<T>> {
    let mut parsed = None;
    let reply = completer.complete_raw(T::NAME, messages, &mut |text| {
        parsed = Some(validate::from_json::<T>(text)?);
        Ok(())
    })?;
    Ok(reply.and(parsed))
}
