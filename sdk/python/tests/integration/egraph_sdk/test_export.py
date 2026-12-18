from collections.abc import Awaitable, Callable
from pathlib import Path

import pytest

from egraph_sdk.clients.door import DoorClient
from egraph_sdk.export import subgraph, to_rustworkx
from egraph_sdk.models.door import Depth

TOP = "module:pkg"


@pytest.mark.parametrize("inline_limit", [5_000, 3], ids=["inline", "job"])
async def test_subgraph_to_rustworkx_is_the_slice_with_each_functions_text(
    package: tuple[Path, Path],
    tally: Callable[..., Path],
    serving: Callable[..., Awaitable[str]],
    tmp_path: Path,
    inline_limit: int,
) -> None:
    root, out = package
    args = (
        "--root",
        str(root),
        "--annotators",
        str(tally(inline_limit=inline_limit)),
        "--jobs",
        str(tmp_path / "jobs"),
    )
    door = DoorClient(await serving(out, *args))

    digraph = to_rustworkx(await subgraph(door, TOP, Depth.SUBTREE, content=True))

    assert (digraph.num_nodes(), digraph.num_edges()) == (7, 3)
    assert {(digraph[a]["name"], digraph[b]["name"]) for a, b, _ in digraph.weighted_edge_list()} == {
        ("pkg/a.py", "pkg/b.py"),
        ("pkg/a.py", "pkg/c.py"),
        ("pkg/b.py", "pkg/c.py"),
    }
    functions = {p["id"]: p["content"] for p in digraph.nodes() if p["label"] == "Function"}
    assert sorted(functions.values()) == [
        "def one():\n    return 1",
        "def three():\n    return 3",
        "def two():\n    return 2",
    ]


async def test_subgraph_of_a_part_keeps_only_what_is_inside_it(
    package: tuple[Path, Path], serving: Callable[..., Awaitable[str]]
) -> None:
    root, out = package
    door = DoorClient(await serving(out, "--root", str(root)))

    part = to_rustworkx(await subgraph(door, "file:pkg/a.py", "subtree"))
    alone = to_rustworkx(await subgraph(door, "file:pkg/a.py", "node", content=True))

    assert (part.num_nodes(), part.num_edges()) == (2, 0)
    assert (alone.num_nodes(), alone.num_edges()) == (1, 0)
    assert alone[0]["content"] == (root / "pkg/a.py").read_text()
    assert part[0]["content"] is None
