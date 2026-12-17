"""The SDK's twin of `raw_chars.py`: node scope, the characters of each node's name."""

from typing import Annotated

from egraph_sdk.annotator import NodeAnnotator
from egraph_sdk.models.input import NodeInput
from egraph_sdk.models.manifest import Namespace, Rollup
from egraph_sdk.stdio import serve
from egraph_sdk.values import Values


class Chars(Values):
    """The characters in a node's name."""

    chars: Annotated[int, Rollup.SUM]


class CharsAnnotator(NodeAnnotator[Chars]):
    namespace = Namespace("acme.chars", version="1", provenance="probe:acme.chars@1")

    async def run(self, node: NodeInput) -> Chars | None:
        return Chars(chars=len(node.node.name))


if __name__ == "__main__":
    serve(CharsAnnotator())
