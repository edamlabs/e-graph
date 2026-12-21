"""The validators: two outputs of one algorithm told equal by the rule of the algorithm."""

from collections.abc import Callable, Mapping
from dataclasses import dataclass
from types import MappingProxyType
from typing import Final

import numpy as np

from ebench.contract import Output, Rule

EPSILON: Final = 1e-4
EXACT_FLOAT: Final = 1e-9
MODULARITY_GAP: Final = 0.01


@dataclass(frozen=True, slots=True)
class Verdict:
    """Whether two outputs agree, and what differs when they do not."""

    ok: bool
    detail: str = ""


def validate_exact(got: np.ndarray, want: np.ndarray) -> Verdict:
    """Equal value for value; floats to 1e-9 relative (sums in another order), infinities equal."""
    same = (got == want) | np.isclose(got, want, rtol=EXACT_FLOAT, atol=0.0)
    bad = int((~same).sum())
    return Verdict(bad == 0, f"{bad} of {len(got)} vertices differ")


def validate_partition(got: np.ndarray, want: np.ndarray) -> Verdict:
    """The same groups under any labels: each label of one side pairs with exactly one label of the other."""
    _, left = np.unique(got, return_inverse=True)
    _, right = np.unique(want, return_inverse=True)
    groups = int(left.max(initial=-1)) + 1, int(right.max(initial=-1)) + 1
    pairs = np.unique(left.astype(np.int64) * groups[1] + right).size
    return Verdict(pairs == groups[0] == groups[1], f"{groups[0]} groups against {groups[1]}, {pairs} distinct pairs")


def validate_epsilon(got: np.ndarray, want: np.ndarray) -> Verdict:
    """Equal to 1e-4 relative; a zero equals only a zero."""
    bad = int((~((got == want) | np.isclose(got, want, rtol=EPSILON, atol=0.0))).sum())
    return Verdict(bad == 0, f"{bad} of {len(got)} vertices beyond {EPSILON} relative")


COMPARE: Final[Mapping[Rule, Callable[[np.ndarray, np.ndarray], Verdict]]] = MappingProxyType(
    {Rule.EXACT: validate_exact, Rule.PARTITION: validate_partition, Rule.EPSILON: validate_epsilon}
)


def validate_compare(rule: Rule, got: Output, want: Output) -> Verdict:
    """`got` against `want` under a comparing rule, after checking both name the same vertices."""
    return (
        COMPARE[rule](got.values, want.values)
        if np.array_equal(got.ids, want.ids)
        else Verdict(False, f"vertices differ: {got.ids.size} against {want.ids.size}")
    )


def validate_modularity(edges: np.ndarray, groups: np.ndarray) -> float:
    """Newman's modularity of a partition over `(n, 2)` edges read undirected, one count per listed edge."""
    m = len(edges)
    inside = np.bincount(groups[edges[:, 0]][groups[edges[:, 0]] == groups[edges[:, 1]]], minlength=groups.max() + 1)
    degree = np.bincount(groups[edges.ravel()], minlength=groups.max() + 1)
    return float((inside / m - (degree / (2 * m)) ** 2).sum())


def validate_score(scores: Mapping[str, float]) -> dict[str, Verdict]:
    """Each arm's modularity against the best of them: within 0.01 passes."""
    best = max(scores.values())
    return {arm: Verdict(best - q <= MODULARITY_GAP, f"Q={q:.4f}, best {best:.4f}") for arm, q in scores.items()}
