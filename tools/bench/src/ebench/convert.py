"""`graph.json` of `egraph scan` to a Graphalytics dataset: a repository's dependency edges, directed."""

import argparse
import json
from collections import Counter
from collections.abc import Sequence
from pathlib import Path


class Convert:
    """The vertices are the nodes of the labels the chosen edges join; an unlinked one stays, isolated."""

    def __init__(self, graph: Path, out: Path, labels: Sequence[str] = ()) -> None:
        self._graph, self._out, self._labels = graph, out, tuple(labels)

    def _run_relations(self) -> tuple[str, ...]:
        """The edge labels asked for, else the relations of the `view.json` beside the graph, else every label."""
        view = self._graph.with_name("view.json")
        beside = tuple(json.loads(view.read_text()).get("strategy", {}).get("relations", ())) if view.exists() else ()
        return self._labels or beside

    ############################################################

    ##### PUBLIC #####

    def run(self) -> Path:
        """Write `<out>/<name>.{v,e,properties,ids}`; the name is the directory's. Returns the directory."""
        document = json.loads(self._graph.read_text())
        kind = {n["id"]: n["label"] for n in document["nodes"]}
        wanted = self._run_relations()
        edges = [e for e in document["edges"] if not wanted or e["label"] in wanted]
        joined = {kind[end] for e in edges for end in (e["from"], e["to"])}
        nodes = [n["id"] for n in document["nodes"] if n["label"] in joined]
        number = {node: i for i, node in enumerate(nodes, start=1)}
        pairs = sorted({(number[e["from"]], number[e["to"]]) for e in edges})
        busiest = min(Counter(a for a, _ in pairs).items(), key=lambda kv: (-kv[1], kv[0]), default=(1, 0))[0]
        name = self._out.name
        self._out.mkdir(parents=True, exist_ok=True)
        (self._out / f"{name}.v").write_text("".join(f"{i}\n" for i in range(1, len(nodes) + 1)))
        (self._out / f"{name}.e").write_text("".join(f"{a} {b}\n" for a, b in pairs))
        (self._out / f"{name}.ids").write_text("".join(f"{i}\t{node}\n" for node, i in number.items()))
        (self._out / f"{name}.properties").write_text(
            f"graph.{name}.vertex-file = {name}.v\n"
            f"graph.{name}.edge-file = {name}.e\n"
            f"graph.{name}.meta.vertices = {len(nodes)}\n"
            f"graph.{name}.meta.edges = {len(pairs)}\n"
            f"graph.{name}.directed = true\n"
            f"graph.{name}.algorithms = bfs, scc, wcc, layers\n"
            f"graph.{name}.bfs.source-vertex = {busiest}\n"
        )
        return self._out


def main() -> None:
    """`python -m ebench.convert <graph.json> <dataset-dir> [--labels imports,calls]`."""
    parser = argparse.ArgumentParser()
    parser.add_argument("graph", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--labels", default="")
    args = parser.parse_args()
    print(Convert(args.graph, args.out, [x for x in args.labels.split(",") if x]).run())


if __name__ == "__main__":
    main()
