"""Grouping helpers shared by the engines: groups of positions to one label per position."""

from collections.abc import Iterable
from itertools import chain

import numpy as np


def label_groups(groups: Iterable[Iterable[int]], size: int) -> np.ndarray:
    """One label per position `0..size`: the index of its group; a position in no group takes a label of its own."""
    listed = [list(group) for group in groups]
    members = np.fromiter(chain.from_iterable(listed), dtype=np.int64)
    labels = np.arange(len(listed), len(listed) + size, dtype=np.int64)
    labels[members] = np.repeat(np.arange(len(listed), dtype=np.int64), [len(group) for group in listed])
    return labels
