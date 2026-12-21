from collections.abc import Callable
from pathlib import Path

from ebench.dataset import Dataset
from ebench.ingest.ogb import OgbIngest


async def test_ogb_run_joins_the_graphs_into_one_disjoint_union(
    resources: Path, tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = OgbIngest(resources / "code2", tmp_path / "ogbg-code2").run()
    dataset = Dataset.open(out)
    assert dataset.vertices().tolist() == [1, 2, 3, 4, 5, 6]
    assert dataset.edges()[0].tolist() == [[1, 2], [2, 3], [2, 4], [5, 6]]
    assert sidecar(out, "vgraph") == ["1\t0", "2\t0", "3\t0", "4\t0", "5\t1", "6\t1"]
    assert sidecar(out, "vlabel")[:2] == ["1\tModule", "2\tFunctionDef"]
    assert set(sidecar(out, "etype")) == {"ast"}
