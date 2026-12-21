"""`make bench-data`: the archives of `datasets.toml` downloaded, verified and extracted under one root."""

import argparse
import hashlib
import shutil
import subprocess
import tomllib
import urllib.request
import zipfile
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path
from types import MappingProxyType
from typing import Any, Final

BASE: Final = "https://datasets.ldbcouncil.org/graphalytics"
MANIFEST: Final = Path(__file__).resolve().parents[2] / "datasets.toml"
AGENT: Final = "ebench-fetch"
CHUNK: Final = 1 << 20


class ChecksumError(Exception):
    """An archive is not the one the manifest pins."""


class Kind(StrEnum):
    """Which `make bench-data` run fetches an entry: the Graphalytics suite, or the retrieval datasets."""

    GRAPHALYTICS = "graphalytics"
    RETRIEVAL = "retrieval"


class Format(StrEnum):
    """How an archive is kept: the first three are unpacked under `_raw/<group>`, the rest are linked as they are."""

    TAR_ZST = "tar.zst"
    TAR_GZ = "tar.gz"
    ZIP = "zip"
    TAR = "tar"
    GZ = "gz"
    JSONL = "jsonl"
    NQ = "nq"
    PARQUET = "parquet"


@dataclass(frozen=True, slots=True)
class Entry:
    """One download of the manifest: its size and the digest it is pinned by, or why it is skipped."""

    name: str
    bytes: int = 0
    md5: str | None = None
    sha256: str | None = None
    url: str = ""
    kind: Kind = Kind.GRAPHALYTICS
    group: str = ""
    format: Format = Format.TAR_ZST
    convert: str | None = None
    skip: str | None = None

    @classmethod
    def read(cls, row: Mapping[str, Any]) -> "Entry":
        """The entry of a manifest row; a Graphalytics archive's address and group follow from its name."""
        name = row["name"]
        return cls(
            name=name,
            bytes=row.get("bytes", 0),
            md5=row.get("md5"),
            sha256=row.get("sha256"),
            url=row.get("url", f"{BASE}/{name}.tar.zst"),
            kind=Kind(row.get("kind", Kind.GRAPHALYTICS)),
            group=row.get("group", name),
            format=Format(row.get("format", Format.TAR_ZST)),
            convert=row.get("convert"),
            skip=row.get("skip"),
        )


class Fetcher:
    """Downloads each wanted dataset once, refuses an archive that is not the pinned one, extracts it."""

    @staticmethod
    def _extract_tar_zst(archive: Path, target: Path) -> None:
        subprocess.run(["tar", "--zstd", "-xf", str(archive), "-C", str(target)], check=True)

    @staticmethod
    def _extract_tar_gz(archive: Path, target: Path) -> None:
        subprocess.run(["tar", "-xzf", str(archive), "-C", str(target)], check=True)

    @staticmethod
    def _extract_zip(archive: Path, target: Path) -> None:
        with zipfile.ZipFile(archive) as bundle:
            bundle.extractall(target)

    EXTRACT: Final[Mapping[Format, Callable[[Path, Path], None]]] = MappingProxyType(
        {Format.TAR_ZST: _extract_tar_zst, Format.TAR_GZ: _extract_tar_gz, Format.ZIP: _extract_zip}
    )

    def __init__(self, root: Path, manifest: Path = MANIFEST) -> None:
        self._root = root
        self._entries = [Entry.read(row) for row in tomllib.loads(manifest.read_text())["dataset"]]

    @staticmethod
    def verify(archive: Path, entry: Entry) -> None:
        """Raise `ChecksumError` unless the archive has the pinned size and digest."""
        hashers = {k: hashlib.new(k) for k in ("md5", "sha256") if getattr(entry, k)}
        with archive.open("rb") as stream:
            [h.update(block) for block in iter(lambda: stream.read(CHUNK), b"") for h in hashers.values()]
        wrong = [
            f"{k} {h.hexdigest()} is not {getattr(entry, k)}"
            for k, h in hashers.items()
            if h.hexdigest() != getattr(entry, k)
        ]
        size = archive.stat().st_size
        problems = wrong + [f"{size} bytes is not {entry.bytes}"] * (size != entry.bytes)
        if problems:
            raise ChecksumError(f"{entry.name}: " + "; ".join(problems))

    def _run_fetch(self, entry: Entry) -> Path:
        archive = self._root / "_archives" / f"{entry.name}.{entry.format}"
        archive.parent.mkdir(parents=True, exist_ok=True)
        part = archive.with_suffix(".part")
        if not archive.exists():
            request = urllib.request.Request(entry.url, headers={"User-Agent": AGENT})
            with urllib.request.urlopen(request) as source, part.open("wb") as sink:
                shutil.copyfileobj(source, sink, CHUNK)
            part.rename(archive)
        self.verify(archive, entry)
        return archive

    def _run_extract(self, entry: Entry, archive: Path) -> Path:
        target = self._root / (entry.group if entry.kind is Kind.GRAPHALYTICS else f"_raw/{entry.group}")
        target.mkdir(parents=True, exist_ok=True)
        marker = target / f".{entry.name}.extracted"
        done = marker.exists() or (target / f"{entry.name}.properties").exists()
        done or self.EXTRACT.get(entry.format, self._run_link)(archive, target)
        marker.touch()
        return target

    @staticmethod
    def _run_link(archive: Path, target: Path) -> None:
        link = target / archive.name
        link.exists() or link.symlink_to(archive.resolve())

    ############################################################

    ##### PUBLIC #####

    def entries(self, kind: Kind = Kind.GRAPHALYTICS, skipped: bool = False) -> list[Entry]:
        """The entries of a kind: those to download, or with `skipped` those the manifest records as too big."""
        return [e for e in self._entries if e.kind is kind and bool(e.skip) == skipped]

    def run(self, names: Sequence[str] = (), kind: Kind = Kind.GRAPHALYTICS) -> list[Path]:
        """The directories of the named datasets (all of the kind when none), fetched and verified."""
        wanted = [e for e in self.entries(kind) if not names or e.name in names]
        unknown = set(names) - {e.name for e in wanted}
        if unknown:
            raise KeyError(f"not a {kind} dataset of the manifest: {sorted(unknown)}")
        return [self._run_extract(e, self._run_fetch(e)) for e in wanted]


def main() -> None:
    """`python -m ebench.fetch <root> [--kind retrieval] [name …]`: print each dataset directory."""
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("--kind", type=Kind, default=Kind.GRAPHALYTICS)
    parser.add_argument("names", nargs="*")
    args = parser.parse_args()
    print(*dict.fromkeys(Fetcher(args.root).run(args.names, args.kind)), sep="\n")


if __name__ == "__main__":
    main()
