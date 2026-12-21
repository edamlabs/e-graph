"""Graph4Code's quads: kept whole as N-Quads for the SPARQL arm, and projected to a Graphalytics dataset."""

import bz2
import re
import subprocess
import tarfile
from collections import deque
from collections.abc import Iterator
from functools import partial
from itertools import chain
from pathlib import Path
from typing import IO, Final

from ebench.ingest.bank import BANK
from ebench.ingest.layout import Layout

G4C = BANK["graph4code"]
TERM: Final = re.compile(r'<[^<>\s]*>|_:[^\s]+|"(?:[^"\\]|\\.)*"(?:\^\^<[^<>\s]*>|@[A-Za-z0-9-]+)?')
QUOTED: Final = "<<"


class GraphIngest:
    """Resources are vertices, triples whose object is a resource are edges typed by their predicate.

    `local` IRIs and blank nodes are numbered per program, so two programs never share a node; an `rdf:type`
    triple labels its subject, a quoted triple (`<< s p o >>`) is annotation and stays only in the quads. Some programs
    are cut short in the archive itself (checksum-true): their complete lines are kept, their names go to
    `<name>.truncated`.
    """

    def __init__(self, raw: Path, out: Path) -> None:
        self._raw, self._out = raw, out
        self._truncated: list[str] = []

    def _run_chunks(self) -> Iterator[bytes]:
        """Each program's quads, then the modules'; both as the files hold them."""
        with tarfile.open(self._raw / G4C["sample"], "r|") as tar:
            yield from (self._run_inflate(m.name, self._run_read(tar, m)) for m in tar if m.isfile())
        yield (self._raw / G4C["modules"]).read_bytes()

    def _run_inflate(self, name: str, raw: bytes) -> bytes:
        """A program's quads; a member cut short upstream gives the complete lines before the cut, and is named."""
        try:
            return bz2.decompress(raw)
        except ValueError:
            self._truncated.append(name)
            prefix = bz2.BZ2Decompressor().decompress(raw)
            return prefix[: prefix.rfind(b"\n") + 1]

    @staticmethod
    def _run_read(tar: tarfile.TarFile, member: tarfile.TarInfo) -> bytes:
        stream = tar.extractfile(member)
        if stream is None:
            raise tarfile.ReadError(f"{member.name} is not a regular file")
        return stream.read()

    @staticmethod
    def _run_key(term: str, graph: str | None) -> str:
        """A resource's key: its IRI, qualified by the program when the IRI is local to one."""
        scoped = graph is not None and (term.startswith(f"<{G4C['local']}") or term.startswith("_:"))
        return f"{graph}{term}" if scoped else term

    @staticmethod
    def _run_name(term: str) -> str:
        return re.split(r"[/#]", term.strip("<>"))[-1]

    def _run_chunk(self, layout: Layout, sink: IO[bytes], chunk: bytes) -> None:
        sink.write(chunk if chunk.endswith(b"\n") else chunk + b"\n")
        rows = (TERM.findall(line) for line in chunk.decode("utf-8").splitlines() if not line.startswith(QUOTED))
        triples = [(t[:3], t[3] if len(t) > 3 else None) for t in rows if len(t) >= 3]
        key = self._run_key
        typed = {key(s, g): self._run_name(o) for (s, p, o), g in triples if p == f"<{G4C['type']}>"}
        links = [
            ((key(s, g), key(o, g)), p) for (s, p, o), g in triples if p != f"<{G4C['type']}>" and not o.startswith('"')
        ]
        resources = dict.fromkeys(
            chain((key(s, g) for (s, _, _), g in triples), chain.from_iterable(k for k, _ in links))
        )
        layout.vertices((k, typed.get(k, G4C["label"])) for k in resources)
        layout.edges((a, b, p.strip("<>")) for (a, b), p in links)

    ############################################################

    ##### PUBLIC #####

    def run(self) -> Path:
        """Write the dataset and its sidecars into the output directory, which names it; returns that directory."""
        self._out.mkdir(parents=True, exist_ok=True)
        quads = self._out / f"{self._out.name}.nq.zst"
        with (
            Layout(self._out) as layout,
            subprocess.Popen(["zstd", "-q", "-T0", "-f", "-o", str(quads)], stdin=subprocess.PIPE) as zstd,
        ):
            sink = zstd.stdin
            if sink is None:
                raise BrokenPipeError("zstd has no standard input")
            deque(map(partial(self._run_chunk, layout, sink), self._run_chunks()), maxlen=0)
        if zstd.returncode:
            raise subprocess.CalledProcessError(zstd.returncode, zstd.args)
        (self._out / f"{self._out.name}.truncated").write_text("".join(f"{name}\n" for name in self._truncated))
        return self._out
