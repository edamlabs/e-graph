"""The annotator door as classes: one base per scope, generic over its `Values`; the contract is checked at creation.

```python
class CharsAnnotator(NodeAnnotator[Chars]):
    namespace = Namespace("acme.chars", version="1")

    async def run(self, node: NodeInput) -> Chars | None: ...
```
"""

import inspect
import types
import typing
from collections.abc import Callable, Iterator, Mapping
from functools import singledispatch
from types import GenericAlias
from typing import ClassVar, Final

import msgspec
from beartype.door import TypeHint, is_bearable

from egraph_sdk.errors import DefinitionError, RunError
from egraph_sdk.models.input import GraphInput, NodeInput, PartitionInput, SourceInput
from egraph_sdk.models.manifest import Cascade, Content, Manifest, Mode, Namespace, Scope
from egraph_sdk.models.patch import Put
from egraph_sdk.values import Values

##### SCOPES #####

INPUTS: Final[Mapping[Scope, type]] = {
    Scope.SOURCE: SourceInput,
    Scope.NODE: NodeInput,
    Scope.PARTITION: PartitionInput,
    Scope.GRAPH: GraphInput,
}

### What `run` may return, by scope: one value for the input's own target, or a mapping of targets.
RESULTS: Final[Mapping[Scope, Callable[[type[Values]], object]]] = {
    Scope.SOURCE: lambda values: values | None,
    Scope.NODE: lambda values: values | None,
    Scope.PARTITION: lambda values: GenericAlias(Mapping, (str, values)),
    Scope.GRAPH: lambda values: GenericAlias(Mapping, (str, values)),
}


@singledispatch
def targets(input: object, result: object) -> Iterator[tuple[str, Values]]:
    """The `(target, values)` pairs a result puts for the input it answers."""
    raise NotImplementedError(type(input))


@targets.register
def _source_targets(input: SourceInput, result: Values | None) -> Iterator[tuple[str, Values]]:
    return iter([] if result is None else [(f"source:{input.path}", result)])


@targets.register
def _node_targets(input: NodeInput, result: Values | None) -> Iterator[tuple[str, Values]]:
    return iter([] if result is None else [(input.node.id, result)])


@targets.register
def _partition_targets(input: PartitionInput, result: Mapping[str, Values]) -> Iterator[tuple[str, Values]]:
    return iter(result.items())


@targets.register
def _graph_targets(input: GraphInput, result: Mapping[str, Values]) -> Iterator[tuple[str, Values]]:
    return iter(result.items())


##### ANNOTATORS #####


class Annotator[I, V: Values, R]:
    """What every scope base shares. Subclass a scope base, not this: `NodeAnnotator[Chars]`."""

    namespace: ClassVar[Namespace]
    mode: ClassVar[Mode] = Mode.DIRECT
    stage: ClassVar[int] = 0
    reads: ClassVar[tuple[str, ...]] = ()
    languages: ClassVar[tuple[str, ...]] = ()
    content: ClassVar[Content] = Content.NONE
    cascade: ClassVar[Cascade] = Cascade.NONE
    concurrency: ClassVar[int] = 16
    scope: ClassVar[Scope]
    values: ClassVar[type[Values]]
    manifest: ClassVar[Manifest]

    def __init_subclass__(cls, *, scope: Scope | None = None, **options: object) -> None:
        super().__init_subclass__(**options)
        if scope is not None:
            cls.scope = scope
            return
        problems = cls._init_subclass_declared()
        problems += [] if problems else cls._init_subclass_run()
        if problems:
            raise DefinitionError(f"{cls.__qualname__}: " + "; ".join(problems))
        cls.manifest = cls._init_subclass_manifest()

    @classmethod
    def _init_subclass_values(cls) -> type[Values] | None:
        """The `Values` named in `NodeAnnotator[Chars]`, or the parent's."""
        named = [
            arg
            for base in types.get_original_bases(cls)
            if isinstance(origin := typing.get_origin(base), type) and issubclass(origin, Annotator)
            for arg in typing.get_args(base)[:1]
            if isinstance(arg, type) and issubclass(arg, Values)
        ]
        return named[0] if named else getattr(cls, "values", None)

    @classmethod
    def _init_subclass_declared(cls) -> list[str]:
        cls.values = cls._init_subclass_values()  # ty: ignore[invalid-assignment]
        return [
            *([] if isinstance(getattr(cls, "namespace", None), Namespace) else ["declares no `namespace`"]),
            *([] if cls.values is not None else [f"has no Values: write {cls.__mro__[1].__name__}[YourValues]"]),
            *(
                ["a source annotator cannot be a job: a job reads a finished graph"]
                if cls.mode is Mode.JOB and cls.scope is Scope.SOURCE
                else []
            ),
            *([] if cls.concurrency >= 1 else ["concurrency must be at least 1"]),
            *(
                ["only a node annotator is handed content"]
                if cls.content is Content.NODE and cls.scope is not Scope.NODE
                else []
            ),
            *(
                ["only a node annotator can cascade: only a node has children to read"]
                if cls.cascade is Cascade.UP and cls.scope is not Scope.NODE
                else []
            ),
        ]

    @classmethod
    def _init_subclass_run(cls) -> list[str]:
        """What is wrong with `run`: its existence and shape first, its annotations once the shape holds."""
        run = cls.run
        parameters = list(inspect.signature(run).parameters.values())[1:]
        notes = inspect.get_annotations(run, eval_str=True)
        shape = [
            *([] if run is not Annotator.run else ["defines no `run`"]),
            *([] if inspect.iscoroutinefunction(run) else ["`run` must be `async def`"]),
            *(
                []
                if len(parameters) == 1
                else [f"`run` takes exactly one parameter, the input (it has {len(parameters)})"]
            ),
            *([] if {"return", *(p.name for p in parameters)} <= notes.keys() else ["`run` is not fully annotated"]),
        ]
        return shape or cls._init_subclass_types(notes, parameters[0].name)

    @classmethod
    def _init_subclass_types(cls, notes: Mapping[str, object], name: str) -> list[str]:
        wanted, allowed = INPUTS[cls.scope], RESULTS[cls.scope](cls.values)
        return [
            *(
                []
                if TypeHint(wanted).is_subhint(TypeHint(notes[name]))
                else [f"`run` takes {notes[name]}, the scope reads {wanted.__name__}"]
            ),
            *(
                []
                if TypeHint(notes["return"]).is_subhint(TypeHint(allowed))
                else [f"`run` return {notes['return']} does not fit {allowed}"]
            ),
        ]

    @classmethod
    def _init_subclass_manifest(cls) -> Manifest:
        namespace = msgspec.structs.replace(
            cls.namespace,
            provenance=cls.namespace.provenance or f"egraph-sdk:{cls.namespace.name}@{cls.namespace.version}",
            rollup=cls.values.rollup(),
            schema=cls.values.schema(),
        )
        return Manifest(
            namespace=namespace,
            scope=cls.scope,
            mode=cls.mode,
            stage=cls.stage,
            reads=cls.reads,
            languages=cls.languages,
            content=cls.content,
            cascade=cls.cascade,
        )

    ############################################################

    ##### PUBLIC #####

    async def run(self, input: I, /) -> R:
        """Answer one input of the scope; the one method a subclass writes."""
        raise NotImplementedError

    async def patch(self, input: I) -> list[Put]:
        """The values `run` puts for one input, as the wire sends them.

        Raises:
            RunError: `run` returned something that is not the scope's shape of this annotator's `Values`.
            ValuesError: a field holds a value of another type than it declares.
        """
        result = await self.run(input)
        shape = RESULTS[self.scope](self.values)
        if not is_bearable(result, shape):  # ty: ignore[invalid-type-form]
            raise RunError(f"{type(self).__name__} returned {type(result).__name__}, the scope takes {shape}")
        pairs = list(targets(input, result))
        alien = [type(v).__name__ for _, v in pairs if not isinstance(v, self.values)]
        if alien:
            raise RunError(f"{type(self).__name__} put {alien[0]}, not {self.values.__name__}")
        return [Put(target, key, value) for target, values in pairs for key, value in values.puts()]


##### SCOPE BASES #####


class SourceAnnotator[V: Values](Annotator[SourceInput, V, V | None], scope=Scope.SOURCE):
    """Reads one source beside the parse; its value lands on the source's unit."""


class NodeAnnotator[V: Values](Annotator[NodeInput, V, V | None], scope=Scope.NODE):
    """Reads one node with its ancestors and relations; its value lands on that node."""


class PartitionAnnotator[V: Values](Annotator[PartitionInput, V, Mapping[str, V]], scope=Scope.PARTITION):
    """Reads a root container and its subtree; returns values by target."""


class GraphAnnotator[V: Values](Annotator[GraphInput, V, Mapping[str, V]], scope=Scope.GRAPH):
    """Reads the whole graph, alone; returns values by target."""
