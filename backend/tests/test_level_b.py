import math

import pytest
from hypothesis import given, settings
from hypothesis import strategies as st

import app.calib.level_b as level_b
from app.calib.level_b import MODEL_VERSION, PartSample, Rates, fit, point


def row(minutes: float, age: float = 0, retro: bool = False, **parts: float) -> PartSample:
    return PartSample(parts, minutes, age, retro)


LINE = [row(10, p=1), row(15, p=2), row(20, p=3)]


def test_model_version() -> None:
    assert MODEL_VERSION == "levelB-v1"


def test_fits_setup_and_rate() -> None:
    got = fit(LINE)
    assert got is not None
    assert (got.setup_min, got.per_unit["p"]) == pytest.approx((5, 5))
    assert type(got.setup_min) is float and type(got.per_unit["p"]) is float
    assert point(got, {"p": 4}) == pytest.approx(25)


def test_needs_three_rows_per_part_type() -> None:
    assert fit(LINE[:2]) is None
    two = [row(10, p=1), row(15, p=2), row(20, q=3), row(25, p=1, q=1), row(30, p=2, q=3)]
    assert fit(two) is None
    assert fit([*two, row(35, p=4, q=1)]) is not None


def test_no_rate_is_negative() -> None:
    got = fit([row(30, p=1), row(20, p=2), row(10, p=3)])
    assert got is not None
    assert (got.setup_min, got.per_unit["p"]) == pytest.approx((20, 0))


def test_a_retro_row_weighs_half() -> None:
    got = fit([row(10, p=1), row(10, p=1), row(40, p=1, retro=True)])
    assert got is not None
    assert got.setup_min + got.per_unit["p"] == pytest.approx(16)


def test_point_is_none_when_it_cannot_say() -> None:
    rates = Rates(5, {"p": 5})
    assert point(rates, {}) is None
    assert point(rates, {"p": 1, "q": 1}) is None
    assert point(Rates(0, {"p": 0}), {"p": 3}) is None


def test_a_zero_quantity_row_does_not_count() -> None:
    assert fit([*LINE, row(500, p=0)]) == fit(LINE)
    assert fit([*LINE[:2], row(500, p=0)]) is None
    assert fit([row(500)]) is None


def test_a_solver_that_gives_up_means_no_rates(monkeypatch: pytest.MonkeyPatch) -> None:
    def gives_up(*_: object) -> None:
        raise RuntimeError("Maximum number of iterations reached.")

    monkeypatch.setattr(level_b, "nnls", gives_up)
    assert fit(LINE) is None


qty = st.floats(0, 100)
any_row = st.builds(
    PartSample,
    parts=st.fixed_dictionaries({"p": qty, "q": qty}),
    minutes=st.floats(0.01, 100_000),
    age_days=st.floats(0, 5_000),
    retro=st.booleans(),
)


@given(st.lists(any_row, max_size=30))
def test_rates_are_finite_and_never_negative(rows: list[PartSample]) -> None:
    got = fit(rows)
    if got is not None:
        for value in (got.setup_min, *got.per_unit.values()):
            assert math.isfinite(value) and value >= 0


@settings(max_examples=50)
@given(
    st.floats(0, 20),
    st.floats(0.5, 30),
    st.floats(0.5, 30),
    st.lists(st.floats(0, 60), min_size=8, max_size=20),
)
def test_noiseless_rows_are_reproduced(
    setup: float, rate_p: float, rate_q: float, ages: list[float]
) -> None:
    rows = []
    for i, age in enumerate(ages):
        p, q = float(1 + i % 5), float(1 + (i * 3) % 7)
        rows.append(PartSample({"p": p, "q": q}, setup + rate_p * p + rate_q * q, age))
    got = fit(rows)
    assert got is not None
    for x in rows:
        assert point(got, x.parts) == pytest.approx(x.minutes, rel=1e-4)
