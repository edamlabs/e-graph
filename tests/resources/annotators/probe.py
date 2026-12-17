"""The stdio protocol, in the standard library alone: what a probe in any language does, here in a dozen lines.

`{"op":"manifest"}` -> the manifest; `{"op":"run","scope":..,"inputs":[..]}` -> `{"patches":[..]}` or `{"error":..}`.
"""

import json
import sys


def serve(manifest, run):
    """Answer one JSON line at a time until stdin closes; `run(scope, inputs)` returns the patches."""
    for line in sys.stdin:
        message = json.loads(line)
        if message["op"] == "manifest":
            answer = manifest
        else:
            try:
                answer = {"patches": run(message["scope"], message["inputs"])}
            except Exception as error:
                answer = {"error": str(error)}
        sys.stdout.write(json.dumps(answer) + "\n")
        sys.stdout.flush()


def manifest(name, scope, **rest):
    """A manifest under namespace `name`, api version 1."""
    return {
        "namespace": {"name": name, "version": "1", "provenance": f"probe:{name}@1", **rest.pop("namespace", {})},
        "scope": scope,
        "api_version": 1,
        **rest,
    }
