import json
from pathlib import Path

from ebench.arms import Arm, arms_load
from ebench.contract import Algorithm
from ebench.harness import Harness


async def test_harness_run_writes_a_report_where_every_arm_agrees(datasets: dict[str, Path], tmp_path: Path) -> None:
    arms = arms_load()
    harness = Harness(
        {n: arms[n] for n in ("egraph", "rustworkx")}, datasets["example-directed"].parent, tmp_path, 4, 3, 1
    )
    report = harness.run(["example-directed"], [Algorithm.BFS, Algorithm.SCC, Algorithm.PAGERANK])
    cells = {c.algorithm: c for c in report.cells}
    bfs, scc, pagerank = cells["bfs"], cells["scc"], cells["pagerank"]
    assert set(bfs.arms) == {"egraph", "rustworkx"}
    assert [(v.ok if v else None) for v in (bfs.arms["rustworkx"].reference, bfs.arms["rustworkx"].peer)] == [
        True,
        True,
    ]
    assert [(v.ok if v else None) for v in (scc.arms["rustworkx"].reference, scc.arms["rustworkx"].peer)] == [
        None,
        True,
    ]
    assert bfs.arms["rustworkx"].vs_baseline is not None
    assert (set(pagerank.arms), set(pagerank.unsupported)) == ({"egraph"}, {"rustworkx"})
    assert pagerank.arms["egraph"].reference is not None
    assert pagerank.arms["egraph"].reference.ok
    assert json.loads((tmp_path / "report.json").read_text())["cells"][0]["rounds"] == 3
    assert "bfs" in (tmp_path / "report.md").read_text()


FLAKY = (
    'case "$1" in */w0) exec target/release/kernel-arm --out "$1" --dataset "$2" --algorithm "$3" --threads 4;; '
    "*) echo boom >&2; exit 1;; esac"
)


async def test_harness_run_reports_an_arm_that_fails_every_measured_round(
    datasets: dict[str, Path], tmp_path: Path
) -> None:
    arms = {
        "egraph": arms_load()["egraph"],
        "flaky": Arm("flaky", ["bash", "-c", FLAKY, "flaky", "{out}", "{dataset}", "{algorithm}"]),
    }
    harness = Harness(arms, datasets["example-directed"].parent, tmp_path, 4, 3, 1)
    [bfs] = harness.run(["example-directed"], [Algorithm.BFS]).cells
    assert (set(bfs.arms), "boom" in bfs.failed.get("flaky", "")) == ({"egraph"}, True)
