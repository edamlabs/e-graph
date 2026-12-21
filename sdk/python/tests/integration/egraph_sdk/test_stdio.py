import json
import sys
from collections.abc import Callable
from pathlib import Path

REPO = Path(__file__).parents[5]
RAW_PROBE = REPO / "tests" / "resources" / "annotators" / "chars.py"


def graph_of(out: Path) -> dict:
    return json.loads((out / "graph.json").read_text())


def chars_of(graph: dict, namespace: str) -> dict[str, int]:
    return {id_: layers[namespace]["chars"] for id_, layers in graph["annotations"]["nodes"].items()}


async def test_scan_sdk_annotator_writes_the_raw_twins_graph_byte_for_byte(
    scan: Callable[..., Path], annotators: Callable[..., Path]
) -> None:
    sdk = scan("sdk", annotators(("sdk_chars.py",)))
    raw = scan("raw", annotators(("raw_chars.py",)))
    assert (sdk / "graph.json").read_bytes() == (raw / "graph.json").read_bytes()
    graph = graph_of(sdk)
    assert graph["annotations"]["nodes"], "the annotator must have written something"
    assert "annotationErrors" not in graph


async def test_scan_sdk_annotator_says_what_the_original_probe_says(
    scan: Callable[..., Path], annotators: Callable[..., Path], tmp_path: Path
) -> None:
    probe = tmp_path / "probe.toml"
    probe.write_text(f"[[annotator]]\ncommand = {json.dumps([sys.executable, str(RAW_PROBE)])}\n")
    original = chars_of(graph_of(scan("original", probe)), "probe.chars")
    sdk = chars_of(graph_of(scan("sdk", annotators(("sdk_chars.py",)))), "acme.chars")
    assert sdk == original


async def test_scan_sdk_annotator_may_print_without_breaking_the_protocol(
    scan: Callable[..., Path], annotators: Callable[..., Path]
) -> None:
    graph = graph_of(scan("noisy", annotators(("sdk_variants.py", "noisy"))))
    assert graph["annotations"]["nodes"]
    assert "annotationErrors" not in graph


async def test_scan_sdk_annotator_that_raises_is_a_record_and_the_scan_completes(
    scan: Callable[..., Path], annotators: Callable[..., Path]
) -> None:
    graph = graph_of(scan("failing", annotators(("sdk_variants.py", "failing"))))
    [error, *_] = graph["annotationErrors"]
    assert (error["namespace"], error["kind"]) == ("acme.failing", "error")
    assert error["message"].startswith("ValueError: cannot read ")
    assert not graph.get("annotations", {}).get("nodes")


async def test_scan_sdk_annotator_asking_for_content_reads_each_node_text(
    scan: Callable[..., Path], annotators: Callable[..., Path]
) -> None:
    graph = graph_of(scan("reader", annotators(("sdk_variants.py", "reader"))))
    sizes = {id_: layers["acme.reader"]["size"] for id_, layers in graph["annotations"]["nodes"].items()}
    spans = {
        node["id"]: node["source"]["range"]["end"] - node["source"]["range"]["start"]
        if "range" in node.get("source", {})
        else (REPO / "crates/kernel/src" / node["source"]["uri"]).stat().st_size
        for node in graph["nodes"]
        if "uri" in node.get("source", {})
    }
    assert sizes == spans
    assert "annotationErrors" not in graph


async def test_scan_sdk_cascade_annotator_says_each_nodes_subtree_size(
    scan: Callable[..., Path], annotators: Callable[..., Path]
) -> None:
    graph = graph_of(scan("cascade", annotators(("sdk_variants.py", "cascade"))))
    children: dict[str, list[str]] = {}
    for node in graph["nodes"]:
        children.setdefault(node.get("parent", ""), []).append(node["id"])

    def weight(id_: str) -> int:
        return 1 + sum(weight(child) for child in children.get(id_, []))

    sizes = {id_: layers["acme.cascade"]["size"] for id_, layers in graph["annotations"]["nodes"].items()}
    assert sizes == {node["id"]: weight(node["id"]) for node in graph["nodes"]}
    assert max(sizes.values()) > 2, "the scan must have a real hierarchy"
    assert "annotationErrors" not in graph
