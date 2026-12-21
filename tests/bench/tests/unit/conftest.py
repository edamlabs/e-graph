import gzip
import json
from collections.abc import Callable
from pathlib import Path

import pyarrow as pa
import pyarrow.parquet as pq
import pytest

RESOURCES = Path(__file__).resolve().parents[1] / "resources"


@pytest.fixture(scope="session")
def resources() -> Path:
    """The hand-made fixtures: a few lines of each real format."""
    return RESOURCES


@pytest.fixture
def sidecar() -> Callable[[Path, str], list[str]]:
    """The lines of one sidecar of a converted dataset, `<out>/<out name>.<suffix>`."""
    return lambda out, suffix: (out / f"{out.name}.{suffix}").read_text().splitlines()


@pytest.fixture
def pokec_raw(resources: Path, tmp_path: Path) -> Path:
    """The two SNAP files of soc-Pokec, gzipped as the archive ships them."""
    raw = tmp_path / "raw" / "soc-pokec"
    raw.mkdir(parents=True)
    for name in ("relationships", "profiles"):
        (raw / f"soc-pokec-{name}.gz").write_bytes(
            gzip.compress((resources / "pokec" / f"soc-pokec-{name}.txt").read_bytes())
        )
    return raw


@pytest.fixture
def swh_raw(resources: Path, tmp_path: Path) -> Path:
    """The Software Heritage parquet tables, written from the JSON rows of the fixture."""
    raw = tmp_path / "raw" / "swh-popular-3k-python"
    raw.mkdir(parents=True)
    for table, rows in json.loads((resources / "swh" / "tables.json").read_text()).items():
        columns = {
            k: [bytes.fromhex(v[4:]) if isinstance(v, str) and v.startswith("hex:") else v for v in col]
            for k, col in rows.items()
        }
        pq.write_table(pa.table(columns), raw / f"swh-{table}.parquet")
    return raw
