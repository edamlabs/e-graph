import pytest

from ebench.ops.label import label_groups


@pytest.mark.parametrize(
    ("groups", "size", "labels"),
    [
        ([[0, 2], [1]], 3, [0, 1, 0]),
        ([[1, 2]], 4, [1, 0, 0, 4]),
        ([], 2, [0, 1]),
    ],
    ids=["partition", "leftover-positions-stand-alone", "no-groups"],
)
async def test_label_groups_numbers_groups_and_gives_the_unlisted_a_label_each(
    groups: list[list[int]], size: int, labels: list[int]
) -> None:
    assert label_groups(groups, size).tolist() == labels
