import numpy as np
import pytest

from ebench.ops.stats import stats_interval, stats_ratio, stats_rounds


async def test_stats_interval_brackets_the_median_and_narrows_with_less_noise() -> None:
    quiet = stats_interval(np.array([10.0, 10.1, 9.9, 10.0, 10.05]))
    noisy = stats_interval(np.array([10.0, 14.0, 7.0, 12.0, 9.0]))
    assert quiet.low <= quiet.median <= quiet.high
    assert quiet.high - quiet.low < noisy.high - noisy.low


@pytest.mark.parametrize(
    ("other", "verdict"),
    [
        ([20.0, 21.0, 19.0, 20.5, 20.0], "baseline faster"),
        ([5.0, 5.2, 4.9, 5.1, 5.0], "baseline slower"),
        ([10.02, 9.97, 10.01, 10.0, 9.99], "no difference"),
        ([10.0, 14.0, 7.0, 12.0, 9.0], "no difference"),
    ],
    ids=["twice-as-slow", "twice-as-fast", "within-threshold", "noisy-straddles"],
)
async def test_stats_ratio_judges_the_interval_against_the_threshold(other: list[float], verdict: str) -> None:
    base = np.array([10.0, 10.0, 10.0, 10.0, 10.0])
    assert stats_ratio(base, np.array(other)).verdict == verdict


@pytest.mark.parametrize(
    ("cv", "rounds"),
    [(0.0, 3), (0.02, 3), (0.05, 4), (0.08, 10), (0.5, 15)],
    ids=["silent", "quiet", "steady", "noisy", "capped"],
)
async def test_stats_rounds_grows_with_the_noise_inside_its_bounds(cv: float, rounds: int) -> None:
    assert stats_rounds(cv) == rounds
