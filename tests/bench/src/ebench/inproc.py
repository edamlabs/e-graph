"""The in-process arm (bench/1): `python -m ebench.inproc --engine <name> --dataset <dir> --algorithm <a> --out <dir>`.

The engines are what GraphRAG frameworks run inside the Python process; load, project and algorithm are timed apart
and the process is the unit of peak memory, so one run is one process.
"""

import argparse
import resource
from collections.abc import Callable, Mapping
from pathlib import Path
from time import perf_counter
from typing import Final, Protocol

import numpy as np

from ebench.contract import SCHEMA, Algorithm, Result, Unsupported
from ebench.dataset import Dataset
from ebench.engines.graspologic import GraspologicEngine
from ebench.engines.networkx import NetworkxEngine
from ebench.engines.rustworkx import RustworkxEngine
from ebench.problem import Problem


class Engine(Protocol):
    """What an arm needs of an engine: a graph built from the problem and the algorithms it has run on it."""

    name: str
    version: str
    algorithms: Mapping[Algorithm, Callable[..., np.ndarray]]
    reasons: Mapping[Algorithm, str]

    def build(self, problem: Problem) -> object:
        """The engine's own graph of the problem."""
        ...


ENGINES: Final[Mapping[str, type[Engine]]] = {
    "rustworkx": RustworkxEngine,
    "networkx": NetworkxEngine,
    "graspologic": GraspologicEngine,
}


def lap[T](step: Callable[[], T]) -> tuple[T, float]:
    """The step's value and the milliseconds it took."""
    started = perf_counter()
    value = step()
    return value, (perf_counter() - started) * 1e3


def run(engine_name: str, dataset: Path, algorithm: Algorithm, out: Path, threads: int) -> Result:
    """One run: write `output.tsv` and `result.json` under `out` and return the result."""
    engine = ENGINES[engine_name]()
    out.mkdir(parents=True, exist_ok=True)
    base = {
        "schema": SCHEMA,
        "arm": engine_name,
        "engine": engine.name,
        "version": engine.version,
        "algorithm": algorithm.value,
        "dataset": dataset.name,
        "threads": 1,
    }
    runner = engine.algorithms.get(algorithm)
    problem, load_ms = lap(lambda: Problem.of(Dataset.open(dataset)))
    why = engine.reasons.get(algorithm, "not implemented by the engine")
    project_ms = algorithm_ms = 0.0
    values = None
    try:
        graph, project_ms = (None, 0.0) if runner is None else lap(lambda: engine.build(problem))
        values, algorithm_ms = (None, 0.0) if runner is None else lap(lambda: runner(graph, problem))
    except Unsupported as reason:
        why = str(reason)
    if values is not None:
        order = np.argsort(problem.ids)
        text = "".join(f"{i}\t{v}\n" for i, v in zip(problem.ids[order].tolist(), values[order].tolist(), strict=True))
        (out / "output.tsv").write_text(text)
    result = Result(
        **base,
        load_ms=load_ms,
        project_ms=project_ms,
        algorithm_ms=algorithm_ms,
        rss_kb=resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
        output=None if values is None else "output.tsv",
        unsupported=values is None,
        notes=why if values is None else f"asked {threads} threads; single-process",
    )
    result.write(out / "result.json")
    return result


def main() -> None:
    """The command line of the contract."""
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=sorted(ENGINES), required=True)
    parser.add_argument("--dataset", type=Path, required=True)
    parser.add_argument("--algorithm", type=Algorithm, choices=list(Algorithm), required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--threads", type=int, default=4)
    args = parser.parse_args()
    run(args.engine, args.dataset, args.algorithm, args.out, args.threads)


if __name__ == "__main__":
    main()
