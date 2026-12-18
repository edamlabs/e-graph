# egraph-sdk

Write an [e-graph](../../README.md) annotator as a typed class, and call the job API and the `egraph serve` door from
Python. Python 3.12+, two dependencies: `msgspec` (typed decode, JSON Schema) and `beartype` (runtime checks).

## An annotator

```python
from typing import Annotated

from egraph_sdk.annotator import NodeAnnotator
from egraph_sdk.models.input import NodeInput
from egraph_sdk.models.manifest import Namespace, Rollup
from egraph_sdk.stdio import serve
from egraph_sdk.values import Values


class Chars(Values):                                  # the namespace's values: their types are the JSON Schema
    chars: Annotated[int, Rollup.SUM]                 # each key declares how it rolls up the containment
    has_x: Annotated[bool, Rollup.ANY] = False


class CharsAnnotator(NodeAnnotator[Chars]):           # one base per scope: Source, Node, Partition, Graph
    namespace = Namespace("acme.chars", version="1")

    async def run(self, node: NodeInput) -> Chars | None:
        return Chars(chars=len(node.node.name), has_x="x" in node.node.name)


if __name__ == "__main__":
    serve(CharsAnnotator())                           # the stdio loop; print() goes to stderr, never the protocol
```

```toml
# annotators.toml
[[annotator]]
command = ["python", "chars.py"]
```

`egraph scan <root> --annotators annotators.toml`. Scope, roll-up, schema and `api_version` of the manifest are derived;
`mode`, `stage`, `reads`, `languages`, `content`, `cascade` and `concurrency` (default 16) are class attributes.
`cascade = Cascade.UP` (node scope only) runs children first: `NodeInput.below` maps each direct child's id to the values
this annotator put for it.

- A class that has no `run`, a non-`async` one, or one whose parameter or return does not fit its scope is refused with
  a `TypeError` (`DefinitionError`) when the class is created.
- `Source` and `Node` return `Values | None`; `Partition` and `Graph` return `Mapping[target, Values]` (a node id,
  `"graph"`, `"source:<uri>"`). A value of another type, or a field of the wrong type, is an `{"error": …}` answer.
- A message is a batch: its inputs run concurrently, at most `concurrency` at once; the first failure by input is the
  answer.

## Clients

```python
from pathlib import Path

from egraph_sdk.clients.door import DoorClient
from egraph_sdk.clients.jobs import JobsClient
from egraph_sdk.models.door import Depth

jobs = JobsClient(Path("jobs"))                       # `egraph` on PATH, or command=("target/release/egraph",)
[job] = await jobs.submit(Path("out/graph.json"), Path("annotators.toml"))
await jobs.wait(job.id, timeout=60)
document = await jobs.result(job.id)                  # the annotation/0.1 document

door = DoorClient("http://127.0.0.1:45176")           # egraph serve
layers = await door.annotations("node-id", depth=Depth.SUBTREE, ns=["acme.chars"])
text = await door.content("node-id")                  # needs a door that serves /content
```

## Tests

`make sdk` at the repository root: ruff, ty, then the unit and integration tiers. The integration tier builds the
release CLI and runs real scans, a live `egraph serve --port 0` and real jobs.
