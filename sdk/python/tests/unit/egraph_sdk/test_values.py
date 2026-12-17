from typing import Annotated

import pytest

from egraph_sdk.errors import DefinitionError, ValuesError
from egraph_sdk.models.manifest import Rollup
from egraph_sdk.values import Values


class Chars(Values):
    """A node's size and whether it mentions x."""

    chars: Annotated[int, Rollup.SUM]
    has_x: Annotated[bool, Rollup.ANY] = False
    note: str | None = None


async def test_values_rollup_reads_the_annotations() -> None:
    assert Chars.rollup() == {"chars": Rollup.SUM, "has_x": Rollup.ANY}


async def test_values_schema_is_the_struct_inlined() -> None:
    schema = Chars.schema()
    assert schema["type"] == "object"
    assert schema["required"] == ["chars"]
    assert schema["properties"] == {
        "chars": {"type": "integer"},
        "has_x": {"type": "boolean", "default": False},
        "note": {"anyOf": [{"type": "string"}, {"type": "null"}], "default": None},
    }
    assert "$ref" not in schema


async def test_values_puts_skips_absent_fields() -> None:
    assert dict(Chars(chars=3).puts()) == {"chars": 3, "has_x": False}


async def test_values_puts_refuses_a_value_of_the_wrong_type() -> None:
    with pytest.raises(ValuesError, match="chars"):
        list(Chars(chars="three").puts())  # ty: ignore[invalid-argument-type]


@pytest.mark.parametrize(
    "declare",
    [
        lambda: type("Bad", (Values,), {"__annotations__": {"flag": Annotated[str, Rollup.SUM]}}),
        lambda: type("Bad", (Values,), {"__annotations__": {"n": Annotated[int, Rollup.ANY]}}),
        lambda: type("Bad", (Values,), {"__annotations__": {"flag": Annotated[int, Rollup.ALL]}}),
        lambda: type("Bad", (Values,), {"__annotations__": {"n": Annotated[bool, Rollup.SUM]}}),
        lambda: type("Bad", (Values,), {"__annotations__": {"n": Annotated[int, Rollup.SUM, Rollup.MAX]}}),
    ],
    ids=["sum-str", "any-int", "all-int", "sum-bool", "two-rollups"],
)
async def test_values_refuses_a_rollup_its_type_cannot_take(declare) -> None:
    with pytest.raises(DefinitionError):
        declare()


async def test_values_count_and_set_take_what_they_say() -> None:
    class Tags(Values):
        tags: Annotated[list[str], Rollup.SET]
        seen: Annotated[str, Rollup.COUNT]

    assert Tags.rollup() == {"tags": Rollup.SET, "seen": Rollup.COUNT}
