"""The arms of `arms.toml`: a name and a command template, run as a process under a timeout."""

import os
import subprocess
import tomllib
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Final

from ebench.contract import Algorithm, Result

ARMS: Final = Path(__file__).resolve().parents[2] / "arms.toml"
TIMEOUT: Final = 1800.0


@dataclass(frozen=True, slots=True)
class Run:
    """One process of an arm: its result when it wrote one, else why it did not."""

    arm: str
    result: Result | None
    error: str | None = None


@dataclass(frozen=True, slots=True)
class Arm:
    """A command template and the environment it runs in."""

    name: str
    command: Sequence[str]
    env: Mapping[str, str] = field(default_factory=dict)

    def run(
        self, home: Path, dataset: Path, algorithm: Algorithm, out: Path, threads: int, timeout: float = TIMEOUT
    ) -> Run:
        """Run the arm from `home`; a crash, a timeout or a missing result is a `Run` with an error, never a raise."""
        out.mkdir(parents=True, exist_ok=True)
        argv = [
            part.format(dataset=dataset, algorithm=algorithm.value, out=out, threads=threads) for part in self.command
        ]
        try:
            done = subprocess.run(
                argv, cwd=home, env={**os.environ, **self.env}, capture_output=True, text=True, timeout=timeout
            )
        except subprocess.TimeoutExpired:
            return Run(self.name, None, f"timeout after {timeout:.0f} s")
        written = out / "result.json"
        return (
            Run(self.name, Result.read(written))
            if done.returncode == 0 and written.exists()
            else Run(self.name, None, f"exit {done.returncode}: {done.stderr.strip()[-400:]}")
        )


def arms_load(path: Path = ARMS) -> Mapping[str, Arm]:
    """Every arm of the file by name."""
    table = tomllib.loads(path.read_text())["arm"]
    return {name: Arm(name, spec["command"], spec.get("env", {})) for name, spec in table.items()}
