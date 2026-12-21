#!/usr/bin/env bash
# Stop and remove the engine containers `up.sh` started, by the id it kept.
set -euo pipefail

state="$(cd "$(dirname "$0")/../../.." && pwd)/target/drivers"

for file in "$state"/egraph-bench-*.id; do
    [ -f "$file" ] || continue
    id="$(cat "$file")"
    docker rm -f -v "$id" >/dev/null 2>&1 || true
    rm -f "$file"
    echo "removed $(echo "$id" | cut -c1-12)"
done
