from collections.abc import Callable
from pathlib import Path

import numpy as np
import pytest

from ebench.arms import Run
from ebench.contract import RULES, Algorithm, Output, Rule
from ebench.dataset import Dataset
from ebench.ops.validate import validate_compare, validate_modularity, validate_score

SUPPORTED = {
    "egraph": {"bfs", "scc", "layers"},
    "rustworkx": {"bfs", "scc", "wcc", "sssp", "layers"},
    "networkx": {"bfs", "scc", "wcc", "pagerank", "sssp", "layers", "louvain"},
    "graspologic": {"louvain"},
}
### networkx clusters undirected graphs only: Fagiolo's directed coefficient is not Graphalytics' LCC.
ALSO_UNDIRECTED = {"networkx": {"lcc"}}
REFERENCED = [a for a in Algorithm if a not in {Algorithm.SCC, Algorithm.LAYERS, Algorithm.LOUVAIN}]


def output(run: Run, root: Path) -> Output:
    assert run.result is not None, run.error
    assert run.result.output, run.result.notes
    return Output.read(root / run.result.output).sorted()


@pytest.mark.parametrize("arm", list(SUPPORTED))
async def test_arm_supports_what_it_declares_on_the_dataset_that_has_every_reference(
    arm: str, datasets: dict[str, Path], runner: Callable[[str, Path, Algorithm], Run]
) -> None:
    ran = {a.value: runner(arm, datasets["example-directed"], a) for a in Algorithm}
    assert all(r.result is not None for r in ran.values()), {a: r.error for a, r in ran.items() if r.error}
    assert {a for a, r in ran.items() if r.result and not r.result.unsupported} == SUPPORTED[arm]


@pytest.mark.parametrize("algorithm", REFERENCED, ids=lambda a: a.value)
@pytest.mark.parametrize("arm", list(SUPPORTED))
async def test_arm_agrees_with_the_graphalytics_reference_on_every_test_graph(
    arm: str,
    algorithm: Algorithm,
    datasets: dict[str, Path],
    runner: Callable[[str, Path, Algorithm], Run],
    tmp_path: Path,
) -> None:
    graphs = [(name, Dataset.open(path)) for name, path in datasets.items()]
    cases = [
        (name, reference, runner(arm, d.root, algorithm))
        for name, d in graphs
        if (reference := d.reference(algorithm)) is not None
    ]
    assert cases
    ran = [(name, reference, run) for name, reference, run in cases if run.result and not run.result.unsupported]
    wrong = [
        f"{name}: {verdict.detail}"
        for name, reference, run in ran
        if not (
            verdict := validate_compare(
                RULES[algorithm], output(run, tmp_path / arm / name / algorithm.value), reference
            )
        ).ok
    ]
    assert not wrong
    assert [r.error for _, _, r in cases if r.error] == []
    assert bool(ran) == (algorithm.value in SUPPORTED[arm] | ALSO_UNDIRECTED.get(arm, set()))


@pytest.mark.parametrize("algorithm", [Algorithm.SCC, Algorithm.LAYERS], ids=lambda a: a.value)
async def test_arms_agree_on_the_graphs_without_a_reference(
    algorithm: Algorithm, datasets: dict[str, Path], runner: Callable[[str, Path, Algorithm], Run], tmp_path: Path
) -> None:
    arms = [a for a, algorithms in SUPPORTED.items() if algorithm.value in algorithms]
    wrong = [
        f"{arm} on {name}: {verdict.detail}"
        for name, path in datasets.items()
        for arm in arms[1:]
        if not (
            verdict := validate_compare(
                RULES[algorithm],
                output(runner(arm, path, algorithm), tmp_path / arm / name / algorithm.value),
                output(runner(arms[0], path, algorithm), tmp_path / arms[0] / name / algorithm.value),
            )
        ).ok
    ]
    assert len(arms) > 1
    assert not wrong


async def test_louvain_arms_reach_the_same_modularity(
    datasets: dict[str, Path], runner: Callable[[str, Path, Algorithm], Run], tmp_path: Path
) -> None:
    assert RULES[Algorithm.LOUVAIN] is Rule.MODULARITY
    dataset = Dataset.open(datasets["example-directed"])
    edges, _ = dataset.edges()
    scores = {}
    for arm in ("networkx", "graspologic"):
        out = output(runner(arm, dataset.root, Algorithm.LOUVAIN), tmp_path / arm / dataset.name / "louvain")
        scores[arm] = validate_modularity(
            np.searchsorted(out.ids, edges), np.unique(out.values, return_inverse=True)[1].astype(np.int64)
        )
    assert all(v.ok for v in validate_score(scores).values()), scores
