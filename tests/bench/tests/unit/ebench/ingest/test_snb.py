from collections import Counter
from collections.abc import Callable
from pathlib import Path

from ebench.dataset import Dataset
from ebench.ingest.snb import SnbIngest


async def test_snb_run_reads_vertices_and_edges_from_the_headers(
    resources: Path, tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = SnbIngest(resources / "snb", tmp_path / "snb-fixture").run()
    dataset = Dataset.open(out)
    labels = Counter(line.split("\t")[1] for line in sidecar(out, "vlabel"))
    kinds = Counter(sidecar(out, "etype"))
    assert (len(dataset.vertices()), len(dataset.edges()[0])) == (9, 10)
    assert labels == {"Place": 2, "Tag": 2, "TagClass": 1, "Person": 2, "Post": 1, "Comment": 1}
    assert kinds == {"isPartOf": 1, "hasType": 2, "knows": 2, "hasInterest": 2, "hasCreator": 2, "replyOf": 1}
    assert dataset.properties["meta.dropped-edges"] == "0"


async def test_snb_run_keeps_the_ids_of_different_types_apart(
    resources: Path, tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = SnbIngest(resources / "snb", tmp_path / "snb-fixture").run()
    keys = [line.split("\t")[1] for line in sidecar(out, "ids")]
    assert {"place:0", "tag:0", "organisation:0"} & set(keys) == {"place:0", "tag:0"}
