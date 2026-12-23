use std::sync::atomic::Ordering;

use kabtak_backend::chat::fastpath::Command;
use kabtak_backend::chat::service::{ChatResponse, Needs};
use kabtak_backend::time::{At, Clock};
use kabtak_backend::timer::inputs::PauseIn;

use crate::chat_service::Chat;
use crate::service::{card, stop_as};

fn say(chat: &Chat, text: &str) -> ChatResponse {
    let response = chat.service.parse(text).unwrap();
    assert_eq!(response.intent, "command");
    assert!(response.cards.is_empty() && response.parsed && response.parse_json.is_none());
    assert_eq!(chat.llm.calls.load(Ordering::SeqCst), 0);
    response
}

fn new(chat: &Chat, title: &str, estimate: Option<i64>) -> String {
    chat.clock.advance(1.0);
    chat.tasks
        .create_task(&card(title, estimate))
        .unwrap()
        .task
        .id
}

fn status(chat: &Chat, id: &str) -> String {
    chat.tasks.get_task(id).unwrap().task.status
}

fn task_id(response: &ChatResponse) -> Option<&str> {
    response.task.as_ref().map(|t| t.id.as_str())
}

#[test]
fn no_command_calls_the_llm() {
    for word in [
        "start", "shuru", "break", "back", "done", "stuck", "partly", "undo", "today",
    ] {
        let chat = Chat::new();
        assert!(!say(&chat, word).reply.is_empty());
        new(&chat, "t", Some(30));
        say(&chat, "start");
        assert!(!say(&chat, word).reply.is_empty());
    }
}

#[test]
fn start_takes_the_newest_ready_task() {
    let chat = Chat::new();
    let older = new(&chat, "older", Some(30));
    let newer = new(&chat, "newer", Some(30));
    new(&chat, "draft", None);
    let body = say(&chat, "Start!");
    assert_eq!(body.command, Some(Command::Start));
    assert_eq!(body.reply, "Started: newer");
    assert_eq!(task_id(&body), Some(newer.as_str()));
    assert_eq!(
        (status(&chat, &newer), status(&chat, &older)),
        ("running".into(), "ready".into())
    );
}

#[test]
fn start_with_nothing_ready() {
    let chat = Chat::new();
    new(&chat, "draft", None);
    let body = say(&chat, "start");
    assert!(body.task.is_none() && body.needs.is_none());
    assert_eq!(
        body.reply,
        "No task is ready. Tell me what you're working on."
    );
}

#[test]
fn start_while_another_runs_asks_and_changes_nothing() {
    let chat = Chat::new();
    let first = new(&chat, "first", Some(30));
    say(&chat, "start");
    let second = new(&chat, "second", Some(30));
    chat.clock.advance(3.0);
    let body = say(&chat, "start");
    assert_eq!(body.needs, Some(Needs::ResolveRunning));
    assert_eq!(body.reply, "Still running: first");
    assert_eq!(task_id(&body), Some(second.as_str()));
    assert_eq!(body.running_task.unwrap().id, first);
    assert_eq!(body.stop_at, Some(chat.clock.now()));
    assert_eq!(
        (status(&chat, &first), status(&chat, &second)),
        ("running".into(), "ready".into())
    );
    chat.clock.advance(2.0);
    let mut stop = stop_as("done");
    stop.at = body.stop_at.map(At::Aware);
    let stopped = chat.tasks.stop(&first, &stop).unwrap();
    assert_eq!(stopped.task.active_min, Some(4.0));
}

#[test]
fn pause_and_resume() {
    let chat = Chat::new();
    assert_eq!(say(&chat, "break").reply, "Nothing is running.");
    assert_eq!(say(&chat, "back").reply, "Nothing is paused.");
    let id = new(&chat, "Graphs", Some(30));
    say(&chat, "start");
    assert_eq!(say(&chat, "back").reply, "Already running: Graphs");
    assert_eq!(say(&chat, "break").reply, "Paused: Graphs");
    assert_eq!(say(&chat, "break").reply, "Already paused: Graphs");
    assert_eq!(status(&chat, &id), "paused");
    let body = say(&chat, "back");
    assert_eq!(body.reply, "Resumed: Graphs");
    assert_eq!(body.task.unwrap().status, "running");
}

#[test]
fn back_resumes_the_most_recently_paused_and_names_it() {
    let chat = Chat::new();
    let ids = ["first", "second", "third"].map(|title| new(&chat, title, Some(30)));
    for i in [2, 0, 1] {
        chat.tasks.start(&ids[i]).unwrap();
        chat.clock.advance(1.0);
        chat.tasks.pause(&ids[i], &PauseIn::default()).unwrap();
    }
    assert_eq!(say(&chat, "back").reply, "Resumed: second");
    assert_eq!(
        ids.map(|id| status(&chat, &id)),
        ["paused", "running", "paused"].map(String::from)
    );
}

#[test]
fn stopping_words_ask_for_the_outcome_and_change_nothing() {
    for (word, preset) in [
        ("done", None),
        ("ho gaya", None),
        ("stuck", Some("stuck")),
        ("partly", Some("partly")),
    ] {
        for paused in [false, true] {
            let chat = Chat::new();
            let id = new(&chat, "t", Some(30));
            say(&chat, "start");
            if paused {
                say(&chat, "break");
            }
            chat.clock.advance(5.0);
            let body = say(&chat, word);
            assert_eq!(body.needs, Some(Needs::Outcome));
            assert_eq!(body.preset.as_deref(), preset);
            assert_eq!(body.reply, "How did it go: t");
            assert_eq!(task_id(&body), Some(id.as_str()));
            assert_eq!(body.stop_at, Some(chat.clock.now()));
            assert_eq!(body.task.unwrap().stop_requested_at, Some(chat.clock.now()));
            assert_eq!(
                status(&chat, &id),
                if paused { "paused" } else { "running" }
            );
        }
    }
}

#[test]
fn undo_and_today() {
    let chat = Chat::new();
    assert_eq!(say(&chat, "undo").reply, "Nothing to undo.");
    let id = new(&chat, "Graphs", Some(30));
    say(&chat, "start");
    assert_eq!(say(&chat, "undo").reply, "Undone: Graphs");
    assert_eq!(status(&chat, &id), "ready");
    assert_eq!(say(&chat, "undo").reply, "Nothing to undo.");
    let body = say(&chat, "today");
    assert_eq!(
        (body.command, body.reply.as_str()),
        (Some(Command::Today), "Here's today.")
    );
    assert!(body.task.is_none());
}
