import hashlib
from pathlib import Path

import pytest

from ebench.fetch import ChecksumError, Entry, Fetcher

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
