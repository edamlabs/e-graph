#!/usr/bin/env bash
# The two server engines of the Cypher family as containers, ports in the 45xxx family only.
# Each container's id is kept in target/drivers/<name>.id and `down.sh` kills by that id, never by name pattern.
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
state="$root/target/drivers"
plugins="$state/plugins"
mkdir -p "$plugins"

NEO4J_IMAGE="neo4j:2026.11.0-community"
GDS_VERSION="2026.11.0"
MEMGRAPH_IMAGE="memgraph/memgraph-mage:3.15.0"
NEO4J_PASSWORD="egraphbench1"

NEO4J_NAME="egraph-bench-neo4j"
NEO4J_BOLT=45790
NEO4J_HTTP=45791
MEMGRAPH_NAME="egraph-bench-memgraph"
MEMGRAPH_BOLT=45792

gds_jar="$plugins/neo4j-graph-data-science-$GDS_VERSION.jar"
if [ ! -f "$gds_jar" ]; then
    zip="$state/gds-$GDS_VERSION.zip"
    curl -fsSL -o "$zip" "https://graphdatascience.ninja/neo4j-graph-data-science-$GDS_VERSION.zip"
    unzip -o -j -q "$zip" '*.jar' -d "$plugins"
    rm -f "$zip"
fi

start() {
    local name="$1"
    shift
    if [ -f "$state/$name.id" ] && docker inspect "$(cat "$state/$name.id")" >/dev/null 2>&1; then
        echo "$name already up ($(cat "$state/$name.id" | cut -c1-12))"
        return
    fi
    docker run -d --name "$name" "$@" >"$state/$name.id"
    echo "$name up ($(cut -c1-12 "$state/$name.id"))"
}

start "$NEO4J_NAME" \
    -p "127.0.0.1:$NEO4J_BOLT:7687" -p "127.0.0.1:$NEO4J_HTTP:7474" \
    -v "$plugins:/plugins" \
    -e "NEO4J_AUTH=neo4j/$NEO4J_PASSWORD" \
    -e "NEO4J_dbms_security_procedures_unrestricted=gds.*" \
    -e "NEO4J_dbms_security_procedures_allowlist=gds.*" \
    -e "NEO4J_server_memory_heap_initial__size=2G" \
    -e "NEO4J_server_memory_heap_max__size=4G" \
    -e "NEO4J_server_memory_pagecache_size=2G" \
    "$NEO4J_IMAGE"

start "$MEMGRAPH_NAME" \
    -p "127.0.0.1:$MEMGRAPH_BOLT:7687" \
    "$MEMGRAPH_IMAGE" --also-log-to-stderr --telemetry-enabled=false
