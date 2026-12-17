"""The raw probe `tests/resources/annotators/chars.py` over the bare protocol, without its `batch` key, which no
per-input annotator can know. The manifest is written out by hand: the SDK must derive the same one."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parents[4] / "tests" / "resources" / "annotators"))

from probe import manifest, serve  # ty: ignore[import-not-found]


def run(scope, inputs):
    return [{"target": item["node"]["id"], "key": "chars", "value": len(item["node"]["name"])} for item in inputs]


serve(
    manifest(
        "acme.chars",
        "node",
        namespace={
            "provenance": "probe:acme.chars@1",
            "rollup": {"chars": "sum"},
            "schema": {
                "title": "Chars",
                "description": "The characters in a node's name.",
                "type": "object",
                "properties": {"chars": {"type": "integer"}},
                "required": ["chars"],
            },
        },
        mode="direct",
        stage=0,
        reads=[],
        languages=[],
    ),
    run,
)
