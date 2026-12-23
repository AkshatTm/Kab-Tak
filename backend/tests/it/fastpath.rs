use kabtak_backend::chat::fastpath::{Command, match_command};
use serde_json::Value;

#[test]
fn command_words() {
    use Command::*;
    let words: [(Command, &[&str]); 8] = [
        (Start, &["start", "START", "Start.", "shuru", "शुरू"]),
        (Pause, &["break", "Break!", "pause", "ruko", "रुको"]),
        (Resume, &["back", "  back. ", "resume"]),
        (
            Done,
            &[
                "done",
                "Done!",
                "stop",
                "ho gaya",
                "HO  GAYA",
                "hogaya",
                "हो गया।",
            ],
        ),
        (Stuck, &["stuck", "Stuck?"]),
        (Partly, &["partly"]),
        (Undo, &["undo", "Undo,"]),
        (Today, &["today"]),
    ];
    for (command, texts) in words {
        for text in texts {
            assert_eq!(match_command(text), Some(command), "{text}");
        }
    }
}

#[test]
fn anything_longer_is_not_a_command() {
    for text in [
        "start video 2, 30 min",
        "30 min break",
        "I'm done with graphs, 40 min guess",
        "",
        "...",
        "start start",
        "startt",
    ] {
        assert_eq!(match_command(text), None, "{text}");
    }
}

#[test]
fn golden_fastpath() {
    let golden: Value = serde_json::from_str(include_str!("../golden/durations.json")).unwrap();
    for case in golden["fastpath"].as_array().unwrap() {
        let text = case["text"].as_str().unwrap();
        let got = serde_json::to_value(match_command(text)).unwrap();
        assert_eq!(got, case["command"], "{text:?}");
    }
}
