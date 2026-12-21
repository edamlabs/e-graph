from collections import Counter
from collections.abc import Callable
from pathlib import Path

from ebench.dataset import Dataset
from ebench.ingest.finbench import FinbenchIngest


async def test_finbench_run_types_vertices_by_file_and_edges_by_the_bank(
    resources: Path, tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = FinbenchIngest(resources / "finbench", tmp_path / "finbench-fixture").run()
    dataset = Dataset.open(out)
    labels = Counter(line.split("\t")[1] for line in sidecar(out, "vlabel"))
    assert (len(dataset.vertices()), len(dataset.edges()[0])) == (5, 4)
    assert labels == {"Person": 2, "Account": 2, "Loan": 1}
    assert Counter(sidecar(out, "etype")) == {"own": 2, "transfer": 1, "apply": 1}
    assert dataset.properties["meta.dropped-edges"] == "0"
