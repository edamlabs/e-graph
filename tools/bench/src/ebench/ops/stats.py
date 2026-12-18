"""The statistics of a cell: median and bootstrap interval, the paired ratio to the baseline, rounds from noise."""

from dataclasses import dataclass
from math import ceil
from typing import Final

import numpy as np

THRESHOLD: Final = 0.05
CONFIDENCE: Final = 0.95
RESAMPLES: Final = 2000
MIN_ROUNDS: Final = 3
MAX_ROUNDS: Final = 15
Z: Final = 1.96
SEED: Final = 7


@dataclass(frozen=True, slots=True)
class Interval:
    """A median and the bounds of its bootstrap interval."""

    median: float
    low: float
    high: float


@dataclass(frozen=True, slots=True)
class Ratio:
    """The paired ratio other/base per round, and whether the base beats the other beyond the threshold."""

    interval: Interval
    verdict: str


def stats_interval(samples: np.ndarray) -> Interval:
    """The median of the samples with a percentile bootstrap interval at 95 %."""
    rng = np.random.default_rng(SEED)
    medians = np.median(rng.choice(samples, size=(RESAMPLES, len(samples))), axis=1)
    low, high = np.quantile(medians, [(1 - CONFIDENCE) / 2, (1 + CONFIDENCE) / 2])
    return Interval(float(np.median(samples)), float(low), float(high))


def stats_ratio(base: np.ndarray, other: np.ndarray) -> Ratio:
    """Paired bootstrap on other/base round by round: `faster` when the whole interval clears 1 + threshold."""
    interval = stats_interval(other / base)
    verdict = (
        "baseline faster"
        if interval.low > 1 + THRESHOLD
        else "baseline slower"
        if interval.high < 1 / (1 + THRESHOLD)
        else "no difference"
    )
    return Ratio(interval, verdict)


def stats_rounds(cv: float) -> int:
    """Rounds needed to see a 5 % difference through a coefficient of variation `cv`, within 3 and 15."""
    return min(MAX_ROUNDS, max(MIN_ROUNDS, ceil((Z * cv / THRESHOLD) ** 2)))
