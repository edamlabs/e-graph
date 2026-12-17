import json
from collections.abc import Awaitable, Callable
from pathlib import Path

import pytest

from egraph_sdk.clients.door import DoorClient
from egraph_sdk.errors import DoorError
from egraph_sdk.models.door import Depth


async def test_door_serves_the_layers_the_view_left_out(
    scan: Callable[..., Path], annotators: Callable[..., Path], serving: Callable[[Path], Awaitable[str]]
) -> None:
    out = scan("lazy", annotators(("sdk_chars.py",)))
    graph = json.loads((out / "graph.json").read_text())
    root = next(n["id"] for n in graph["nodes"] if n["parent"] is None)
    door = DoorClient(await serving(out))

    own = await door.annotations(root, ns=["acme.chars"])
    below = await door.annotations(root, depth=Depth.SUBTREE, ns=["acme.chars"])

    assert (await door.projection()) is not None
    assert set(below.layers) >= set(own.layers)
    assert len(below.layers) > 1, "a subtree answers more than its root"
    total = below.rollups[root]["acme.chars"]["chars"]
    assert total == sum(
        value for layers in below.layers.values() if isinstance(value := layers["acme.chars"]["chars"], int)
    )


async def test_door_refuses_an_unknown_node_with_its_code(
    scan: Callable[..., Path], annotators: Callable[..., Path], serving: Callable[[Path], Awaitable[str]]
) -> None:
    door = DoorClient(await serving(scan("refusal", annotators(("sdk_chars.py",)))))
    with pytest.raises(DoorError) as refusal:
        await door.annotations("no-such-node")
    assert (refusal.value.code, refusal.value.status) == ("unknown-node", 404)
