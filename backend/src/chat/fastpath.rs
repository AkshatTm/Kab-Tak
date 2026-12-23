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
    let cleaned: String = text.chars().filter(|c| !".,!?।".contains(*c)).collect();
    let words = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    Some(match words.as_str() {
        "start" | "shuru" | "शुरू" => Command::Start,
        "pause" | "break" | "ruko" | "रुको" => Command::Pause,
        "resume" | "back" => Command::Resume,
        "done" | "stop" | "ho gaya" | "hogaya" | "हो गया" => Command::Done,
        "stuck" => Command::Stuck,
        "partly" => Command::Partly,
        "undo" => Command::Undo,
        "today" => Command::Today,
        _ => return None,
    })
}
