from collections.abc import Callable
from pathlib import Path

from ebench.dataset import Dataset
from ebench.ingest.pokec import PokecIngest


async def test_pokec_run_projects_friendships_over_the_profiles(
    pokec_raw: Path, tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = PokecIngest(pokec_raw, tmp_path / "soc-pokec").run()
    dataset = Dataset.open(out)
    assert dataset.vertices().tolist() == [1, 2, 3, 4]
    assert dataset.edges()[0].tolist() == [[1, 4], [1, 3], [2, 1], [4, 2]]
    assert set(sidecar(out, "vlabel")) == {f"{i}\tUser" for i in range(1, 5)}
    assert set(sidecar(out, "etype")) == {"friend"}
    assert sidecar(out, "ids") == ["1\t1", "2\t2", "3\t11", "4\t13"]


async def test_pokec_run_keeps_the_profile_columns_asked_for_with_null_as_empty(
    pokec_raw: Path, tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = PokecIngest(pokec_raw, tmp_path / "soc-pokec").run()
    assert sidecar(out, "vprops") == [
        "id\tgender\tregion\tage",
        "1\t1\tzilinsky kraj, zilina\t26",
        "2\t0\tzilinsky kraj, kysucke nove mesto\t0",
        "3\t1\tbratislavsky kraj, bratislava\t",
        "4\t\t\t23",
    ]
