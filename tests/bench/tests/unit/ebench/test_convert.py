import json
from pathlib import Path

import pytest

from ebench.convert import Convert
from ebench.dataset import Dataset

GRAPH = {
    "schema": "graph/0.1",
    "nodes": [
        {"id": "dir:a", "label": "Directory", "name": "a"},
        {"id": "file:a/x", "label": "File", "name": "x", "parent": "dir:a"},
        {"id": "file:a/y", "label": "File", "name": "y", "parent": "dir:a"},
        {"id": "file:a/z", "label": "File", "name": "z", "parent": "dir:a"},
        {"id": "fn:a/x:f", "label": "Function", "name": "f", "parent": "file:a/x"},
    ],
    "edges": [
        {"from": "file:a/x", "to": "file:a/y", "label": "imports"},
        {"from": "file:a/x", "to": "file:a/z", "label": "imports"},
        {"from": "file:a/y", "to": "file:a/z", "label": "imports"},
        {"from": "file:a/z", "to": "file:a/y", "label": "imports"},
        {"from": "fn:a/x:f", "to": "file:a/y", "label": "calls"},
    ],
}


@pytest.fixture
def converted(tmp_path: Path) -> Dataset:
    graph = tmp_path / "graph.json"
    graph.write_text(json.dumps(GRAPH))
    return Dataset.open(Convert(graph, tmp_path / "repo", labels=["imports"]).run())


async def test_convert_run_keeps_the_nodes_the_chosen_edges_join_and_their_siblings_of_the_same_label(
    converted: Dataset,
) -> None:
    assert converted.vertices().tolist() == [1, 2, 3]


async def test_convert_run_writes_the_chosen_labels_as_directed_edges_by_number(converted: Dataset) -> None:
    edges, weights = converted.edges()
    assert (edges.tolist(), weights, converted.directed) == ([[1, 2], [1, 3], [2, 3], [3, 2]], None, True)


async def test_convert_run_starts_the_search_from_the_busiest_vertex(converted: Dataset) -> None:
    assert converted.source == 1


async def test_convert_run_names_each_number_after_its_node(converted: Dataset) -> None:
    assert (converted.root / "repo.ids").read_text().splitlines() == ["1\tfile:a/x", "2\tfile:a/y", "3\tfile:a/z"]
