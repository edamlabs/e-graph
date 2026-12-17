"""Node scope: counts the characters of each node's name. A probe, not an analysis."""

from probe import manifest, serve


def run(scope, inputs):
    return [
        put
        for item in inputs
        for put in (
            {"target": item["node"]["id"], "key": "chars", "value": len(item["node"]["name"])},
            {"target": item["node"]["id"], "key": "batch", "value": len(inputs)},
        )
    ]


serve(manifest("probe.chars", "node", namespace={"rollup": {"chars": "sum", "batch": "max"}}), run)
