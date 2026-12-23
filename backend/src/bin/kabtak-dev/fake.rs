use kabtak_backend::Result;
use kabtak_backend::llm::{Check, Completer, Message};

pub struct FakeLlm;

impl Completer for FakeLlm {
    fn complete_raw(
        &self,
        schema: &'static str,
        messages: &[Message],
        check: &mut Check<'_>,
    ) -> Result<Option<String>> {
        todo!()
    }
}
