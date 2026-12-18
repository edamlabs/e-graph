"""Node scope, a job, cascade up: `size` is 1 plus the sizes of the node's direct children, so the top of a slice ends up
with the number of nodes in it. Sleeps argv[1] seconds on every call (none by default)."""

import sys
import time

from probe import manifest, serve


def run(scope, inputs):
    time.sleep(float(sys.argv[1]) if len(sys.argv) > 1 else 0.0)
    return [
        {
            "target": item["node"]["id"],
            "key": "size",
            "value": 1 + sum(values["size"] for values in item.get("below", {}).values()),
        }
        for item in inputs
    ]


serve(manifest("probe.tally", "node", cascade="up", mode="job"), run)
