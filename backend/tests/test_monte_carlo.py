import math

from app.plan.monte_carlo import Item, simulate

NOISY = ((math.log(0.5), 1.0), (0.0, 1.0), (math.log(2), 1.0))


def test_the_same_input_gives_the_same_output() -> None:
    items = [Item(30, NOISY), Item(45, NOISY)]
    assert simulate(items, 80, 5) == simulate(items, 80, 5)


def test_without_spread_the_plan_fits_or_it_does_not() -> None:
    one = [Item(30, ((0.0, 1.0),))]
    assert simulate(one, 30, 5).check.p_fit == 1
    assert simulate(one, 29, 5).check.p_fit == 0
    assert simulate([Item(30)], 30, 5).check.p_fit == 1


def test_the_buffer_counts_once_per_switch() -> None:
    assert simulate([Item(10)], 100, 5).check.median_min == 10
    assert simulate([Item(10)] * 3, 100, 5).check.median_min == 40


def test_median_p80_and_chance_follow_the_residuals() -> None:
    got = simulate([Item(60, NOISY)], 60, 0).check
    assert got.median_min == 60
    assert got.p80_min == 120
    assert 0.6 < got.p_fit < 0.73


def test_weights_shape_the_samples() -> None:
    skewed = ((0.0, 1.0), (math.log(2), 0.0))
    assert simulate([Item(60, skewed)], 60, 0).check.p_fit == 1


def test_nothing_is_dropped_when_it_fits() -> None:
    got = simulate([Item(10), Item(10)], 60, 5)
    assert (got.drop, got.after) == ([], None)


def test_drops_low_priority_first_then_the_widest() -> None:
    items = [Item(60, NOISY), Item(20, low_priority=True), Item(40)]
    assert simulate(items, 130, 0).drop == [1, 0]
    assert simulate(items, 250, 0).drop == []


def test_among_equal_spreads_the_longest_goes_first() -> None:
    got = simulate([Item(20), Item(50), Item(30)], 60, 5)
    assert got.drop == [1]
    assert got.after is not None
    assert (got.after.p_fit, got.after.p80_min) == (1, 55)


def test_never_suggests_dropping_everything() -> None:
    assert simulate([Item(90)], 30, 5).drop == []
    assert simulate([Item(90), Item(80)], 30, 5).drop == []
    assert simulate([Item(90), Item(20)], 30, 5).drop == [0]


def test_no_tasks() -> None:
    got = simulate([], 30, 5)
    assert (got.check.median_min, got.check.p_fit, got.drop) == (0, 1, [])
