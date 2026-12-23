"""The tests a change reaches: every touched crate and its dependents, their unit tests and their integration modules.

Changed files are those since the merge base with BASE (default origin/main), staged, unstaged and untracked. Prints the
commands it runs; DRY=1 prints them only.
"""

import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = os.environ.get("BASE", "origin/main")
MODULES = {
    "cli": "cli::",
    "code": "code::",
    "content": "content::",
    "engine": "engine::",
    "jobs": "jobs::",
    "sdk": "sdk::",
    "port": "drivers::port::",
    "cypher": "drivers::cypher::",
    "sparql": "drivers::sparql::",
}
INTEGRATION = Path("tests/integration/tests")
RENDERER = ("renderer/", "tests/acceptance/", "tests/resources/domains/code/convert/", "tests/resources/synth/", "docs/schemas/")


def git(*args: str) -> list[str]:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout.split()


def changed() -> set[str]:
    base = git("merge-base", BASE, "HEAD")[0]
    return {*git("diff", "--name-only", base), *git("diff", "--name-only"), *git("ls-files", "--others", "--exclude-standard")}


def metadata() -> tuple[dict[str, Path], dict[str, set[str]]]:
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT, capture_output=True, text=True, check=True
        ).stdout
    )
    members = set(meta["workspace_members"])
    names = {p["id"]: p["name"] for p in meta["packages"] if p["id"] in members}
    dirs = {names[p["id"]]: Path(p["manifest_path"]).parent.relative_to(ROOT) for p in meta["packages"] if p["id"] in members}
    users: dict[str, set[str]] = {name: set() for name in dirs}
    for node in meta["resolve"]["nodes"]:
        for dep in (d["pkg"] for d in node["deps"] if d["pkg"] in names and node["id"] in names):
            users[names[dep]].add(names[node["id"]])
    return dirs, users


def owner(path: str, dirs: dict[str, Path]) -> str | None:
    hits = [(len(d.parts), name) for name, d in dirs.items() if Path(path).is_relative_to(d)]
    return max(hits)[1] if hits else None


def closure(seed: set[str], users: dict[str, set[str]]) -> set[str]:
    reached, frontier = set(seed), list(seed)
    while frontier:
        new = users[frontier.pop()] - reached
        reached |= new
        frontier.extend(new)
    return reached


def integration_filters(paths: set[str], crates: set[str]) -> list[str]:
    own = {
        "::".join(Path(p).relative_to(INTEGRATION).with_suffix("").parts) + "::"
        for p in paths
        if Path(p).is_relative_to(INTEGRATION) and Path(p).parts[-2:] != ("tests", "main.rs")
    }
    return sorted({MODULES[c] for c in crates if c in MODULES} | own)


def commands() -> list[list[str]]:
    paths = changed()
    dirs, users = metadata()
    touched = {c for c in (owner(p, dirs) for p in paths) if c and c != "integration"}
    crates = closure(touched, users) - {"integration"}
    filters = integration_filters(paths, crates)
    whole = "Cargo.lock" in paths or "Cargo.toml" in paths or any(p.startswith(".cargo/") for p in paths)
    runs = [["cargo", "test", "--locked", "--all-features", *(f"-p{c}" for c in sorted(crates)), "--lib", "--bins"]] if crates else []
    runs += [["cargo", "test", "--locked", "-p", "arms"]] if "arms" in crates else []
    runs += [["cargo", "test", "--locked", "-p", "integration", "--", *([] if whole else filters)]] if filters or whole else []
    runs += [["npx", "vitest", "run", "-c", "renderer/vitest.config.mjs"]] if any(p.startswith(RENDERER) for p in paths) else []
    return runs


def main() -> int:
    runs = commands()
    print("\n".join(" ".join(r) for r in runs) or "nothing affected")
    return 0 if os.environ.get("DRY") else max((subprocess.run(r, cwd=ROOT).returncode for r in runs), default=0)


sys.exit(main())
