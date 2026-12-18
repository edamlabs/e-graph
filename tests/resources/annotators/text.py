"""Node scope, a job, asks for content: puts the length of the text each node stands for, when it was handed one."""

from probe import manifest, serve


def run(scope, inputs):
    return [
        {"target": item["node"]["id"], "key": "bytes", "value": len(item["content"].encode())}
        for item in inputs
        if "content" in item
    ]


serve(manifest("probe.text", "node", content="node", mode="job", namespace={"rollup": {"bytes": "sum"}}), run)
