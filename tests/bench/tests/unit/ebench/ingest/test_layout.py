from collections.abc import Callable
from pathlib import Path

from ebench.dataset import Dataset
from ebench.ingest.layout import Layout


async def test_layout_writes_the_graph_and_its_typed_sidecars(
    tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = tmp_path / "tiny"
    with Layout(out) as layout:
        layout.vertex("a:1", "A")
        layout.vertex("b:1", "B")
        layout.vertex("a:1", "A")
        layout.edge("a:1", "b:1", "likes")
        layout.edge("b:1", "a:1", "knows")
        layout.edge("b:1", "zz:9", "knows")
    dataset = Dataset.open(out)
    assert dataset.vertices().tolist() == [1, 2]
    assert dataset.edges()[0].tolist() == [[1, 2], [2, 1]]
    assert sidecar(out, "vlabel") == ["1\tA", "2\tB"]
    assert sidecar(out, "etype") == ["likes", "knows"]
    assert sidecar(out, "ids") == ["1\ta:1", "2\tb:1"]


async def test_layout_counts_what_it_drops_and_names_the_busiest_source(tmp_path: Path) -> None:
    out = tmp_path / "tiny"
    with Layout(out) as layout:
        [layout.vertex(f"v:{i}", "V") for i in range(3)]
        layout.edge("v:2", "v:0", "t")
        layout.edge("v:2", "v:1", "t")
        layout.edge("v:0", "v:9", "t")
    properties = Dataset.open(out).properties
    assert (properties["meta.vertices"], properties["meta.edges"], properties["meta.dropped-edges"]) == ("3", "2", "1")
    assert properties["bfs.source-vertex"] == "3"


async def test_layout_blocks_number_anonymous_vertices_per_graph(
    tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = tmp_path / "forest"
    with Layout(out, graphs=True) as layout:
        first = layout.block(["Module", "Name"], graph=0)
        second = layout.block(["Module"], graph=1)
        layout.links([first, first], [first + 1, first + 1], "ast")
    assert (first, second) == (1, 3)
    assert sidecar(out, "vgraph") == ["1\t0", "2\t0", "3\t1"]
    assert sidecar(out, "vlabel") == ["1\tModule", "2\tName", "3\tModule"]
    assert sidecar(out, "etype") == ["ast", "ast"]
