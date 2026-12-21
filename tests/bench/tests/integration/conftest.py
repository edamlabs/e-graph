import os
import subprocess
from collections.abc import Callable
from pathlib import Path

import pytest

from ebench.arms import Arm, Run, arms_load
from ebench.contract import Algorithm
from ebench.fetch import Fetcher
from ebench.harness import DATA, HOME

TINY = [
    "example-directed",
    *(f"test-{a}-{d}" for a in ("bfs", "cdlp", "pr", "lcc", "wcc", "sssp") for d in ("directed", "undirected")),
]


@pytest.fixture(scope="session")
def egraph() -> Path:
    """The release binaries, built from the working tree: the CLI and the kernel's bench arm."""
    subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "cli"], cwd=HOME, check=True, env=os.environ)
    subprocess.run(
        ["cargo", "build", "-q", "--release", "--locked", "-p", "arms", "--bin", "kernel-arm"],
        cwd=HOME,
        check=True,
        env=os.environ,
    )
    return HOME / "target" / "release" / "egraph"


@pytest.fixture(scope="session")
def datasets(egraph: Path) -> dict[str, Path]:
    """The tiny Graphalytics graphs with their reference outputs, fetched and verified once."""
    return dict(zip(TINY, Fetcher(DATA).run(TINY), strict=True))


@pytest.fixture(scope="session")
def arms(egraph: Path) -> dict[str, Arm]:
    """Every arm of `arms.toml`."""
    return dict(arms_load())


@pytest.fixture
def runner(arms: dict[str, Arm], tmp_path: Path) -> Callable[[str, Path, Algorithm], Run]:
    """Runs an arm on a dataset and algorithm into a fresh directory."""

    def run(arm: str, dataset: Path, algorithm: Algorithm) -> Run:
        return arms[arm].run(HOME, dataset, algorithm, tmp_path / arm / dataset.name / algorithm.value, 4)

    return run
