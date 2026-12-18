"""`make bench-data`: the archives of `datasets.toml` downloaded, verified and extracted under one root."""

import hashlib
import subprocess
import sys
import tomllib
import urllib.request
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Final

BASE: Final = "https://datasets.ldbcouncil.org/graphalytics"
MANIFEST: Final = Path(__file__).resolve().parents[2] / "datasets.toml"


class ChecksumError(Exception):
    """An archive is not the one the manifest pins."""


@dataclass(frozen=True, slots=True)
class Entry:
    """One archive of the manifest: its size and the digest it is pinned by."""

    name: str
    bytes: int
    md5: str | None = None
    sha256: str | None = None


class Fetcher:
    """Downloads each wanted dataset once, refuses an archive that is not the pinned one, extracts it."""

    def __init__(self, root: Path, manifest: Path = MANIFEST) -> None:
        self._root = root
        self._entries = {e["name"]: Entry(**e) for e in tomllib.loads(manifest.read_text())["dataset"]}

    @staticmethod
    def verify(archive: Path, entry: Entry) -> None:
        """Raise `ChecksumError` unless the archive has the pinned size and digest."""
        data = archive.read_bytes()
        digests = {"md5": hashlib.md5(data).hexdigest(), "sha256": hashlib.sha256(data).hexdigest()}
        wrong = [
            f"{k} {digests[k]} is not {v}" for k in ("md5", "sha256") if (v := getattr(entry, k)) and digests[k] != v
        ]
        size = [f"{len(data)} bytes is not {entry.bytes}"] * (len(data) != entry.bytes)
        problems = wrong + size
        if problems:
            raise ChecksumError(f"{entry.name}: " + "; ".join(problems))

    def _run_fetch(self, entry: Entry) -> Path:
        archive = self._root / "_archives" / f"{entry.name}.tar.zst"
        archive.parent.mkdir(parents=True, exist_ok=True)
        part = archive.with_suffix(".part")
        if not archive.exists():
            urllib.request.urlretrieve(f"{BASE}/{entry.name}.tar.zst", part)
            part.rename(archive)
        self.verify(archive, entry)
        return archive

    def _run_extract(self, entry: Entry, archive: Path) -> Path:
        target = self._root / entry.name
        target.mkdir(parents=True, exist_ok=True)
        (target / f"{entry.name}.properties").exists() or subprocess.run(
            ["tar", "--zstd", "-xf", str(archive), "-C", str(target)], check=True
        )
        return target

    ############################################################

    ##### PUBLIC #####

    def run(self, names: Sequence[str] = ()) -> list[Path]:
        """The directories of the named datasets (all of the manifest when none), fetched and verified."""
        wanted = [self._entries[n] for n in names] if names else list(self._entries.values())
        return [self._run_extract(e, self._run_fetch(e)) for e in wanted]


def main() -> None:
    """`python -m ebench.fetch <root> [name …]`: print each dataset directory."""
    root, *names = sys.argv[1:]
    print(*Fetcher(Path(root)).run(names), sep="\n")


if __name__ == "__main__":
    main()
