use kabtak_backend::calib::level_b::{
    MODEL_VERSION, PartSample, Parts, Rates, fit, fit_with, point,
};
use kabtak_backend::calib::nnls::nnls;
use proptest::prelude::*;
use serde_json::Value;

use crate::level_a::{close, f, golden};

fn parts(items: &[(&str, f64)]) -> Parts {
    items.iter().map(|(t, q)| (t.to_string(), *q)).collect()
}

fn row(minutes: f64, items: &[(&str, f64)]) -> PartSample {
    PartSample {
        parts: parts(items),
        minutes,
        age_days: 0.0,
        retro: false,
    }
}

fn line() -> Vec<PartSample> {
    vec![
        row(10.0, &[("p", 1.0)]),
        row(15.0, &[("p", 2.0)]),
        row(20.0, &[("p", 3.0)]),
    ]
}

fn with(mut rows: Vec<PartSample>, extra: PartSample) -> Vec<PartSample> {
    rows.push(extra);
    rows
}

#[test]
fn model_version() {
    assert_eq!(MODEL_VERSION, "levelB-v1");
}

#[test]
fn fits_setup_and_rate() {
    let got = fit(&line(), 21.0).unwrap();
    close(got.setup_min, 5.0);
    close(got.per_unit["p"], 5.0);
    close(point(&got, &parts(&[("p", 4.0)])).unwrap(), 25.0);
}

#[test]
fn needs_three_rows_per_part_type() {
    assert_eq!(fit(&line()[..2], 21.0), None);
    let two = vec![
        row(10.0, &[("p", 1.0)]),
        row(15.0, &[("p", 2.0)]),
        row(20.0, &[("q", 3.0)]),
        row(25.0, &[("p", 1.0), ("q", 1.0)]),
        row(30.0, &[("p", 2.0), ("q", 3.0)]),
    ];
    assert_eq!(fit(&two, 21.0), None);
    let six = with(two, row(35.0, &[("p", 4.0), ("q", 1.0)]));
    assert!(fit(&six, 21.0).is_some());
}

#[test]
fn no_rate_is_negative() {
    let rows = [
        row(30.0, &[("p", 1.0)]),
        row(20.0, &[("p", 2.0)]),
        row(10.0, &[("p", 3.0)]),
    ];
    let got = fit(&rows, 21.0).unwrap();
    close(got.setup_min, 20.0);
    close(got.per_unit["p"], 0.0);
}

#[test]
fn a_retro_row_weighs_half() {
    let rows = [
        row(10.0, &[("p", 1.0)]),
        row(10.0, &[("p", 1.0)]),
        PartSample {
            retro: true,
            ..row(40.0, &[("p", 1.0)])
        },
    ];
    let got = fit(&rows, 21.0).unwrap();
    close(got.setup_min + got.per_unit["p"], 16.0);
}

#[test]
fn point_is_none_when_it_cannot_say() {
    let rates = Rates {
        setup_min: 5.0,
        per_unit: parts(&[("p", 5.0)]),
    };
    assert_eq!(point(&rates, &Parts::new()), None);
    assert_eq!(point(&rates, &parts(&[("p", 1.0), ("q", 1.0)])), None);
    let free = Rates {
        setup_min: 0.0,
        per_unit: parts(&[("p", 0.0)]),
    };
    assert_eq!(point(&free, &parts(&[("p", 3.0)])), None);
}

#[test]
fn a_zero_quantity_row_does_not_count() {
    let zero = || row(500.0, &[("p", 0.0)]);
    assert_eq!(fit(&with(line(), zero()), 21.0), fit(&line(), 21.0));
    assert_eq!(fit(&with(line()[..2].to_vec(), zero()), 21.0), None);
    assert_eq!(fit(&[row(500.0, &[])], 21.0), None);
}

#[test]
fn a_solver_that_gives_up_means_no_rates() {
    assert_eq!(fit_with(&line(), 21.0, Some(0)), None);
}

fn any_row() -> impl Strategy<Value = PartSample> {
    (
        0.0..100.0,
        0.0..100.0,
        0.01..100_000.0,
        0.0..5_000.0,
        any::<bool>(),
    )
        .prop_map(|(p, q, minutes, age_days, retro)| PartSample {
            age_days,
            retro,
            ..row(minutes, &[("p", p), ("q", q)])
        })
}

proptest! {
    #[test]
    fn rates_are_finite_and_never_negative(rows in prop::collection::vec(any_row(), 0..30)) {
        if let Some(got) = fit(&rows, 21.0) {
            for value in std::iter::once(&got.setup_min).chain(got.per_unit.values()) {
                prop_assert!(value.is_finite() && *value >= 0.0);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(50))]
    #[test]
    fn noiseless_rows_are_reproduced(
        setup in 0.0..20.0f64,
        rate_p in 0.5..30.0f64,
        rate_q in 0.5..30.0f64,
        ages in prop::collection::vec(0.0..60.0f64, 8..20),
    ) {
        let rows: Vec<PartSample> = ages
            .iter()
            .enumerate()
            .map(|(i, age)| {
                let (p, q) = ((1 + i % 5) as f64, (1 + (i * 3) % 7) as f64);
                PartSample {
                    age_days: *age,
                    ..row(setup + rate_p * p + rate_q * q, &[("p", p), ("q", q)])
                }
            })
            .collect();
        let got = fit(&rows, 21.0).unwrap();
        for x in &rows {
            let value = point(&got, &x.parts).unwrap();
            prop_assert!((value - x.minutes).abs() <= 1e-4 * x.minutes);
        }
    }
}

pub fn read_parts(value: &Value) -> Parts {
    value
        .as_object()
        .unwrap()
        .iter()
        .map(|(t, q)| (t.clone(), f(q)))
        .collect()
}

pub fn check_rates(got: Option<&Rates>, want: &Value) {
    if want.is_null() {
        assert_eq!(got, None);
        return;
    }
    let got = got.unwrap();
    close(got.setup_min, f(&want["setup_min"]));
    let per_unit = read_parts(&want["per_unit"]);
    assert!(got.per_unit.keys().eq(per_unit.keys()));
    for (t, rate) in per_unit {
        close(got.per_unit[&t], rate);
    }
}

#[test]
fn golden_nnls() {
    for case in golden()["nnls"].as_array().unwrap() {
        let list = |v: &Value| v.as_array().unwrap().iter().map(f).collect::<Vec<_>>();
        let a: Vec<Vec<f64>> = case["a"].as_array().unwrap().iter().map(list).collect();
        let b = list(&case["b"]);
        let got = nnls(&a, &b, None).unwrap();
        let want = list(&case["x"]);
        assert_eq!(got.len(), want.len(), "{}", case["name"]);
        for (g, w) in got.iter().zip(&want) {
            assert!(
                (g - w).abs() <= 1e-9 * w.abs().max(1.0),
                "{}: {got:?} != {want:?}",
                case["name"]
            );
        }
        let rnorm = a
            .iter()
            .zip(&b)
            .map(|(r, b)| (r.iter().zip(&got).map(|(a, x)| a * x).sum::<f64>() - b).powi(2))
            .sum::<f64>()
            .sqrt();
        close(rnorm, f(&case["rnorm"]));
    }
}

#[test]
fn golden_level_b_fit() {
    for case in golden()["level_b_fit"].as_array().unwrap() {
        let rows: Vec<PartSample> = case["samples"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| PartSample {
                parts: read_parts(&s["parts"]),
                minutes: f(&s["minutes"]),
                age_days: f(&s["age_days"]),
                retro: s["retro"].as_bool().unwrap(),
            })
            .collect();
        let got = fit(&rows, f(&case["half_life"]));
        check_rates(got.as_ref(), &case["rates"]);
        let x3 = got.and_then(|r| point(&r, &parts(&[("x", 3.0)])));
        match case["point_x3"].as_f64() {
            Some(want) => close(x3.unwrap(), want),
            None => assert_eq!(x3, None),
        }
    }
}
