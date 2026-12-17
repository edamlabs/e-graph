"""Graph scope: never answers its first run. A probe of what a hang does to a scan."""

import time

from probe import manifest, serve


def run(scope, inputs):
    time.sleep(3600)


serve(manifest("probe.hang", "graph"), run)
