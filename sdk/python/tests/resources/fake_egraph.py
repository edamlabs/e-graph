"""Stands in for `egraph jobs …`: canned one-line JSON answers, a job that is running once and then done."""

import json
import sys
from pathlib import Path


def status(job: str, state: str) -> dict[str, object]:
    return {
        "id": job,
        "namespace": f"ns.{job}",
        "state": state,
        "progress": 1.0 if state == "done" else 0.5,
        "created_ms": 1,
    }


def main(argv: list[str]) -> int:
    command, rest = argv[2], argv[3:]
    directory = Path(rest[rest.index("--dir") + 1])
    job = rest[0] if command != "submit" else ""
    if job == "nope":
        sys.stderr.write("job: no job `nope`\n")
        return 1
    match command:
        case "submit":
            [sys.stdout.write(json.dumps(status(j, "queued")) + "\n") for j in ("a1", "b2")]
        case "status":
            seen = directory / f"{job}.seen"
            first = not seen.exists()
            seen.write_text("seen")
            sys.stdout.write(json.dumps(status(job, "running" if first else "done")) + "\n")
        case "result":
            sys.stdout.write(
                json.dumps(
                    {
                        "schema": "annotation/0.1",
                        "namespace": {
                            "name": f"ns.{job}",
                            "version": "1",
                            "provenance": "t:x@1",
                            "rollup": {"k": "sum"},
                        },
                        "graph": {"k": 1},
                        "nodes": {"n1": {"k": 2}},
                    }
                )
                + "\n"
            )
        case "cancel":
            sys.stdout.write(json.dumps(status(job, "cancelled")) + "\n")
    return 0


sys.exit(main(sys.argv))
