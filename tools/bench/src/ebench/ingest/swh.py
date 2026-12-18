"""Software Heritage's popular-3k-python parquet tables to a Graphalytics dataset of its history and hosting layer."""

from collections.abc import Iterator
from itertools import chain
from pathlib import Path

import pyarrow.parquet as pq

from ebench.ingest.bank import BANK
from ebench.ingest.layout import Layout

SWH = BANK["swh"]
BATCH = 1 << 16


class SwhIngest:
    """Origins, snapshots, releases and revisions are the vertices; a node's key is its kind and its hash."""

    def __init__(self, raw: Path, out: Path) -> None:
        self._raw, self._out = raw, out

    def _run_rows(self, table: str, columns: list[str]) -> Iterator[tuple]:
        """The rows of a parquet table, binary columns as hex, read in batches."""
        with pq.ParquetFile(self._raw / SWH[table]) as source:
            cells = (
                zip(*(c.to_pylist() for c in batch.columns), strict=True)
                for batch in source.iter_batches(batch_size=BATCH, columns=columns)
            )
            yield from (
                tuple(v.hex() if isinstance(v, bytes) else v for v in row) for row in chain.from_iterable(cells)
            )

    def _run_keys(self, kind: str, table: str, column: str) -> Iterator[tuple[str, str]]:
        return ((f"{kind}:{key}", SWH["labels"][kind]) for (key,) in self._run_rows(table, [column]))

    def _run_snapshots(self) -> dict[int, str]:
        """The hash of each snapshot by the object id the other tables use."""
        return {object_id: f"snapshot:{key}" for object_id, key in self._run_rows("snapshot", ["object_id", "id"])}

    def _run_targets(self) -> dict[int, tuple[str, str]]:
        """The hash and kind of what each branch points at, by the object id the branch table uses."""
        rows = self._run_rows("branch", ["object_id", "target", "target_type"])
        return {object_id: (f"{kind}:{target}", kind) for object_id, target, kind in rows}

    ############################################################

    ##### PUBLIC #####

    def run(self) -> Path:
        """Write the dataset and its sidecars into the output directory, which names it; returns that directory."""
        snapshots, targets = self._run_snapshots(), self._run_targets()
        kinds = SWH["edges"]
        with Layout(self._out) as layout:
            layout.vertices(self._run_keys("origin", "origin", "id"))
            layout.vertices((snapshots[o], SWH["labels"]["snapshot"]) for o in sorted(snapshots))
            layout.vertices(self._run_keys("release", "release", "id"))
            layout.vertices(self._run_keys("revision", "revision", "id"))
            visits = dict.fromkeys(self._run_rows("visits", ["origin", "snapshot_id"]))
            layout.edges((f"origin:{o}", snapshots.get(s, ""), kinds["visit"]) for o, s in visits if s is not None)
            layout.edges(
                (snapshots.get(s, ""), targets.get(b, ("", ""))[0], kinds["branch"])
                for s, b in self._run_rows("branches", ["snapshot_id", "branch_id"])
            )
            layout.edges(
                (f"release:{i}", f"revision:{t}", kinds["target"])
                for i, t in self._run_rows("release", ["id", "target"])
            )
            layout.edges(
                (f"revision:{i}", f"revision:{p}", kinds["parent"])
                for i, p in self._run_rows("history", ["id", "parent_id"])
            )
        return self._out
