"""The values an annotator writes: a typed struct whose fields carry their roll-up and whose type is the schema."""

import inspect
import types
import typing
from collections.abc import Callable, Iterator, Mapping
from typing import Annotated, ClassVar, Final

import msgspec

from egraph_sdk.errors import DefinitionError, ValuesError
from egraph_sdk.models.graph import Json
from egraph_sdk.models.manifest import Rollup

SCALARS: Final = frozenset({int, float, bool, str})
SEQUENCES: Final = frozenset({list, set, frozenset, tuple})


def _atoms(hint: object) -> list[object]:
    """The members of a union without `None`, or the hint itself."""
    return (
        [m for m in typing.get_args(hint) if m is not type(None)]
        if typing.get_origin(hint) in {typing.Union, types.UnionType}
        else [hint]
    )


def _only(*allowed: type) -> Callable[[object], bool]:
    return lambda hint: set(_atoms(hint)) <= set(allowed)


def _scalars(hint: object) -> bool:
    """Scalars, or one sequence of them: what a SET takes."""
    return all(
        a in SCALARS or (typing.get_origin(a) in SEQUENCES and all(s in SCALARS for s in _atoms(typing.get_args(a)[0])))
        for a in _atoms(hint)
    )


### A `bool` is an `int` to Python and not a number to the engine, so the numeric kinds list their atoms exactly.
FITS: Final[Mapping[Rollup, Callable[[object], bool]]] = {
    Rollup.COUNT: lambda _: True,
    Rollup.SUM: _only(int, float),
    Rollup.MIN: _only(int, float),
    Rollup.MAX: _only(int, float),
    Rollup.ANY: _only(bool),
    Rollup.ALL: _only(bool),
    Rollup.SET: _scalars,
}


class Values(msgspec.Struct, kw_only=True):
    """Typed values for one namespace. Declare each field as `Annotated[int, Rollup.SUM]` to roll it up.

    A field left `None` is not put at all. The class itself is the namespace's JSON Schema.
    """

    _rollup: ClassVar[dict[str, Rollup]] = {}

    def __init_subclass__(cls) -> None:
        super().__init_subclass__()
        cls._rollup = {**cls._rollup, **cls._init_subclass_rollup()}

    @classmethod
    def _init_subclass_rollup(cls) -> dict[str, Rollup]:
        declared = {
            name: (typing.get_args(hint)[0], [m for m in typing.get_args(hint)[1:] if isinstance(m, Rollup)])
            for name, hint in inspect.get_annotations(cls, eval_str=True).items()
            if typing.get_origin(hint) is Annotated
        }
        problems = [
            f"{cls.__name__}.{name}: {message}"
            for name, (hint, kinds) in declared.items()
            for message in (
                ["more than one roll-up"]
                if len(kinds) > 1
                else [f"{kinds[0].value} does not take {hint}"]
                if kinds and not FITS[kinds[0]](hint)
                else []
            )
        ]
        if problems:
            raise DefinitionError("; ".join(problems))
        return {name: kinds[0] for name, (_, kinds) in declared.items() if kinds}

    ############################################################

    ##### PUBLIC #####

    @classmethod
    def rollup(cls) -> dict[str, Rollup]:
        """The roll-up of each key that declares one."""
        return dict(cls._rollup)

    @classmethod
    def schema(cls) -> dict[str, Json]:
        """The JSON Schema of the values, the struct inlined so the namespace carries one self-contained object."""
        full = msgspec.json.schema(cls)
        defs = dict(full.get("$defs", {}))
        body = defs.pop(full["$ref"].rsplit("/", 1)[-1])
        return {**body, **({"$defs": defs} if defs else {})}

    def puts(self) -> Iterator[tuple[str, Json]]:
        """Each present field as `(key, value)`, once the whole struct is proven to hold what it declares.

        Raises:
            ValuesError: a field's value is not of its declared type.
        """
        plain = msgspec.to_builtins(self)
        try:
            msgspec.convert(plain, type(self))
        except msgspec.ValidationError as error:
            raise ValuesError(f"{type(self).__name__}: {error}") from error
        return ((key, value) for key, value in plain.items() if value is not None)
