"""The report as typed values: what the harness found, before it is rendered or written."""

from dataclasses import dataclass

from ebench.ops.stats import Interval, Ratio
from ebench.ops.validate import Verdict


@dataclass(frozen=True, slots=True)
class Stat:
    """One metric of one arm in one cell: its median, the interval of it, and every sample."""

    interval: Interval
    samples: list[float]


@dataclass(frozen=True, slots=True)
class ArmReport:
    """One arm in one cell."""

    engine: str
    version: str
    threads: int
    notes: str
    n: int
    errors: list[str]
    algorithm_ms: Stat
    load_ms: Stat
    project_ms: Stat
    rss_kb: Stat
    vs_baseline: Ratio | None
    reference: Verdict | None
    peer: Verdict | None


@dataclass(frozen=True, slots=True)
class CellReport:
    """One dataset and algorithm: the arms that ran, the ones that could not, and how they agree."""

    dataset: str
    algorithm: str
    rule: str
    rounds: int
    baseline: str
    unsupported: dict[str, str]
    failed: dict[str, str]
    arms: dict[str, ArmReport]


@dataclass(frozen=True, slots=True)
class Meta:
    """Where and when the run happened."""

    date: str
    commit: str
    machine: str
    python: str
    threads: int
    warmup: int
    arms: list[str]


@dataclass(frozen=True, slots=True)
class Report:
    """A whole run."""

    meta: Meta
    cells: list[CellReport]
