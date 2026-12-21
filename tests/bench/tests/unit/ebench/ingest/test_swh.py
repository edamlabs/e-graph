from collections import Counter
from collections.abc import Callable
from pathlib import Path

from ebench.dataset import Dataset
from ebench.ingest.swh import SwhIngest


async def test_swh_run_links_origins_to_snapshots_to_their_targets_and_revisions_to_parents(
    swh_raw: Path, tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = SwhIngest(swh_raw, tmp_path / "swh-popular-3k-python").run()
    dataset = Dataset.open(out)
    labels = Counter(line.split("\t")[1] for line in sidecar(out, "vlabel"))
    assert (len(dataset.vertices()), len(dataset.edges()[0])) == (7, 6)
    assert labels == {"Origin": 2, "Snapshot": 2, "Release": 1, "Revision": 2}
    assert Counter(sidecar(out, "etype")) == {"visit": 2, "branch": 2, "target": 1, "parent": 1}


async def test_swh_run_counts_the_edges_to_nodes_outside_the_tables(swh_raw: Path, tmp_path: Path) -> None:
    out = SwhIngest(swh_raw, tmp_path / "swh-popular-3k-python").run()
    assert Dataset.open(out).properties["meta.dropped-edges"] == "1"
