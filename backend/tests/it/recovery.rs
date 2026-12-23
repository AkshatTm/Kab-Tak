use chrono::{DateTime, TimeDelta, Utc};
use kabtak_backend::Error;
use kabtak_backend::time::{At, Clock};
use kabtak_backend::timer::inputs::PauseIn;
use kabtak_backend::timer::recovery::{Reason, Suggestion, suggest_stop};
use kabtak_backend::timer::service::{Recovery, TaskService};

use crate::common::utc;
use crate::service::{Env, pause_at, stop_as};

fn t0() -> DateTime<Utc> {
    utc(2026, 1, 1, 12, 0)
}

fn at(minutes: i64) -> DateTime<Utc> {
    t0() + TimeDelta::minutes(minutes)
}

fn suggestion(at: DateTime<Utc>, reason: Reason) -> Suggestion {
    Suggestion { at, reason }
}

#[test]
fn suggest_stop_table() {
    use Reason::*;
    let cases = [
        (0, Some(10), 500, None, Some((10, LastSeen))),
        (0, Some(10), 500, Some(5), Some((5, StopRequested))),
        (0, Some(10), 500, Some(10), Some((10, StopRequested))),
        (0, Some(10), 500, Some(20), Some((10, LastSeen))),
        (0, None, 500, Some(5), Some((5, StopRequested))),
        (0, None, 500, None, Some((0, Started))),
        (20, Some(10), 500, None, Some((20, Started))),
        (10, Some(10), 500, None, Some((10, Started))),
        (0, Some(900), 500, None, Some((0, Started))),
        (500, Some(10), 500, None, None),
        (600, Some(10), 500, Some(5), None),
    ];
    for (start, from, to, requested, expected) in cases {
        let got = suggest_stop(at(start), from.map(at), at(to), requested.map(at));
        assert_eq!(got, expected.map(|(m, reason)| suggestion(at(m), reason)));
    }
}

fn running(env: &Env) -> String {
    let id = env.mk("t", Some(40));
    env.svc.start(&id).unwrap();
    id
}

fn pending(svc: &TaskService, id: &str) -> Option<DateTime<Utc>> {
    svc.get_task(id).unwrap().stop_requested_at
}

fn count(env: &Env, kind: &str) -> usize {
    env.events().iter().filter(|e| e.kind == kind).count()
}

fn found(svc: &TaskService) -> Recovery {
    svc.recovery().unwrap().unwrap()
}

fn beat(env: &Env, minutes: u32) -> DateTime<Utc> {
    for _ in 0..minutes {
        env.clock.advance(1.0);
        env.svc.heartbeat().unwrap();
    }
    env.clock.now()
}

#[test]
fn request_stop_is_remembered_and_changes_nothing() {
    let env = Env::new();
    let id = running(&env);
    let asked = env.clock.advance(5.0);
    let view = env.svc.request_stop(&id, None).unwrap();
    assert_eq!(
        (view.task.status.as_str(), view.stop_requested_at),
        ("running", Some(asked))
    );
    assert_eq!(view.open_session_start, Some(t0()));
}

#[test]
fn later_actions_clear_a_pending_stop() {
    for clearer in ["stop", "pause", "resume", "undo", "keep_going"] {
        let env = Env::new();
        let id = running(&env);
        env.clock.advance(5.0);
        if clearer == "resume" {
            env.svc.pause(&id, &PauseIn::default()).unwrap();
        }
        env.svc.request_stop(&id, None).unwrap();
        env.clock.advance(1.0);
        match clearer {
            "stop" => env.svc.stop(&id, &stop_as("done")),
            "pause" => env.svc.pause(&id, &PauseIn::default()),
            "resume" => env.svc.resume(&id),
            "undo" => env.svc.undo(),
            _ => env.svc.keep_going(&id, true),
        }
        .unwrap();
        assert_eq!(pending(&env.svc, &id), None, "{clearer}");
    }
}

#[test]
fn second_request_wins_and_survives_a_restart() {
    let env = Env::new();
    let id = running(&env);
    env.clock.advance(5.0);
    env.svc.request_stop(&id, None).unwrap();
    let newest = env.clock.advance(5.0);
    env.svc.request_stop(&id, None).unwrap();
    env.clock.advance(60.0);
    assert_eq!(pending(&env.restarted(), &id), Some(newest));
}

#[test]
fn request_stop_on_a_paused_task() {
    let env = Env::new();
    let id = running(&env);
    env.clock.advance(5.0);
    env.svc.pause(&id, &PauseIn::default()).unwrap();
    let asked = env.clock.advance(1.0);
    let view = env.svc.request_stop(&id, None).unwrap();
    assert_eq!(view.stop_requested_at, Some(asked));
}

#[test]
fn undo_after_a_request_undoes_the_same_timer_event() {
    let env = Env::new();
    let id = running(&env);
    env.clock.advance(5.0);
    env.svc.request_stop(&id, None).unwrap();
    assert_eq!(env.svc.undo().unwrap().task.status, "ready");
}

#[test]
fn request_stop_validates_like_stop() {
    let env = Env::new();
    let ready = env.mk("r", Some(10));
    assert!(matches!(
        env.svc.request_stop(&ready, None),
        Err(Error::InvalidTransition(_))
    ));
    let id = running(&env);
    let future = At::Aware(env.clock.now() + TimeDelta::minutes(1));
    assert!(matches!(
        env.svc.request_stop(&id, Some(future)),
        Err(Error::InvalidAt(_))
    ));
    assert!(matches!(
        env.svc.request_stop(&id, Some(At::Naive(t0().naive_utc()))),
        Err(Error::BadInput(_))
    ));
    assert_eq!(pending(&env.svc, &id), None);
    env.clock.advance(1.0);
    env.svc.stop(&id, &stop_as("done")).unwrap();
    assert!(matches!(
        env.svc.request_stop(&id, None),
        Err(Error::InvalidTransition(_))
    ));
}

#[test]
fn keep_going_twice_writes_one_event() {
    let env = Env::new();
    let id = running(&env);
    env.clock.advance(5.0);
    env.svc.request_stop(&id, None).unwrap();
    env.svc.keep_going(&id, true).unwrap();
    env.svc.keep_going(&id, true).unwrap();
    assert_eq!(count(&env, "stop_kept"), 1);
}

#[test]
fn keep_going_needs_a_running_or_paused_task() {
    let env = Env::new();
    let ready = env.mk("r", Some(10));
    assert!(matches!(
        env.svc.keep_going(&ready, true),
        Err(Error::InvalidTransition(_))
    ));
}

#[test]
fn restart_suggests_the_last_heartbeat() {
    let env = Env::new();
    env.svc.begin_run().unwrap();
    let id = running(&env);
    let last = beat(&env, 10);
    env.clock.advance(480.0);
    let later = env.restarted();
    later.begin_run().unwrap();
    let got = found(&later);
    assert_eq!(got.view.task.id, id);
    assert_eq!(got.suggestion, suggestion(last, Reason::LastSeen));
    assert_eq!((got.gap_end, got.long_gap), (env.clock.now(), true));
}

#[test]
fn sleep_keeps_the_beat_before_the_sleep() {
    let env = Env::new();
    env.svc.begin_run().unwrap();
    running(&env);
    let last = beat(&env, 3);
    env.clock.advance(480.0);
    env.svc.heartbeat().unwrap();
    let woke = env.clock.now();
    beat(&env, 2);
    let expected = (suggestion(last, Reason::LastSeen), woke, true);
    let got = found(&env.svc);
    assert_eq!((got.suggestion, got.gap_end, got.long_gap), expected);
    let later = env.restarted();
    later.begin_run().unwrap();
    let got = found(&later);
    assert_eq!((got.suggestion, got.gap_end, got.long_gap), expected);
}

#[test]
fn normal_beats_leave_no_gap() {
    let env = Env::new();
    env.svc.begin_run().unwrap();
    running(&env);
    beat(&env, 30);
    assert!(env.svc.recovery().unwrap().is_none());
}

#[test]
fn short_restart_is_not_long() {
    let env = Env::new();
    env.svc.begin_run().unwrap();
    running(&env);
    beat(&env, 3);
    env.clock.advance(2.0);
    let later = env.restarted();
    later.begin_run().unwrap();
    assert!(!found(&later).long_gap);
}

#[test]
fn first_boot_with_a_running_task_suggests_its_start() {
    let env = Env::new();
    running(&env);
    env.clock.advance(90.0);
    env.svc.begin_run().unwrap();
    let got = found(&env.svc);
    assert_eq!(got.suggestion, suggestion(t0(), Reason::Started));
    assert_eq!((got.gap_end, got.long_gap), (env.clock.now(), false));
}

#[test]
fn an_answered_gap_is_replaced_by_the_next() {
    let env = Env::new();
    env.svc.begin_run().unwrap();
    let id = running(&env);
    beat(&env, 3);
    env.clock.advance(480.0);
    env.svc.heartbeat().unwrap();
    env.svc.keep_going(&id, true).unwrap();
    env.svc.pause(&id, &PauseIn::default()).unwrap();
    env.svc.resume(&id).unwrap();
    let last = beat(&env, 3);
    env.clock.advance(480.0);
    env.svc.heartbeat().unwrap();
    assert_eq!(
        found(&env.svc).suggestion,
        suggestion(last, Reason::LastSeen)
    );
}

#[test]
fn keep_going_dismisses_the_gap() {
    let env = Env::new();
    env.svc.begin_run().unwrap();
    let id = running(&env);
    env.clock.advance(480.0);
    env.svc.heartbeat().unwrap();
    env.svc.keep_going(&id, true).unwrap();
    assert!(env.svc.recovery().unwrap().is_none());
    assert_eq!(count(&env, "stop_kept"), 0);
}

#[test]
fn no_recovery_for_later_or_paused_tasks() {
    let env = Env::new();
    env.svc.begin_run().unwrap();
    env.clock.advance(480.0);
    env.svc.heartbeat().unwrap();
    env.clock.advance(1.0);
    let id = running(&env);
    assert!(env.svc.recovery().unwrap().is_none());
    let seen = env.clock.now();
    env.clock.advance(480.0);
    env.svc.heartbeat().unwrap();
    env.svc.pause(&id, &pause_at(At::Aware(seen))).unwrap();
    assert!(env.svc.recovery().unwrap().is_none());
}

#[test]
fn recovered_stop_marks_the_session() {
    for (flag, reason) in [(true, "recovered"), (false, "stop")] {
        let env = Env::new();
        let id = running(&env);
        env.clock.advance(30.0);
        let mut body = stop_as("done");
        body.at = Some(At::Aware(at(10)));
        body.recovered = flag;
        env.svc.stop(&id, &body).unwrap();
        assert_eq!(env.sessions()[0].end_reason.as_deref(), Some(reason));
        assert_eq!(env.svc.get_task(&id).unwrap().task.active_min, Some(10.0));
    }
}

#[test]
fn a_timer_begun_before_the_first_beat_after_waking_is_not_forgotten() {
    for command in ["start", "resume"] {
        let env = Env::new();
        let id = env.mk("t", Some(40));
        if command == "resume" {
            env.svc.start(&id).unwrap();
            env.svc.pause(&id, &PauseIn::default()).unwrap();
        }
        env.svc.heartbeat().unwrap();
        env.clock.advance(480.0);
        match command {
            "start" => env.svc.start(&id),
            _ => env.svc.resume(&id),
        }
        .unwrap();
        env.clock.advance(0.5);
        env.svc.heartbeat().unwrap();
        assert!(env.svc.recovery().unwrap().is_none(), "{command}");
    }
}

#[test]
fn done_before_the_first_beat_after_waking_still_asks_about_the_sleep() {
    let env = Env::new();
    env.svc.heartbeat().unwrap();
    let id = running(&env);
    let seen = env.clock.advance(4.0);
    env.svc.heartbeat().unwrap();
    env.clock.advance(480.0);
    env.svc.request_stop(&id, None).unwrap();
    assert_eq!(
        found(&env.svc).suggestion,
        suggestion(seen, Reason::LastSeen)
    );
}

fn slept(env: &Env) -> (String, DateTime<Utc>) {
    env.svc.heartbeat().unwrap();
    let id = running(env);
    let seen = env.clock.advance(4.0);
    env.svc.heartbeat().unwrap();
    env.clock.advance(480.0);
    (id, seen)
}

fn needs_recovery(got: kabtak_backend::Result<kabtak_backend::timer::service::TaskView>) -> bool {
    matches!(got, Err(Error::RecoveryNeeded(text)) if text.contains("Were you still working?"))
}

#[test]
fn a_sleep_cannot_be_counted_as_work_unasked() {
    for action in ["pause", "stop"] {
        let env = Env::new();
        let (id, _) = slept(&env);
        let got = match action {
            "pause" => env.svc.pause(&id, &PauseIn::default()),
            _ => env.svc.stop(&id, &stop_as("done")),
        };
        assert!(needs_recovery(got), "{action}");
        assert_eq!(env.svc.get_task(&id).unwrap().task.status, "running");
        assert!(env.svc.recovery().unwrap().is_some());
    }
}

#[test]
fn the_recovered_stop_is_allowed() {
    let env = Env::new();
    let (id, seen) = slept(&env);
    let mut body = stop_as("done");
    body.at = Some(At::Aware(seen));
    body.recovered = true;
    assert_eq!(env.svc.stop(&id, &body).unwrap().task.active_min, Some(4.0));
}

#[test]
fn still_working_counts_the_whole_time() {
    let env = Env::new();
    let (id, _) = slept(&env);
    assert!(needs_recovery(env.svc.stop(&id, &stop_as("done"))));
    env.svc.keep_going(&id, true).unwrap();
    let done = env.svc.stop(&id, &stop_as("done")).unwrap();
    assert_eq!(done.task.active_min, Some(484.0));
}

#[test]
fn pausing_at_the_last_heartbeat_is_allowed() {
    let env = Env::new();
    let (id, seen) = slept(&env);
    let view = env.svc.pause(&id, &pause_at(At::Aware(seen))).unwrap();
    assert_eq!(view.closed_min, 4.0);
}

#[test]
fn a_short_restart_does_not_block_pause() {
    let env = Env::new();
    env.svc.heartbeat().unwrap();
    let id = running(&env);
    env.clock.advance(2.0);
    let again = env.restarted();
    again.begin_run().unwrap();
    env.clock.advance(1.0);
    let view = again.pause(&id, &PauseIn::default()).unwrap();
    assert_eq!(view.task.status, "paused");
}

#[test]
fn withdrawing_a_stop_request_does_not_answer_the_question() {
    let env = Env::new();
    let (id, _) = slept(&env);
    env.svc.request_stop(&id, None).unwrap();
    let view = env.svc.keep_going(&id, false).unwrap();
    assert_eq!(view.stop_requested_at, None);
    assert!(env.svc.recovery().unwrap().is_some());
    assert!(needs_recovery(env.svc.stop(&id, &stop_as("done"))));
}
