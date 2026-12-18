"""The report as Markdown: one table per cell, the agreement verdict beside every time."""

from ebench.model import ArmReport, CellReport, Report, Stat
from ebench.ops.stats import Ratio
from ebench.ops.validate import Verdict


def _ms(stat: Stat) -> str:
    i = stat.interval
    return f"{i.median:.3g} [{i.low:.3g}, {i.high:.3g}]"


def _verdict(verdict: Verdict | None) -> str:
    return "-" if verdict is None else ("agrees" if verdict.ok else f"DISAGREES ({verdict.detail})")


def _ratio(ratio: Ratio | None) -> str:
    return (
        "baseline"
        if ratio is None
        else f"{ratio.interval.median:.3g}x [{ratio.interval.low:.3g}, {ratio.interval.high:.3g}] {ratio.verdict}"
    )


def _row(name: str, a: ArmReport) -> str:
    return (
        f"| {name} {a.version} | {a.n} | {_ms(a.algorithm_ms)} | {_ratio(a.vs_baseline)} "
        f"| {a.load_ms.interval.median:.3g} | {a.project_ms.interval.median:.3g} "
        f"| {a.rss_kb.interval.median / 1024:.0f} | {_verdict(a.reference)} | {_verdict(a.peer)} |"
    )


def _cell(cell: CellReport) -> str:
    table = [
        "| arm | n | algorithm ms | peer vs baseline | load ms | project ms | RSS MB | vs reference | vs baseline |",
        "|---|---|---|---|---|---|---|---|---|",
        *(_row(name, a) for name, a in cell.arms.items()),
    ]
    return "\n".join(
        [
            f"## {cell.dataset} · {cell.algorithm}",
            "",
            f"Rule `{cell.rule}`, {cell.rounds} rounds, baseline `{cell.baseline or 'none'}`. Times are medians in ms "
            "with a 95 % bootstrap interval; the ratio is peer/baseline `algorithm_ms`, paired by round.",
            "",
            *(table if cell.arms else ["No arm ran this cell."]),
            "",
            *(f"- `{n}` unsupported: {why}" for n, why in cell.unsupported.items()),
            *(f"- `{n}` failed: {why}" for n, why in cell.failed.items()),
            "",
        ]
    )


def render(report: Report) -> str:
    """The Markdown of a report."""
    m = report.meta
    head = [
        "# Bench report",
        "",
        f"{m.date} · commit `{m.commit}` · {m.machine} · Python {m.python}",
        f"Threads {m.threads}, warm-up rounds {m.warmup}, arms {', '.join(m.arms)}.",
        "",
        "Hypothesis per cell: a peer takes the same `algorithm_ms` as the baseline; the practical threshold is 5 %. "
        "Load, project and RSS are recorded and never decide.",
        "",
    ]
    return "\n".join([*head, *(_cell(c) for c in report.cells)])
