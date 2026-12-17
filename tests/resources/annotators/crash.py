"""Node scope: dies on its first run, after answering its manifest. A probe of what a crash does to a scan."""

import os

from probe import manifest, serve


def run(scope, inputs):
    os._exit(3)


serve(manifest("probe.crash", "node"), run)
