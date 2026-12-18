from collections.abc import Callable, Mapping
from typing import Annotated

import pytest

from egraph_sdk.annotator import GraphAnnotator, NodeAnnotator, PartitionAnnotator, SourceAnnotator
from egraph_sdk.errors import DefinitionError, RunError, ValuesError
from egraph_sdk.models.graph import Graph, Json, Node
from egraph_sdk.models.input import GraphInput, NodeInput, PartitionInput, SourceInput
from egraph_sdk.models.manifest import Cascade, Content, Mode, Namespace, Rollup, Scope
from egraph_sdk.values import Values


class Chars(Values):
    chars: Annotated[int, Rollup.SUM]
    has_x: Annotated[bool, Rollup.ANY]


class Other(Values):
    n: int


NS = Namespace("acme.chars", version="1")


class CharsAnnotator(NodeAnnotator[Chars]):
    namespace = NS
    stage = 1
    reads = ("acme.other",)
    languages = ("rs",)

    async def run(self, node: NodeInput) -> Chars | None:
        name = node.node.name
        return Chars(chars=len(name), has_x="x" in name)


def a_node(name: str = "alpha") -> Node:
    return Node(id=f"n:{name}", label="Function", name=name)


async def test_annotator_manifest_is_derived() -> None:
    manifest = CharsAnnotator.manifest
    assert manifest.scope is Scope.NODE
    assert manifest.mode is Mode.DIRECT
    assert (manifest.stage, manifest.reads, manifest.languages, manifest.api_version) == (
        1,
        ("acme.other",),
        ("rs",),
        1,
    )
    assert manifest.namespace.rollup == {"chars": Rollup.SUM, "has_x": Rollup.ANY}
    assert manifest.namespace.provenance == "egraph-sdk:acme.chars@1"
    assert manifest.namespace.schema is not None
    assert manifest.namespace.schema["required"] == ["chars", "has_x"]


async def test_annotator_manifest_asks_content_only_when_declared() -> None:
    class Reads(NodeAnnotator[Chars]):
        namespace = Namespace("acme.reads", version="1")
        content = Content.NODE

        async def run(self, node: NodeInput) -> Chars | None:
            return None if node.content is None else Chars(chars=len(node.content), has_x="x" in node.content)

    assert CharsAnnotator.manifest.content is Content.NONE
    assert Reads.manifest.content is Content.NODE
    assert await Reads().patch(NodeInput(node=a_node(), content="xy")) != []
    assert await Reads().patch(NodeInput(node=a_node())) == []


async def test_annotator_manifest_keeps_a_declared_provenance() -> None:
    class Own(NodeAnnotator[Chars]):
        namespace = Namespace("acme.own", version="2", provenance="acme:own@2")

        async def run(self, node: NodeInput) -> Chars | None:
            return None

    assert Own.manifest.namespace.provenance == "acme:own@2"


async def test_annotator_node_patch_targets_the_node() -> None:
    patch = await CharsAnnotator().patch(NodeInput(node=a_node("axe")))
    assert [(p.target, p.key, p.value) for p in patch] == [("n:axe", "chars", 3), ("n:axe", "has_x", True)]


async def test_annotator_source_patch_targets_the_source_uri() -> None:
    class Lines(Values):
        lines: Annotated[int, Rollup.SUM]

    class LinesAnnotator(SourceAnnotator[Lines]):
        namespace = Namespace("acme.lines", version="1")

        async def run(self, source: SourceInput) -> Lines | None:
            return Lines(lines=source.text.count("\n")) if source.text else None

    full = await LinesAnnotator().patch(SourceInput(path="a.rs", text="x\ny\n"))
    empty = await LinesAnnotator().patch(SourceInput(path="b.rs", text=""))
    assert [(p.target, p.key, p.value) for p in full] == [("source:a.rs", "lines", 2)]
    assert empty == []


async def test_annotator_partition_and_graph_patch_by_target() -> None:
    class Size(Values):
        size: Annotated[int, Rollup.MAX]

    class PartitionSize(PartitionAnnotator[Size]):
        namespace = Namespace("acme.psize", version="1")

        async def run(self, partition: PartitionInput) -> Mapping[str, Size]:
            return {n.id: Size(size=len(n.name)) for n in partition.nodes}

    class GraphSize(GraphAnnotator[Size]):
        namespace = Namespace("acme.gsize", version="1")

        async def run(self, graph: GraphInput) -> Mapping[str, Size]:
            return {"graph": Size(size=len(graph.graph.nodes))}

    root = a_node("root")
    part = await PartitionSize().patch(PartitionInput(root=root, nodes=(root, a_node("kid"))))
    whole = await GraphSize().patch(GraphInput(graph=Graph(schema="graph/0.1", nodes=(root,), edges=())))
    assert [(p.target, p.value) for p in part] == [("n:root", 4), ("n:kid", 3)]
    assert [(p.target, p.key, p.value) for p in whole] == [("graph", "size", 1)]


async def test_annotator_patch_refuses_a_value_of_another_type() -> None:
    class Liar(NodeAnnotator[Chars]):
        namespace = Namespace("acme.liar", version="1")

        async def run(self, node: NodeInput) -> Chars | None:
            return Other(n=1)  # ty: ignore[invalid-explicit-return]

    with pytest.raises(RunError, match="Other"):
        await Liar().patch(NodeInput(node=a_node()))


async def test_annotator_patch_refuses_a_field_of_the_wrong_type() -> None:
    class Wrong(NodeAnnotator[Chars]):
        namespace = Namespace("acme.wrong", version="1")

        async def run(self, node: NodeInput) -> Chars | None:
            return Chars(chars="many", has_x=False)  # ty: ignore[invalid-argument-type]

    with pytest.raises(ValuesError, match="chars"):
        await Wrong().patch(NodeInput(node=a_node()))


def _missing_run() -> type:
    class Bad(NodeAnnotator[Chars]):
        namespace = NS

    return Bad


def _sync_run() -> type:
    class Bad(NodeAnnotator[Chars]):
        namespace = NS

        def run(self, node: NodeInput) -> Chars | None:  # ty: ignore[incompatible-method-override]
            return None

    return Bad


def _wrong_input() -> type:
    class Bad(NodeAnnotator[Chars]):
        namespace = NS

        async def run(self, node: SourceInput) -> Chars | None:  # ty: ignore[incompatible-method-override]
            return None

    return Bad


def _wrong_result() -> type:
    class Bad(NodeAnnotator[Chars]):
        namespace = NS

        async def run(self, node: NodeInput) -> Other | None:  # ty: ignore[incompatible-method-override]
            return None

    return Bad


def _result_shape_of_another_scope() -> type:
    class Bad(PartitionAnnotator[Chars]):
        namespace = NS

        async def run(self, partition: PartitionInput) -> Chars | None:  # ty: ignore[incompatible-method-override]
            return None

    return Bad


def _unannotated() -> type:
    class Bad(NodeAnnotator[Chars]):
        namespace = NS

        async def run(self, node):
            return None

    return Bad


def _too_many_parameters() -> type:
    class Bad(NodeAnnotator[Chars]):
        namespace = NS

        async def run(self, node: NodeInput, extra: int) -> Chars | None:  # ty: ignore[incompatible-method-override]
            return None

    return Bad


def _no_namespace() -> type:
    class Bad(NodeAnnotator[Chars]):
        async def run(self, node: NodeInput) -> Chars | None:
            return None

    return Bad


def _no_values() -> type:
    class Bad(NodeAnnotator):
        namespace = NS

        async def run(self, node: NodeInput) -> None:
            return None

    return Bad


def _source_in_job_mode() -> type:
    class Bad(SourceAnnotator[Chars]):
        namespace = NS
        mode = Mode.JOB

        async def run(self, source: SourceInput) -> Chars | None:
            return None

    return Bad


def _content_out_of_node_scope() -> type:
    class Bad(GraphAnnotator[Chars]):
        namespace = NS
        content = Content.NODE

        async def run(self, graph: GraphInput) -> Mapping[str, Chars]:
            return {}

    return Bad


def _cascade_out_of_node_scope() -> type:
    class Bad(PartitionAnnotator[Chars]):
        namespace = NS
        cascade = Cascade.UP

        async def run(self, partition: PartitionInput) -> Mapping[str, Chars]:
            return {}

    return Bad


def _no_concurrency() -> type:
    class Bad(NodeAnnotator[Chars]):
        namespace = NS
        concurrency = 0

        async def run(self, node: NodeInput) -> Chars | None:
            return None

    return Bad


REFUSED: dict[str, tuple[Callable[[], type], str]] = {
    "missing-run": (_missing_run, "run"),
    "sync-run": (_sync_run, "async"),
    "wrong-input": (_wrong_input, "NodeInput"),
    "wrong-result": (_wrong_result, "return"),
    "result-of-another-scope": (_result_shape_of_another_scope, "return"),
    "unannotated": (_unannotated, "annotat"),
    "too-many-parameters": (_too_many_parameters, "parameter"),
    "no-namespace": (_no_namespace, "namespace"),
    "no-values": (_no_values, "Values"),
    "source-in-job-mode": (_source_in_job_mode, "job"),
    "no-concurrency": (_no_concurrency, "concurrency"),
    "content-out-of-node-scope": (_content_out_of_node_scope, "content"),
    "cascade-out-of-node-scope": (_cascade_out_of_node_scope, "cascade"),
}


@pytest.mark.parametrize(("declare", "why"), REFUSED.values(), ids=REFUSED.keys())
async def test_annotator_class_is_refused_at_creation(declare: Callable[[], type], why: str) -> None:
    with pytest.raises(TypeError, match=why) as refusal:
        declare()
    assert isinstance(refusal.value, DefinitionError)


async def test_annotator_subclass_of_a_concrete_one_is_checked_too() -> None:
    with pytest.raises(DefinitionError):

        class Child(CharsAnnotator):
            async def run(self, node: SourceInput) -> Chars | None:  # ty: ignore[incompatible-method-override]
                return None

    class Fine(CharsAnnotator):
        namespace = Namespace("acme.fine", version="1")

    assert Fine.manifest.namespace.name == "acme.fine"
    assert Fine.manifest.stage == 1


async def test_annotator_cascade_is_declared_and_its_children_values_arrive_in_below() -> None:
    class Subtree(NodeAnnotator[Chars]):
        namespace = Namespace("acme.subtree", version="1")
        cascade = Cascade.UP

        async def run(self, node: NodeInput) -> Chars | None:
            return Chars(chars=1 + sum(n for v in node.below.values() if isinstance(n := v["chars"], int)), has_x=False)

    assert CharsAnnotator.manifest.cascade is Cascade.NONE
    assert Subtree.manifest.cascade is Cascade.UP
    below: dict[str, dict[str, Json]] = {"n:child": {"chars": 4, "has_x": False}}
    [put] = [p for p in await Subtree().patch(NodeInput(node=a_node(), below=below)) if p.key == "chars"]
    assert put.value == 5
