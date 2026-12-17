import asyncio

import pytest
from fakedoor import FakeDoor

from egraph_sdk.clients.door import DoorClient
from egraph_sdk.errors import DoorError
from egraph_sdk.models.door import Depth, Gone, Span, Staleness


async def test_door_projection_is_the_json_it_serves(door: FakeDoor) -> None:
    door.answers["/projection"] = (200, {"units": [{"id": "u"}]})
    assert await DoorClient(door.url).projection() == {"units": [{"id": "u"}]}


async def test_door_annotations_asks_the_query_and_types_the_slice(door: FakeDoor) -> None:
    door.answers["/annotations"] = (
        200,
        {"node": "n:1", "layers": {"n:1": {"acme": {"k": 1}}}, "rollups": {"n:1": {"acme": {"k": 3}}}},
    )
    slice_ = await DoorClient(door.url).annotations("n:1", depth=Depth.SUBTREE, ns=["acme", "other"])
    assert door.asked == ["/annotations?node=n%3A1&depth=subtree&ns=acme,other"]
    assert slice_.layers == {"n:1": {"acme": {"k": 1}}}
    assert slice_.rollups["n:1"]["acme"]["k"] == 3


async def test_door_annotations_defaults_to_the_node_and_every_namespace(door: FakeDoor) -> None:
    door.answers["/annotations"] = (200, {"node": "a"})
    slice_ = await DoorClient(door.url).annotations("a")
    assert door.asked == ["/annotations?node=a&depth=node"]
    assert slice_.layers == {}


async def test_door_content_tells_text_from_what_is_gone(door: FakeDoor) -> None:
    door.answers["/content"] = (
        200,
        {
            "node": "f",
            "content": {
                "f": {"uri": "a.rs", "start": 0, "end": 5, "text": "fn f()"},
                "g": {"uri": "a.rs", "state": "stale"},
            },
        },
    )
    content = await DoorClient(door.url).content("f", depth=Depth.SUBTREE)
    assert door.asked == ["/content?node=f&depth=subtree"]
    assert content.content["f"] == Span(uri="a.rs", start=0, end=5, text="fn f()")
    assert content.content["g"] == Gone(uri="a.rs", state=Staleness.STALE)


async def test_door_refusal_carries_the_doors_code(door: FakeDoor) -> None:
    door.answers["/annotations"] = (404, {"code": "unknown-node", "message": "no node `x`"})
    with pytest.raises(DoorError, match="unknown-node") as refusal:
        await DoorClient(door.url).annotations("x")
    assert (refusal.value.code, refusal.value.status) == ("unknown-node", 404)


async def test_door_refusal_that_is_not_the_doors_is_still_a_door_error(door: FakeDoor) -> None:
    door.answers["/projection"] = (502, "bad gateway")
    with pytest.raises(DoorError) as refusal:
        await DoorClient(door.url).projection()
    assert (refusal.value.code, refusal.value.status) == ("http", 502)


async def test_door_that_is_gone_is_unreachable(door: FakeDoor) -> None:
    url = door.url
    await asyncio.to_thread(door.close)
    with pytest.raises(DoorError) as refusal:
        await DoorClient(url, timeout=2).projection()
    assert refusal.value.code == "unreachable"
