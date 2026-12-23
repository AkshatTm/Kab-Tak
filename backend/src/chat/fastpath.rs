use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Command {
    Start,
    Pause,
    Resume,
    Done,
    Stuck,
    Partly,
    Undo,
    Today,
}

pub fn match_command(text: &str) -> Option<Command> {
    todo!()
}
