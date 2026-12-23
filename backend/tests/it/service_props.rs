use kabtak_backend::Error;
use kabtak_backend::db::rows::Task;
use kabtak_backend::timer::inputs::PauseIn;
use proptest::prelude::*;

use crate::service::{Env, stop_as};

fn check(env: &Env, ids: &[String]) {
    let tasks = env.db.read(|c| Task::select(c, "", [])).unwrap();
    let sessions = env.sessions();
    let running = tasks.iter().filter(|t| t.status == "running").count();
    assert!(running <= 1);
    assert_eq!(
        sessions.iter().filter(|s| s.end_at.is_none()).count(),
        running
    );
    for id in ids {
        let rows: Vec<_> = sessions.iter().filter(|s| &s.task_id == id).collect();
        for pair in rows.windows(2) {
            assert!(pair[0].end_at.unwrap() <= pair[1].start_at);
        }
    }
    for t in tasks.iter().filter(|t| t.status == "stopped") {
        assert!(t.active_min.unwrap() <= t.wall_min.unwrap() + 1e-9);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(25))]

    #[test]
    fn never_two_running_and_sessions_consistent(
        steps in prop::collection::vec((0..6u8, 0..3usize, 0..=90u32), 0..25)
    ) {
        let env = Env::new();
        let ids: Vec<String> = (0..3).map(|i| env.mk(&format!("t{i}"), Some(30))).collect();
        for (cmd, i, minutes) in steps {
            let id = &ids[i];
            let done = match cmd {
                0 => {
                    env.clock.advance(minutes.into());
                    continue;
                }
                1 => env.svc.start(id),
                2 => env.svc.resume(id),
                3 => env.svc.pause(id, &PauseIn::default()),
                4 => env.svc.stop(id, &stop_as("done")),
                _ => env.svc.undo(),
            };
            if let Err(error) = done {
                prop_assert!(!matches!(error, Error::Internal(_)), "{error}");
            }
            check(&env, &ids);
        }
    }
}
