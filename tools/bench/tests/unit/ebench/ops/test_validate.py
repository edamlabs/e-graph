from collections.abc import Sequence

import numpy as np
import pytest

from ebench.contract import RULES, Algorithm, Output, Rule
from ebench.ops.validate import validate_compare, validate_modularity, validate_score


def out(values: Sequence[float], ids: Sequence[int] | None = None) -> Output:
    return Output(np.array(ids if ids is not None else range(len(values)), dtype=np.int64), np.array(values))


@pytest.mark.parametrize(
    ("got", "want", "ok"),
    [
        ([0, 1, 1, 9223372036854775807], [0, 1, 1, 9223372036854775807], True),
        ([0, 1, 2], [0, 1, 3], False),
        ([0.0, 2.5, np.inf], [0.0, 2.5, np.inf], True),
        ([0.0, 2.5, np.inf], [0.0, 2.5, 7.0], False),
    ],
    ids=["equal", "one-differs", "infinity-matches", "infinity-differs"],
)
async def test_validate_exact(got: list[float], want: list[float], ok: bool) -> None:
    assert validate_compare(Rule.EXACT, out(got), out(want)).ok is ok


@pytest.mark.parametrize(
    ("got", "want", "ok"),
    [
        ([5, 5, 7, 7], [1, 1, 2, 2], True),
        ([5, 5, 5, 7], [1, 1, 2, 2], False),
        ([5, 6, 7, 8], [1, 1, 2, 2], False),
        ([1, 1, 1, 1], [1, 1, 2, 2], False),
        ([1, 2, 1, 2], [3, 4, 3, 4], True),
    ],
    ids=["relabelled", "moved-vertex", "split", "merged", "interleaved"],
)
async def test_validate_partition(got: list[int], want: list[int], ok: bool) -> None:
    assert validate_compare(Rule.PARTITION, out(got), out(want)).ok is ok


@pytest.mark.parametrize(
    ("got", "want", "ok"),
    [
        ([0.5, 0.25], [0.50004, 0.25], True),
        ([0.5, 0.25], [0.5006, 0.25], False),
        ([0.0, 0.0], [0.0, 1e-9], False),
        ([0.0, 0.0], [0.0, 0.0], True),
    ],
    ids=["within", "beyond", "zero-against-tiny", "zeros"],
)
async def test_validate_epsilon(got: list[float], want: list[float], ok: bool) -> None:
    assert validate_compare(Rule.EPSILON, out(got), out(want)).ok is ok


async def test_validate_compare_refuses_other_vertex_sets() -> None:
    verdict = validate_compare(Rule.EXACT, out([1, 2], ids=[0, 1]), out([1, 2], ids=[0, 2]))
    assert not verdict.ok
    assert "vertices" in verdict.detail


async def test_validate_modularity_scores_two_triangles() -> None:
    edges = np.array([(0, 1), (1, 2), (0, 2), (3, 4), (4, 5), (3, 5), (2, 3)])
    split = validate_modularity(edges, np.array([0, 0, 0, 1, 1, 1]))
    whole = validate_modularity(edges, np.zeros(6, dtype=np.int64))
    assert split == pytest.approx(5 / 14)
    assert whole == pytest.approx(0.0)


@pytest.mark.parametrize(
    ("scores", "bad"),
    [
        ({"a": 0.40, "b": 0.395}, []),
        ({"a": 0.40, "b": 0.38}, ["b"]),
        ({"a": 0.40, "b": 0.0, "c": 0.401}, ["b"]),
    ],
    ids=["close", "far", "three"],
)
async def test_validate_score_flags_arms_below_the_best(scores: dict[str, float], bad: list[str]) -> None:
    assert sorted(arm for arm, verdict in validate_score(scores).items() if not verdict.ok) == bad


async def test_rules_cover_every_algorithm() -> None:
    assert set(RULES) == set(Algorithm)
