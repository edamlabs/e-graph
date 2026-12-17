"""Graph scope, a job: sleeps (argv[1] seconds, 2 by default), then says how many nodes the graph has."""

import sys
import time

from probe import manifest, serve


def run(scope, inputs):
    time.sleep(float(sys.argv[1]) if len(sys.argv) > 1 else 2.0)
    return [{"target": "graph", "key": "nodes", "value": len(inputs[0]["graph"]["nodes"])}]


serve(manifest("probe.slow", "graph", mode="job"), run)
