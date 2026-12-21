import hashlib
import tarfile
from pathlib import Path

import pytest

from ebench.fetch import ChecksumError, Entry, Fetcher, Kind

BODY = b"1 2\n2 3\n"


@pytest.fixture
def archive(tmp_path: Path) -> Path:
    path = tmp_path / "g.tar.zst"
    path.write_bytes(BODY)
    return path


@pytest.mark.parametrize(
    "entry",
    [
        Entry("g", len(BODY), md5=hashlib.md5(BODY).hexdigest()),
        Entry("g", len(BODY), sha256=hashlib.sha256(BODY).hexdigest()),
    ],
    ids=["md5", "sha256"],
)
async def test_fetcher_verify_accepts_the_published_digest(archive: Path, entry: Entry) -> None:
    Fetcher.verify(archive, entry)


@pytest.mark.parametrize(
    "entry",
    [
        Entry("g", len(BODY), md5="0" * 32),
        Entry("g", len(BODY), sha256="0" * 64),
        Entry("g", len(BODY) + 1, md5=hashlib.md5(BODY).hexdigest()),
    ],
    ids=["md5", "sha256", "size"],
)
async def test_fetcher_verify_refuses_a_wrong_digest_or_size(archive: Path, entry: Entry) -> None:
    with pytest.raises(ChecksumError):
        Fetcher.verify(archive, entry)


MANIFEST = """
[[dataset]]
name = "plain"
bytes = {size}
md5 = "{md5}"

[[dataset]]
name = "wanted"
kind = "retrieval"
group = "tiny"
format = "tar.gz"
url = "{url}"
bytes = {tar_size}
sha256 = "{tar_sha}"
convert = "snb"

[[dataset]]
name = "huge"
kind = "retrieval"
group = "tiny"
skip = "12 GB, over the 5 GB cap"
url = "https://example.org/huge.tar.zst"
"""


@pytest.fixture
def manifest(tmp_path: Path) -> Path:
    inner = tmp_path / "src" / "tiny"
    inner.mkdir(parents=True)
    (inner / "a.csv").write_text("id\n1\n")
    bundle = tmp_path / "wanted.tar.gz"
    with tarfile.open(bundle, "w:gz") as tar:
        tar.add(inner, arcname="tiny")
    path = tmp_path / "datasets.toml"
    path.write_text(
        MANIFEST.format(
            size=len(BODY),
            md5=hashlib.md5(BODY).hexdigest(),
            url=bundle.as_uri(),
            tar_size=bundle.stat().st_size,
            tar_sha=hashlib.sha256(bundle.read_bytes()).hexdigest(),
        )
    )
    return path


async def test_fetcher_entries_take_the_graphalytics_kind_unless_another_is_asked(
    manifest: Path, tmp_path: Path
) -> None:
    fetcher = Fetcher(tmp_path / "data", manifest)
    assert [e.name for e in fetcher.entries()] == ["plain"]
    assert [e.name for e in fetcher.entries(Kind.RETRIEVAL)] == ["wanted"]


async def test_fetcher_run_downloads_verifies_and_extracts_a_retrieval_entry_under_raw(
    manifest: Path, tmp_path: Path
) -> None:
    (target,) = Fetcher(tmp_path / "data", manifest).run(kind=Kind.RETRIEVAL)
    assert (target, (target / "tiny" / "a.csv").read_text()) == (tmp_path / "data" / "_raw" / "tiny", "id\n1\n")


async def test_fetcher_run_refuses_an_archive_that_is_not_the_pinned_one(manifest: Path, tmp_path: Path) -> None:
    manifest.write_text(manifest.read_text().replace('sha256 = "', 'sha256 = "0'))
    with pytest.raises(ChecksumError):
        Fetcher(tmp_path / "data", manifest).run(kind=Kind.RETRIEVAL)


@pytest.mark.parametrize("kind", list(Kind))
async def test_fetcher_manifest_pins_every_download_and_reasons_every_skip(kind: Kind) -> None:
    fetcher = Fetcher(Path("unused"))
    entries = fetcher.entries(kind) + fetcher.entries(kind, skipped=True)
    assert all(e.skip or (e.bytes > 0 and bool(e.md5) != bool(e.sha256)) for e in entries)
    assert all(e.url.startswith("https://") for e in entries)
