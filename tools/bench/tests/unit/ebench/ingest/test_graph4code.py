import bz2
import subprocess
import tarfile
from collections import Counter
from collections.abc import Callable
from pathlib import Path

import pytest

from ebench.dataset import Dataset
from ebench.ingest.graph4code import GraphIngest


@pytest.fixture
def graph4code_raw(resources: Path, tmp_path: Path) -> Path:
    """The sample tar of programs (one `.nq.bz2` each) and the modules file, as the archive ships them."""
    raw = tmp_path / "raw" / "graph4code"
    raw.mkdir(parents=True)
    source = resources / "graph4code"
    with tarfile.open(raw / "graph4code-eth150.tar", "w") as tar:
        for program in sorted(source.glob("program-*.nq")):
            member = tmp_path / f"{program.name}.bz2"
            member.write_bytes(bz2.compress(program.read_bytes()))
            tar.add(member, arcname=f"eth150_nq/{member.name}")
    (raw / "graph4code-modules.nq").write_bytes((source / "modules.nq").read_bytes())
    return raw


async def test_graph_run_projects_resources_typed_by_rdf_type_and_scoped_to_their_program(
    graph4code_raw: Path, tmp_path: Path, sidecar: Callable[[Path, str], list[str]]
) -> None:
    out = GraphIngest(graph4code_raw, tmp_path / "graph4code").run()
    dataset = Dataset.open(out)
    labels = Counter(line.split("\t")[1] for line in sidecar(out, "vlabel"))
    assert (len(dataset.vertices()), len(dataset.edges()[0])) == (7, 4)
    assert labels == {"Imported": 4, "Resource": 3}
    assert Counter(sidecar(out, "etype")) == {
        "http://semanticscience.org/resource/SIO_000250": 2,
        "http://schema.org/softwareRequirements": 2,
    }


async def test_graph_run_keeps_every_quad_as_it_is_for_the_sparql_arm(graph4code_raw: Path, tmp_path: Path) -> None:
    out = GraphIngest(graph4code_raw, tmp_path / "graph4code").run()
    quads = subprocess.run(["zstd", "-dc", str(out / "graph4code.nq.zst")], check=True, capture_output=True, text=True)
    assert len(quads.stdout.splitlines()) == 12
    assert any(line.startswith("<< ") for line in quads.stdout.splitlines())


@pytest.fixture
def truncated_raw(tmp_path: Path) -> Path:
    """A sample whose only program is cut in half, as 579 of the real 132 158 are."""
    raw = tmp_path / "raw" / "graph4code"
    raw.mkdir(parents=True)
    quads = "".join(f"<http://x/{i}> <http://x/next> <http://x/{i + 1}> <http://g/{i % 7}> .\n" for i in range(40000))
    whole = bz2.compress(quads.encode(), compresslevel=1)
    cut = tmp_path / "program.nq.bz2"
    cut.write_bytes(whole[: len(whole) // 2])
    with tarfile.open(raw / "graph4code-eth150.tar", "w") as tar:
        tar.add(cut, arcname="eth150_nq/program.nq.bz2")
    (raw / "graph4code-modules.nq").write_text("<http://m/a> <http://m/uses> <http://m/b> <http://g/m> .\n")
    return raw


async def test_graph_run_keeps_the_whole_quads_of_a_truncated_program_and_names_it(
    truncated_raw: Path, tmp_path: Path
) -> None:
    out = GraphIngest(truncated_raw, tmp_path / "graph4code").run()
    quads = subprocess.run(["zstd", "-dc", str(out / "graph4code.nq.zst")], check=True, capture_output=True, text=True)
    lines = quads.stdout.splitlines()
    assert 0 < len(lines) < 40000
    assert all(line.endswith(" .") for line in lines)
    assert (out / "graph4code.truncated").read_text().splitlines() == ["eth150_nq/program.nq.bz2"]
