import shutil
from pathlib import Path

import pytest

from ebench.fetch import MANIFEST, Fetcher, Kind
from ebench.retrieval import CONVERTERS, Retrieval

MANIFEST_TEXT = """
[[dataset]]
name = "snb-tiny"
kind = "retrieval"
group = "snb-tiny"
convert = "snb"
url = "https://example.org/snb-tiny.tar.zst"
bytes = 1
md5 = "0"
"""


@pytest.fixture
def root(resources: Path, tmp_path: Path) -> Path:
    shutil.copytree(resources / "snb", tmp_path / "data" / "_raw" / "snb-tiny")
    return tmp_path / "data"


@pytest.fixture
def manifest(tmp_path: Path) -> Path:
    path = tmp_path / "datasets.toml"
    path.write_text(MANIFEST_TEXT)
    return path


async def test_retrieval_run_converts_a_group_once(
    root: Path, manifest: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    (first,) = Retrieval(root, manifest).run()
    (first / "marker").touch()
    Retrieval(root, manifest).run(["snb-tiny"])
    assert (first.name, (first / "marker").exists(), "kept" in capsys.readouterr().out) == ("snb-tiny", True, True)


async def test_retrieval_manifest_names_a_converter_for_every_group() -> None:
    entries = Fetcher(Path("unused"), MANIFEST).entries(Kind.RETRIEVAL)
    assert {e.convert for e in entries} <= set(CONVERTERS)
    assert {c for c in CONVERTERS} == {e.convert for e in entries}
