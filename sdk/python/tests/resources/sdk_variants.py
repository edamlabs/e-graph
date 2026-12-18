"""SDK annotators that misbehave or take their time, by name: `python sdk_variants.py noisy|failing|job [seconds]`."""

import asyncio
import sys
from collections.abc import Mapping
from typing import Annotated

from egraph_sdk.annotator import GraphAnnotator, NodeAnnotator
from egraph_sdk.models.input import GraphInput, NodeInput
from egraph_sdk.models.manifest import Cascade, Content, Mode, Namespace, Rollup
from egraph_sdk.stdio import serve
from egraph_sdk.values import Values


class Size(Values):
    size: Annotated[int, Rollup.SUM]


class Nodes(Values):
    nodes: Annotated[int, Rollup.MAX]


class NoisyAnnotator(NodeAnnotator[Size]):
    """Prints in `run`: stdout is the protocol's, so the SDK must keep the print out of it."""

    namespace = Namespace("acme.noisy", version="1")

    async def run(self, node: NodeInput) -> Size | None:
        print(f"visiting {node.node.id}")
        return Size(size=len(node.node.name))


class FailingAnnotator(NodeAnnotator[Size]):
    namespace = Namespace("acme.failing", version="1")

    async def run(self, node: NodeInput) -> Size | None:
        raise ValueError(f"cannot read {node.node.name}")


class JobAnnotator(GraphAnnotator[Nodes]):
    """A job over the whole graph: sleeps `seconds`, then says how many nodes there are."""

    namespace = Namespace("acme.job", version="1")
    mode = Mode.JOB

    async def run(self, graph: GraphInput) -> Mapping[str, Nodes]:
        await asyncio.sleep(float(sys.argv[2]) if len(sys.argv) > 2 else 0.0)
        return {"graph": Nodes(nodes=len(graph.graph.nodes))}


class ReaderAnnotator(NodeAnnotator[Size]):
    """Asks for its node's text and says how many bytes it holds."""

    namespace = Namespace("acme.reader", version="1")
    content = Content.NODE

    async def run(self, node: NodeInput) -> Size | None:
        return None if node.content is None else Size(size=len(node.content.encode()))


class CascadeAnnotator(NodeAnnotator[Size]):
    """Children first: each node is one, plus what its children said, so each says its subtree's size."""

    namespace = Namespace("acme.cascade", version="1")
    cascade = Cascade.UP

    async def run(self, node: NodeInput) -> Size | None:
        return Size(size=1 + sum(n for below in node.below.values() if isinstance(n := below["size"], int)))


VARIANTS = {
    "noisy": NoisyAnnotator,
    "failing": FailingAnnotator,
    "job": JobAnnotator,
    "reader": ReaderAnnotator,
    "cascade": CascadeAnnotator,
}

if __name__ == "__main__":
    serve(VARIANTS[sys.argv[1]]())
