use std::f64::consts::LN_2;

use kabtak_backend::calib::level_a::{
    Forecast, MODEL_VERSION, Sample, bias, forecast, log_ratio, weight, weighted_quantile,
};
use proptest::prelude::*;
use serde_json::Value;

pub fn golden() -> Value {
    serde_json::from_str(include_str!("../golden/calib.json")).unwrap()
}

pub fn close(got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-9 * want.abs().max(1.0),
        "got {got}, want {want}"
    );
}

pub fn f(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

pub fn pairs(value: &Value) -> Vec<(f64, f64)> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (f(&p[0]), f(&p[1])))
        .collect()
}

pub fn check_forecast(got: Forecast, want: &Value) {
    close(got.point_min, f(&want["point_min"]));
    close(got.low_min, f(&want["low_min"]));
    close(got.high_min, f(&want["high_min"]));
}

fn sample(category: Option<&str>, estimate: f64, actual: f64, age: f64) -> Sample {
    Sample {
        category_id: category.map(String::from),
        estimate_min: estimate,
        actual_min: actual,
        age_days: age,
        retro: false,
    }
}

fn many(n: usize, category: &str, estimate: f64, actual: f64) -> Vec<Sample> {
    vec![sample(Some(category), estimate, actual, 0.0); n]
}

fn two() -> Vec<Sample> {
    [many(3, "A", 10.0, 20.0), many(1, "B", 10.0, 10.0)].concat()
}

#[test]
fn model_version() {
    assert_eq!(MODEL_VERSION, "levelA-v2");
}

#[test]
fn no_data_uses_the_prior_and_has_no_spread() {
    close(bias(&[], Some("A"), 3.0, 21.0), 1.5f64.ln());
    let got = forecast(60.0, Some("A"), &[], 3.0, 21.0);
    close(got.point_min, 90.0);
    close(got.low_min, 90.0);
    close(got.high_min, 90.0);
}

#[test]
fn category_bias_is_pulled_toward_the_global_bias() {
    for (category, expected) in [
        (Some("A"), 0.875),
        (Some("B"), 0.5625),
        (Some("unknown"), 0.75),
        (None, 0.75),
    ] {
        close(bias(&two(), category, 3.0, 21.0), expected * LN_2);
    }
}

#[test]
fn interval_comes_from_pooled_residual_quantiles() {
    let got = forecast(100.0, Some("A"), &two(), 3.0, 21.0);
    close(got.point_min, 100.0 * 2f64.powf(0.875));
    close(got.low_min, 100.0 * 2f64.powf(0.3125));
    close(got.high_min, 200.0);
}

#[test]
fn k_changes_how_hard_a_category_is_pulled() {
    close(bias(&two(), Some("A"), 0.0, 21.0), LN_2);
}

#[test]
fn recency_and_retro_weights() {
    for (age, retro, expected) in [
        (0.0, false, 1.0),
        (21.0, false, 0.5),
        (0.0, true, 0.5),
        (21.0, true, 0.25),
        (-5.0, false, 1.0),
    ] {
        close(weight(age, retro, 21.0), expected);
    }
}

#[test]
fn old_rows_count_less() {
    let rows = [
        sample(Some("A"), 10.0, 20.0, 0.0),
        sample(Some("A"), 10.0, 10.0, 21.0),
    ];
    close(bias(&rows, None, 3.0, 21.0), LN_2 / 1.5);
}

#[test]
fn ratios_are_clipped() {
    close(log_ratio(60.0, 600.0), 5f64.ln());
    close(log_ratio(100.0, 1.0), 0.2f64.ln());
    close(log_ratio(10.0, 20.0), LN_2);
}

#[test]
fn weighted_quantile_picks_the_first_value_reaching_the_share() {
    let even = [(2.0, 1.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0), (-2.0, 1.0)];
    assert_eq!(weighted_quantile(&even, 0.1), -2.0);
    assert_eq!(weighted_quantile(&even, 0.9), 2.0);
    assert_eq!(weighted_quantile(&[(-1.0, 9.0), (5.0, 1.0)], 0.9), -1.0);
    assert_eq!(weighted_quantile(&[(-1.0, 1.0), (5.0, 9.0)], 0.1), -1.0);
}

#[test]
fn residuals_are_pooled_below_fifteen_rows() {
    for (own, pooled) in [(14, true), (15, false)] {
        let rows = [
            many(own, "A", 10.0, 10.0),
            many(10, "B", 10.0, 50.0),
            many(10, "B", 10.0, 2.0),
        ]
        .concat();
        let got = forecast(100.0, Some("A"), &rows, 3.0, 21.0);
        assert_eq!(got.high_min > got.point_min * 1.01, pooled);
    }
}

#[test]
fn the_range_always_contains_the_point() {
    let rows = [many(19, "c", 10.0, 10.0), many(1, "c", 10.0, 50.0)].concat();
    let got = forecast(100.0, Some("c"), &rows, 3.0, 21.0);
    close(got.low_min, 100.0);
    assert!((got.point_min - 108.380).abs() < 0.001);
    assert_eq!(got.high_min, got.point_min);
}

fn category() -> impl Strategy<Value = Option<&'static str>> {
    prop_oneof![Just(Some("A")), Just(Some("B")), Just(None)]
}

fn any_sample() -> impl Strategy<Value = Sample> {
    (
        category(),
        1.0..10_000.0,
        0.01..100_000.0,
        0.0..5_000.0,
        any::<bool>(),
    )
        .prop_map(|(c, estimate, actual, age, retro)| Sample {
            retro,
            ..sample(c, estimate, actual, age)
        })
}

proptest! {
    #[test]
    fn every_forecast_is_finite_positive_and_ordered(
        rows in prop::collection::vec(any_sample(), 0..40),
        c in category(),
        estimate in 1.0..10_000.0f64,
    ) {
        let got = forecast(estimate, c, &rows, 3.0, 21.0);
        for value in [got.point_min, got.low_min, got.high_min] {
            prop_assert!(value.is_finite() && value > 0.0);
        }
        prop_assert!(got.low_min <= got.high_min);
    }

    #[test]
    fn rows_too_old_to_weigh_anything_are_ignored(age in 25_000.0..10_000_000.0f64) {
        let rows = [sample(Some("A"), 10.0, 20.0, age)];
        let point = forecast(60.0, Some("A"), &rows, 3.0, 21.0).point_min;
        prop_assert!((point - 90.0).abs() < 1e-6);
    }
}

#[test]
fn golden_level_a_quantiles() {
    let data = golden();
    for case in data["level_a"].as_array().unwrap() {
        let samples: Vec<Sample> = case["samples"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| Sample {
                category_id: s["category_id"].as_str().map(String::from),
                estimate_min: f(&s["estimate_min"]),
                actual_min: f(&s["actual_min"]),
                age_days: f(&s["age_days"]),
                retro: s["retro"].as_bool().unwrap(),
            })
            .collect();
        let category = case["category_id"].as_str();
        let (k, half_life) = (f(&case["k"]), f(&case["half_life"]));
        close(bias(&samples, category, k, half_life), f(&case["bias"]));
        let got = forecast(f(&case["estimate_min"]), category, &samples, k, half_life);
        check_forecast(got, &case["forecast"]);
    }
    for case in data["weighted_quantile"].as_array().unwrap() {
        let got = weighted_quantile(&pairs(&case["pairs"]), f(&case["q"]));
        close(got, f(&case["result"]));
    }
}
