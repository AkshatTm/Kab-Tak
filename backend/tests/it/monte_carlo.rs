use std::f64::consts::LN_2;

use kabtak_backend::plan::monte_carlo::{Item, Outcome, SEED, Totals, simulate};
use serde_json::Value;

use crate::level_a::{close, f, golden};

fn item(point_min: f64) -> Item {
    Item {
        point_min,
        residuals: vec![],
        low_priority: false,
    }
}

fn low(point_min: f64) -> Item {
    Item {
        low_priority: true,
        ..item(point_min)
    }
}

fn with(point_min: f64, residuals: &[(f64, f64)]) -> Item {
    Item {
        residuals: residuals.to_vec(),
        ..item(point_min)
    }
}

fn noisy(point_min: f64) -> Item {
    with(point_min, &[(-LN_2, 1.0), (0.0, 1.0), (LN_2, 1.0)])
}

fn run(items: &[Item], available: f64, buffer: f64) -> Outcome {
    simulate(items, available, buffer, SEED)
}

#[test]
fn the_same_input_gives_the_same_output() {
    let items = [noisy(30.0), noisy(45.0)];
    assert_eq!(run(&items, 80.0, 5.0), run(&items, 80.0, 5.0));
}

#[test]
fn without_spread_the_plan_fits_or_it_does_not() {
    let one = [with(30.0, &[(0.0, 1.0)])];
    assert_eq!(run(&one, 30.0, 5.0).check.p_fit, 1.0);
    assert_eq!(run(&one, 29.0, 5.0).check.p_fit, 0.0);
    assert_eq!(run(&[item(30.0)], 30.0, 5.0).check.p_fit, 1.0);
}

#[test]
fn the_buffer_counts_once_per_switch() {
    assert_eq!(run(&[item(10.0)], 100.0, 5.0).check.median_min, 10.0);
    let three = [item(10.0), item(10.0), item(10.0)];
    assert_eq!(run(&three, 100.0, 5.0).check.median_min, 40.0);
}

#[test]
fn median_p80_and_chance_follow_the_residuals() {
    let got = run(&[noisy(60.0)], 60.0, 0.0).check;
    assert_eq!(got.median_min, 60.0);
    assert_eq!(got.p80_min, 120.0);
    assert!(got.p_fit > 0.6 && got.p_fit < 0.73);
}

#[test]
fn weights_shape_the_samples() {
    let skewed = with(60.0, &[(0.0, 1.0), (LN_2, 0.0)]);
    assert_eq!(run(&[skewed], 60.0, 0.0).check.p_fit, 1.0);
}

#[test]
fn nothing_is_dropped_when_it_fits() {
    let got = run(&[item(10.0), item(10.0)], 60.0, 5.0);
    assert_eq!((got.drop, got.after), (vec![], None));
}

#[test]
fn drops_low_priority_first_then_the_widest() {
    let items = [noisy(60.0), low(20.0), item(40.0)];
    assert_eq!(run(&items, 130.0, 0.0).drop, [1, 0]);
    assert!(run(&items, 250.0, 0.0).drop.is_empty());
}

#[test]
fn among_equal_spreads_the_longest_goes_first() {
    let got = run(&[item(20.0), item(50.0), item(30.0)], 60.0, 5.0);
    assert_eq!(got.drop, [1]);
    let after = got.after.unwrap();
    assert_eq!((after.p_fit, after.p80_min), (1.0, 55.0));
}

#[test]
fn never_suggests_dropping_everything() {
    assert!(run(&[item(90.0)], 30.0, 5.0).drop.is_empty());
    assert!(run(&[item(90.0), item(80.0)], 30.0, 5.0).drop.is_empty());
    assert_eq!(run(&[item(90.0), item(20.0)], 30.0, 5.0).drop, [0]);
}

#[test]
fn no_tasks() {
    let got = run(&[], 30.0, 5.0);
    assert_eq!(
        (got.check.median_min, got.check.p_fit, got.drop),
        (0.0, 1.0, vec![])
    );
}

fn check_totals(got: Totals, want: &Value) {
    close(got.median_min, f(&want["median_min"]));
    close(got.p80_min, f(&want["p80_min"]));
    close(got.p_fit, f(&want["p_fit"]));
}

#[test]
fn golden_monte_carlo_without_residuals() {
    for case in golden()["monte_carlo_no_residuals"].as_array().unwrap() {
        let items: Vec<Item> = case["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| Item {
                low_priority: i["low_priority"].as_bool().unwrap(),
                ..item(f(&i["point_min"]))
            })
            .collect();
        let got = run(&items, f(&case["available_min"]), f(&case["buffer_min"]));
        let want = &case["outcome"];
        check_totals(got.check, &want["check"]);
        let drop: Vec<u64> = got.drop.iter().map(|i| *i as u64).collect();
        assert_eq!(serde_json::json!(drop), want["drop"], "{}", case["name"]);
        match got.after {
            Some(after) => check_totals(after, &want["after"]),
            None => assert!(want["after"].is_null()),
        }
    }
}
