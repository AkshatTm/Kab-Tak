import math

import pytest
from hypothesis import given
from hypothesis import strategies as st

from app.calib.level_a import (
    MODEL_VERSION,
    Sample,
    bias,
    forecast,
    log_ratio,
    weight,
    weighted_quantile,
)

LN2 = math.log(2)


def sample(category: str | None, estimate: float, actual: float) -> Sample:
    return Sample(category, estimate, actual, age_days=0)


TWO = [sample("A", 10, 20)] * 3 + [sample("B", 10, 10)]


def test_model_version() -> None:
    assert MODEL_VERSION == "levelA-v2"


def test_no_data_uses_the_prior_and_has_no_spread() -> None:
    assert bias([], "A") == pytest.approx(math.log(1.5))
    got = forecast(60, "A", [])
    assert (got.point_min, got.low_min, got.high_min) == pytest.approx((90, 90, 90))


@pytest.mark.parametrize(
    ("category", "expected"),
    [("A", 0.875), ("B", 0.5625), ("unknown", 0.75), (None, 0.75)],
)
def test_category_bias_is_pulled_toward_the_global_bias(
    category: str | None, expected: float
) -> None:
    assert bias(TWO, category) == pytest.approx(expected * LN2)


def test_interval_comes_from_pooled_residual_quantiles() -> None:
    got = forecast(100, "A", TWO)
    assert got.point_min == pytest.approx(100 * 2**0.875)
    assert got.low_min == pytest.approx(100 * 2**0.3125)
    assert got.high_min == pytest.approx(200)


def test_k_changes_how_hard_a_category_is_pulled() -> None:
    assert bias(TWO, "A", k=0) == pytest.approx(LN2)


@pytest.mark.parametrize(
    ("age", "retro", "expected"),
    [(0, False, 1), (21, False, 0.5), (0, True, 0.5), (21, True, 0.25), (-5, False, 1)],
)
def test_recency_and_retro_weights(age: float, retro: bool, expected: float) -> None:
    assert weight(age, retro, 21) == pytest.approx(expected)


def test_old_rows_count_less() -> None:
    rows = [sample("A", 10, 20), Sample("A", 10, 10, age_days=21)]
    assert bias(rows, None) == pytest.approx(LN2 / 1.5)


@pytest.mark.parametrize(
    ("estimate", "actual", "expected"),
    [(60, 600, math.log(5)), (100, 1, math.log(0.2)), (10, 20, LN2)],
)
def test_ratios_are_clipped(estimate: float, actual: float, expected: float) -> None:
    assert log_ratio(estimate, actual) == pytest.approx(expected)


@pytest.mark.parametrize(
    ("pairs", "q", "expected"),
    [
        ([(2, 1), (-1, 1), (0, 1), (1, 1), (-2, 1)], 0.1, -2),
        ([(2, 1), (-1, 1), (0, 1), (1, 1), (-2, 1)], 0.9, 2),
        ([(-1, 9), (5, 1)], 0.9, -1),
        ([(-1, 1), (5, 9)], 0.1, -1),
    ],
)
def test_weighted_quantile(pairs: list[tuple[float, float]], q: float, expected: float) -> None:
    assert weighted_quantile(pairs, q) == expected


@pytest.mark.parametrize(("own", "pooled"), [(14, True), (15, False)])
def test_residuals_are_pooled_below_fifteen_rows(own: int, pooled: bool) -> None:
    rows = [sample("A", 10, 10)] * own + [sample("B", 10, 50)] * 10 + [sample("B", 10, 2)] * 10
    got = forecast(100, "A", rows)
    assert (got.high_min > got.point_min * 1.01) is pooled


rows_st = st.lists(
    st.builds(
        Sample,
        category_id=st.sampled_from(["A", "B", None]),
        estimate_min=st.floats(1, 10_000),
        actual_min=st.floats(0.01, 100_000),
        age_days=st.floats(0, 5_000),
        retro=st.booleans(),
    ),
    max_size=40,
)


@given(rows_st, st.sampled_from(["A", "B", None]), st.floats(1, 10_000))
def test_every_forecast_is_finite_positive_and_ordered(
    rows: list[Sample], category: str | None, estimate: float
) -> None:
    got = forecast(estimate, category, rows)
    for value in (got.point_min, got.low_min, got.high_min):
        assert math.isfinite(value) and value > 0
    assert got.low_min <= got.high_min


@given(st.floats(25_000, 10_000_000))
def test_rows_too_old_to_weigh_anything_are_ignored(age: float) -> None:
    rows = [Sample("A", 10, 20, age_days=age)]
    assert forecast(60, "A", rows).point_min == pytest.approx(90)


def test_the_range_always_contains_the_point() -> None:
    rows = [Sample("c", 10, 10, 0) for _ in range(19)] + [Sample("c", 10, 50, 0)]
    got = forecast(100, "c", rows)
    assert got.low_min == pytest.approx(100)
    assert got.point_min == pytest.approx(108.380, abs=0.001)
    assert got.high_min == got.point_min
