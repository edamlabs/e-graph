"""`egraph.scan` reads a tree through a domain and gives the graph and view the CLI writes."""

import json
import subprocess
from pathlib import Path
from typing import Literal

import pytest

import egraph

REPO = Path(__file__).resolve().parents[5]
ONTOLOGIES = REPO / "tests" / "resources" / "domains" / "ontology"
PNG = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"


@pytest.fixture(scope="session")
def cli() -> Path:
    """The debug CLI with the reasoner, built (a no-op when current) once per session."""
    subprocess.run(["cargo", "build", "-q", "-p", "cli", "--features", "reason"], cwd=REPO, check=True)
    return REPO / "target" / "debug" / "egraph"


@pytest.fixture
def tree(tmp_path: Path) -> Path:
    """A small tree: a source file, a hidden one, an ignored one and a binary."""
    root = tmp_path / "tree"
    (root / "src").mkdir(parents=True)
    (root / "src" / "main.rs").write_text("fn main() {}\n")
    (root / ".gitignore").write_text("*.log\n")
    (root / "build.log").write_text("noise\n")
    (root / "logo.png").write_bytes(PNG)
    return root


@pytest.mark.parametrize(
    ("options", "flags"),
    [
        ({}, []),
        ({"hidden": True, "ignores": True, "tokens": "o200k"}, ["--hidden", "--ignores", "--tokens", "o200k"]),
    ],
)
def test_scan_gives_what_the_cli_writes(cli: Path, tree: Path, tmp_path: Path, options: dict, flags: list[str]) -> None:
    out = tmp_path / "out"
    subprocess.run(
        [str(cli), "scan", str(tree), "--domain", "filesystem", *flags, "--out", str(out)],
        check=True,
        capture_output=True,
    )
    graph, view = egraph.scan(tree, **options)
    assert json.loads(graph) == json.loads((out / "graph.json").read_text())
    assert json.loads(view) == json.loads((out / "view.json").read_text())


def test_scan_takes_hidden_and_ignored_files_only_when_asked(tree: Path) -> None:
    ids = lambda text: {node["id"] for node in json.loads(text)["nodes"]}  # noqa: E731
    quiet = ids(egraph.scan(tree)[0])
    asked = ids(egraph.scan(str(tree), hidden=True, ignores=True)[0])
    assert ("file:build.log" in quiet, "file:.gitignore" in quiet) == (True, False)
    assert ("file:build.log" in asked, "file:.gitignore" in asked) == (False, True)


def test_scan_refuses_an_unknown_count_and_a_missing_tree(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="estimate, o200k"):
        egraph.scan(tmp_path, tokens="cl100k")  # ty: ignore[invalid-argument-type]
    with pytest.raises(OSError, match="missing"):
        egraph.scan(tmp_path / "missing")


@pytest.fixture
def ontologies(tmp_path: Path) -> Path:
    """A tree of ontologies from the corpus: pizza (RDF/XML), SSN importing SOSA (Turtle), Dublin Core."""
    root = tmp_path / "ontologies"
    root.mkdir()
    for name in ("pizza/pizza.owl", "w3c/sosa.ttl", "w3c/ssn.ttl", "owlapi/dublincore.rdf"):
        (root / Path(name).name).write_bytes((ONTOLOGIES / name).read_bytes())
    return root


@pytest.mark.parametrize("reading", ["containment", "layers"])
def test_scan_through_the_ontology_domain_gives_what_the_cli_writes(
    cli: Path, ontologies: Path, tmp_path: Path, reading: Literal["containment", "layers"]
) -> None:
    out = tmp_path / "out"
    subprocess.run(
        [str(cli), "scan", str(ontologies), "--domain", "ontology", "--reading", reading, "--out", str(out)],
        check=True,
        capture_output=True,
    )
    graph, view = egraph.scan(ontologies, domain="ontology", reading=reading)
    assert json.loads(graph) == json.loads((out / "graph.json").read_text())
    assert json.loads(view) == json.loads((out / "view.json").read_text())
    assert {s["kind"] for s in json.loads(graph)["signals"]} >= {"subclass-cycle"}


def test_scan_reasons_only_when_asked_and_as_the_cli_does(cli: Path, ontologies: Path, tmp_path: Path) -> None:
    out = tmp_path / "out"
    subprocess.run(
        [str(cli), "scan", str(ontologies), "--domain", "ontology", "--reason", "--out", str(out)],
        check=True,
        capture_output=True,
    )
    plain, _ = egraph.scan(ontologies, domain="ontology")
    reasoned, _ = egraph.scan(ontologies, domain="ontology", reason=True)
    assert json.loads(reasoned) == json.loads((out / "graph.json").read_text())
    empty = {s["id"] for s in json.loads(reasoned)["signals"] if s["kind"] == "unsatisfiable"}
    assert empty == {
        "unsatisfiable:http://www.co-ode.org/ontologies/pizza/pizza.owl#CheeseyVegetableTopping",
        "unsatisfiable:http://www.co-ode.org/ontologies/pizza/pizza.owl#IceCream",
    }
    assert not {s["kind"] for s in json.loads(plain)["signals"]} & {"unsatisfiable", "unreasoned"}


def test_scan_of_one_file_gives_what_the_cli_writes(cli: Path, ontologies: Path, tmp_path: Path) -> None:
    out = tmp_path / "out"
    pizza = ontologies / "pizza.owl"
    subprocess.run(
        [str(cli), "scan", str(pizza), "--domain", "ontology", "--out", str(out)],
        check=True,
        capture_output=True,
    )
    graph = json.loads(egraph.scan(pizza, domain="ontology")[0])
    assert graph == json.loads((out / "graph.json").read_text())
    assert (graph["title"], len(graph["nodes"]) > 100) == ("pizza.owl", True)


def test_scan_caches_the_reasoners_findings_and_gives_the_same_graph(ontologies: Path, tmp_path: Path) -> None:
    cache = tmp_path / "reason.json"
    first, _ = egraph.scan(ontologies, domain="ontology", reason=True, cache=cache)
    again, _ = egraph.scan(ontologies, domain="ontology", reason=True, cache=str(cache))
    assert (cache.is_file(), json.loads(again)) == (True, json.loads(first))
    assert len(json.loads(cache.read_text())["closures"]) == len(list(ontologies.iterdir()))


def test_scan_refuses_an_unknown_domain_and_reading(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="filesystem, ontology"):
        egraph.scan(tmp_path, domain="music")  # ty: ignore[invalid-argument-type]
    with pytest.raises(ValueError, match="containment, layers"):
        egraph.scan(tmp_path, domain="ontology", reading="flat")  # ty: ignore[invalid-argument-type]
