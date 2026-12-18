"""The harness: arms run interleaved over each cell (dataset x algorithm), outputs validated, report written.

Pre-registered (test-gen-benchmark rule 1), for every cell: H0 the baseline arm and a peer take the same time; the
primary metric is the median `algorithm_ms` over paired rounds; the practical threshold is 5 %. Load, project and RSS
are recorded and never decide. Warm-up rounds are discarded; the rounds that follow are three (the pilot), then as many
as the pilot's noise asks for (`stats_rounds`). One round runs each arm once, the start rotating round by round.
"""

import argparse
import json
import os
import platform
import subprocess
from collections.abc import Mapping, Sequence
from dataclasses import asdict
from datetime import UTC, datetime
from pathlib import Path
from typing import Final

import numpy as np

from ebench.arms import Arm, Run, arms_load
from ebench.contract import RULES, THREADS, Algorithm, Output, Result, Rule
from ebench.dataset import Dataset
from ebench.model import ArmReport, CellReport, Meta, Report, Stat
from ebench.ops.stats import MIN_ROUNDS, Ratio, stats_interval, stats_ratio, stats_rounds
from ebench.ops.validate import Verdict, validate_compare, validate_modularity, validate_score
from ebench.report import render

HOME: Final = Path(__file__).resolve().parents[4]
DATA: Final = HOME / ".ergon" / "scratch" / "query" / "datasets"
REPORTS: Final = HOME / ".ergon" / "reports" / "bench"
BASELINE: Final = "egraph"
FIRST: Final = "r0"


def _live(run: Run) -> bool:
    return run.result is not None and not run.result.unsupported


def _results(runs: Sequence[Run]) -> list[Result]:
    """The results of the runs that measured something."""
    return [r.result for r in runs if r.result is not None and not r.result.unsupported]


def _stat(samples: Sequence[float]) -> Stat:
    return Stat(stats_interval(np.array(samples)), list(samples))


class Harness:
    """Runs the cells asked for and writes the report under one timestamped directory."""

    def __init__(
        self, arms: Mapping[str, Arm], data: Path, out: Path, threads: int, rounds: int | None, warmup: int
    ) -> None:
        self._arms, self._data, self._out = arms, data, out
        self._threads, self._rounds, self._warmup = threads, rounds, warmup

    def _run_dir(self, dataset: Dataset, algorithm: Algorithm, arm: str, label: str) -> Path:
        return self._out / "runs" / dataset.name / algorithm.value / arm / label

    def _run_round(
        self, names: Sequence[str], dataset: Dataset, algorithm: Algorithm, label: str, shift: int
    ) -> dict[str, Run]:
        turn = shift % len(names)
        return {
            n: self._arms[n].run(
                HOME, dataset.root, algorithm, self._run_dir(dataset, algorithm, n, label), self._threads
            )
            for n in [*names[turn:], *names[:turn]]
        }

    def _run_modularity(self, dataset: Dataset, outputs: Mapping[str, Output]) -> dict[str, Verdict]:
        edges, _ = dataset.edges()
        scores = {
            name: validate_modularity(
                np.searchsorted(out.ids, edges), np.unique(out.values, return_inverse=True)[1].astype(np.int64)
            )
            for name, out in outputs.items()
        }
        return validate_score(scores)

    def _run_verify(
        self, dataset: Dataset, algorithm: Algorithm, live: Sequence[str], base: str
    ) -> dict[str, tuple[Verdict | None, Verdict | None]]:
        """Per arm, `(vs the Graphalytics reference, vs the baseline's output)` from the first measured round."""
        read = {n: Output.read(self._run_dir(dataset, algorithm, n, FIRST) / "output.tsv").sorted() for n in live}
        rule = RULES[algorithm]
        if rule is Rule.MODULARITY:
            return {n: (None, v) for n, v in self._run_modularity(dataset, read).items()}
        reference = dataset.reference(algorithm)
        return {
            n: (
                None if reference is None else validate_compare(rule, read[n], reference),
                None if n == base else validate_compare(rule, read[n], read[base]),
            )
            for n in live
        }

    def _run_prune(self, dataset: Dataset, algorithm: Algorithm, names: Sequence[str]) -> None:
        """Outputs are kept for the first measured round only: the rest would fill the disk with the same numbers."""
        for n in names:
            for out in (self._out / "runs" / dataset.name / algorithm.value / n).glob("*/output.tsv"):
                out.parent.name == FIRST or out.unlink()

    def _arm_report(
        self, runs: Sequence[Run], base: Sequence[Run] | None, verdicts: tuple[Verdict | None, Verdict | None]
    ) -> ArmReport:
        results = _results(runs)
        times = [r.algorithm_ms for r in results]
        paired = None if base is None else self._ratio([r.algorithm_ms for r in _results(base)], times)
        return ArmReport(
            engine=results[0].engine,
            version=results[0].version,
            threads=results[0].threads,
            notes=results[0].notes,
            n=len(results),
            errors=[r.error for r in runs if r.error],
            algorithm_ms=_stat(times),
            load_ms=_stat([r.load_ms for r in results]),
            project_ms=_stat([r.project_ms for r in results]),
            rss_kb=_stat([np.nan if r.rss_kb is None else float(r.rss_kb) for r in results]),
            vs_baseline=paired,
            reference=verdicts[0],
            peer=verdicts[1],
        )

    @staticmethod
    def _pilot(series: Sequence[Sequence[Run]]) -> int:
        """Rounds the noisiest arm of the pilot asks for: its coefficient of variation through `stats_rounds`."""
        times = [np.array([r.algorithm_ms for r in _results(runs)]) for runs in series]
        spread = [t.std(ddof=1) / max(t.mean(), 1e-9) for t in times if len(t) > 1]
        return stats_rounds(float(max(spread, default=0.0)))

    @staticmethod
    def _ratio(base: Sequence[float], other: Sequence[float]) -> Ratio:
        n = min(len(base), len(other))
        return stats_ratio(np.maximum(base[:n], 1e-6), np.maximum(other[:n], 1e-6))

    def _run_cell(self, dataset: Dataset, algorithm: Algorithm) -> CellReport:
        names = list(self._arms)
        runs: dict[str, list[Run]] = {n: [] for n in names}
        warm = [self._run_round(names, dataset, algorithm, f"w{k}", k) for k in range(max(self._warmup, 1))]
        probe = warm[-1]
        live = [n for n in names if _live(probe[n])]
        rounds, done = MIN_ROUNDS, 0
        while done < rounds and live:
            step = self._run_round(live, dataset, algorithm, f"r{done}", done)
            for n, run in step.items():
                runs[n].append(run)
            done += 1
            rounds = self._rounds or (self._pilot([runs[n] for n in live]) if done == MIN_ROUNDS else rounds)
        lost = {n: runs[n][-1].error or "" for n in live if not any(_live(r) for r in runs[n])}
        live = [n for n in live if n not in lost]
        base = BASELINE if BASELINE in live else (live[0] if live else "")
        verdicts = self._run_verify(dataset, algorithm, live, base) if live else {}
        self._run_prune(dataset, algorithm, names)
        return CellReport(
            dataset=dataset.name,
            algorithm=algorithm.value,
            rule=RULES[algorithm].value,
            rounds=done,
            baseline=base,
            unsupported={n: r.notes for n in names if (r := probe[n].result) is not None and r.unsupported},
            failed={n: probe[n].error or "" for n in names if probe[n].result is None} | lost,
            arms={n: self._arm_report(runs[n], None if n == base else runs[base], verdicts[n]) for n in live},
        )

    ############################################################

    ##### PUBLIC #####

    def run(self, datasets: Sequence[str], algorithms: Sequence[Algorithm]) -> Report:
        """Every cell, then `report.json` and `report.md` in the output directory."""
        git = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"], cwd=HOME, capture_output=True, text=True, check=False
        )
        report = Report(
            Meta(
                date=datetime.now(UTC).isoformat(timespec="seconds"),
                commit=git.stdout.strip(),
                machine=f"{platform.processor() or platform.machine()}, {os.cpu_count()} cpus, {platform.platform()}",
                python=platform.python_version(),
                threads=self._threads,
                warmup=max(self._warmup, 1),
                arms=list(self._arms),
            ),
            [self._run_cell(Dataset.open(self._data / d), a) for d in datasets for a in algorithms],
        )
        (self._out / "report.json").write_text(json.dumps(asdict(report), indent=1))
        (self._out / "report.md").write_text(render(report))
        return report


def main() -> None:
    """`python -m ebench.harness`: the command line behind `make bench`."""
    parser = argparse.ArgumentParser()
    parser.add_argument("--arms", default="")
    parser.add_argument("--datasets", required=True)
    parser.add_argument("--algorithms", default="")
    parser.add_argument("--threads", type=int, default=THREADS)
    parser.add_argument("--rounds", type=int)
    parser.add_argument("--warmup", type=int, default=1)
    parser.add_argument("--data", type=Path, default=Path(os.environ.get("BENCH_DATA", DATA)))
    args = parser.parse_args()
    arms = arms_load()
    picked = {n: arms[n] for n in (args.arms.split(",") if args.arms else arms)}
    algorithms = [Algorithm(a) for a in (args.algorithms.split(",") if args.algorithms else Algorithm)]
    out = REPORTS / datetime.now(UTC).strftime("%Y%m%dT%H%M%SZ")
    out.mkdir(parents=True)
    Harness(picked, args.data, out, args.threads, args.rounds, args.warmup).run(args.datasets.split(","), algorithms)
    print(out / "report.md")


if __name__ == "__main__":
    main()
