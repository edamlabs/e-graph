import asyncio
import json
import subprocess
import sys
from collections.abc import AsyncIterator, Awaitable, Callable
from pathlib import Path

import pytest

REPO = Path(__file__).parents[4]
RESOURCES = Path(__file__).parents[1] / "resources"


@pytest.fixture(scope="session")
def egraph() -> Path:
    """The release CLI, built (a no-op when current) once per session."""
    subprocess.run(["cargo", "build", "--release", "-q", "-p", "egraph-cli"], cwd=REPO, check=True)
    return REPO / "target" / "release" / "egraph"


@pytest.fixture
def annotators(tmp_path: Path) -> Callable[..., Path]:
    """Writes an `annotators.toml` of SDK scripts under the interpreter that has the SDK: `(script, *args)` each."""

    def write(*entries: tuple[str, ...]) -> Path:
        body = "\n".join(
            f"[[annotator]]\ncommand = {json.dumps([sys.executable, str(RESOURCES / script), *args])}\n"
            for script, *args in entries
        )
        path = tmp_path / "annotators.toml"
        path.write_text(body)
        return path

    return write


@pytest.fixture
def scan(egraph: Path, tmp_path: Path) -> Callable[..., Path]:
    """`egraph scan` over a small real tree (the core crate's sources, rust); the output directory it wrote."""

    def run(out: str, config: Path | None = None, *extra: str) -> Path:
        target = tmp_path / out
        plug = [] if config is None else ["--annotators", str(config)]
        subprocess.run(
            [
                str(egraph),
                "scan",
                str(REPO / "crates/core/src"),
                "--language",
                "rs",
                "--out",
                str(target),
                *plug,
                *extra,
            ],
            check=True,
            capture_output=True,
        )
        return target

    return run


@pytest.fixture
async def serving(egraph: Path) -> AsyncIterator[Callable[..., Awaitable[str]]]:
    """Starts `egraph serve --port 0` over a scan's output, with any extra flags; killed by its handle at teardown."""
    started: list[asyncio.subprocess.Process] = []

    async def open_door(out: Path, *extra: str) -> str:
        process = await asyncio.create_subprocess_exec(
            str(egraph),
            "serve",
            "--graph",
            str(out / "graph.json"),
            "--view",
            str(out / "view.json"),
            "--port",
            "0",
            *extra,
            stdout=subprocess.PIPE,
        )
        started.append(process)
        assert process.stdout is not None
        line = (await asyncio.wait_for(process.stdout.readline(), timeout=30)).decode().strip()
        return line.removeprefix("listening ")

    yield open_door
    for process in started:
        process.kill()
        await process.wait()
