"""Take a slice out of a door as a typed `Subgraph`, and hand it to rustworkx.

Importable only with the `rustworkx` extra (`pip install egraph-sdk[rustworkx]`): the graph library is this module's
reason to exist, and importing it here keeps every other module of the SDK light.
"""

import asyncio
from collections.abc import Sequence
from typing import Literal

import rustworkx
from beartype import beartype

from egraph_sdk.clients.door import DoorClient
from egraph_sdk.errors import DoorError
from egraph_sdk.models.door import Content, Depth, Span
from egraph_sdk.models.export import Subgraph


async def _content(door: DoorClient, node: str, depth: Depth) -> Content:
    """The text of the slice: inline, or through a job when the door says the slice is too large for inline work."""
    try:
        return await door.content(node, depth=depth)
    except DoorError as refusal:
        match refusal.code:
            case "too-large":
                job = await door.content(node, depth=depth, async_=True)
                await job.wait()
                return await job.result()
            case _:
                raise


@beartype
async def subgraph(
    door: DoorClient,
    node: str,
    depth: Depth | Literal["node", "subtree"] = Depth.SUBTREE,
    content: bool = False,
    ns: Sequence[str] = (),
) -> Subgraph:
    """The slice of `node` as the door holds it: nodes, edges, the layers of `ns` (every namespace when empty) and,
    with `content`, the text of each node — read through a job when the slice is past the door's inline limit."""
    depth = Depth(depth)
    try:
        async with asyncio.TaskGroup() as group:
            cut = group.create_task(door.cut(node, depth=depth))
            layers = group.create_task(door.annotations(node, depth=depth, ns=ns))
            text = group.create_task(_content(door, node, depth)) if content else None
    except* DoorError as refusals:
        ### The caller handles the door's refusal, not the group the concurrent asks wrapped it in.
        raise refusals.exceptions[0] from None
    return Subgraph(
        node=node,
        nodes=cut.result().nodes,
        edges=cut.result().edges,
        layers=layers.result().layers,
        contents=text.result().content if text else {},
    )


@beartype
def to_rustworkx(graph: Subgraph) -> rustworkx.PyDiGraph:
    """A directed rustworkx graph of the slice. A node's payload is `{id, label, name, layers, content}` (`content` the
    text, `None` where the door gave none); an edge's is `{label, weight}`; indices follow `graph.nodes`."""
    digraph = rustworkx.PyDiGraph()
    indices = digraph.add_nodes_from(
        [
            {
                "id": node.id,
                "label": node.label,
                "name": node.name,
                "layers": graph.layers.get(node.id, {}),
                "content": span.text if isinstance(span := graph.contents.get(node.id), Span) else None,
            }
            for node in graph.nodes
        ]
    )
    at = dict(zip((node.id for node in graph.nodes), indices, strict=True))
    digraph.add_edges_from(
        [(at[edge.from_], at[edge.to], {"label": edge.label, "weight": edge.weight}) for edge in graph.edges]
    )
    return digraph
