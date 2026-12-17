# Contracts

Three JSON documents join the pieces. Their schemas are in `schemas/` and there is a consistent example of each in `tests/resources/contracts/` (the same small case end to end).

| Document | Schema | Direction |
| --- | --- | --- |
| Graph | `schemas/graph.schema.json` | Core input |
| View | `schemas/view.schema.json` | Core input |
| Projection | `schemas/projection.schema.json` | Core output, renderer input |

Each carries a `schema` field with name and version (`graph/0.1`, `view/0.1`, `projection/0.1`). An incompatible change bumps the number.

## 1. Graph (`graph.json`)

A labelled property graph. It knows nothing about how it will be drawn.

```json
{
  "schema": "graph/0.1",
  "domain": "code",
  "title": "Minimal example",
  "nodes": [
    { "id": "m-core", "label": "Module", "name": "core", "parent": null },
    { "id": "f-db", "label": "File", "name": "core/db.ts", "parent": "m-core",
      "metrics": { "loc": 200 },
      "source": { "uri": "core/db.ts" } },
    { "id": "fn-connect", "label": "Function", "name": "connect", "parent": "f-db",
      "metrics": { "complexity": 14, "order": 12 } }
  ],
  "edges": [
    { "from": "f-user", "to": "f-db", "label": "imports", "weight": 1 }
  ],
  "signals": [
    { "id": "s1", "kind": "complexity/function", "severity": "warning",
      "message": "Function too complex", "nodes": ["fn-connect"] }
  ]
}
```

Rules:

- `id` is unique across the whole document.
- `parent` expresses containment. It must form a forest: no cycles and a single parent per node.
- `metrics` accepts numbers only. `props` accepts any value and the core ignores it.
- `source` allows tracing back to the origin: `uri` and, where relevant, `range` and `hash`. The core copies it as is.
- In `edges`, `from → to` reads "`from` relies on `to`" when the relation is used for ordering: the importer points to the imported, the subclass to the superclass, the citer to the cited.
- `weight` is 1 when omitted; otherwise it lies in (0, 2^53].
- The metrics the view names as sizes (`unitSize`, `elementSize`) lie in [0, 2^53]; any other metric is free.
- A signal names the affected nodes in `nodes` and, if it refers to specific relations, the pairs in `edges`.

## 2. View (`view.json`)

Says how to read a graph. It is the only part that changes when the domain changes.

```json
{
  "schema": "view/0.1",
  "roles": { "Module": "container", "File": "unit", "Function": "element" },
  "strategy": { "type": "dependency-layers", "relations": ["imports"] },
  "metrics": { "unitSize": "loc", "elementSize": "complexity", "elementOrder": "order" },
  "limits": { "maxDepth": 6, "containerBudget": 400, "unitBudget": 20000 },
  "theme": { "name": "blossom" }
}
```

Rules:

- `roles` assigns each node label one of the three roles. A node whose label is absent is a validation error.
- Containment constraints by role: a container's parent is another container or nothing; a unit's parent is a container; an element's parent is a unit.
- `strategy.type` is `dependency-layers` or `containment`. The first requires `relations`: the edge labels that order.
- `strategy.emitCycleSignals` (optional, false by default): if true, the core adds one signal per cycle it finds.
- `strategy.tiebreak` (optional): the key in a container's `props` whose text breaks branch-growth ties by alphabet. Without it, or on a container lacking that prop, the container's `name` is used.
- `metrics` names which node metric gives the unit size, the element size and the order of elements within their unit. If a node lacks a metric, it is 0.
- `limits` is optional. Without limits there is no cut: everything is visible.
- `theme` is copied by the core into the projection without interpretation.

## 3. Projection (`projection.json`)

The structure already computed. Internal references are indices into the arrays of the document itself.

```json
{
  "schema": "projection/0.1",
  "domain": "code",
  "strategy": "dependency-layers",
  "containers": [
    { "id": "m-core", "name": "core", "label": "Module", "path": "core", "depth": 0,
      "containmentParent": -1, "collapsed": false,
      "treeParent": -1, "root": 1, "rank": 0, "layer": 0,
      "component": 0, "inCycle": false, "trunk": true, "branchWeight": 0,
      "reach": 2, "fanIn": 2, "fanOut": 0,
      "totals": { "containers": 0, "units": 1, "elements": 1, "size": 200, "worstSeverity": "warning" } }
  ],
  "units": [
    { "id": "f-db", "name": "core/db.ts", "label": "File", "container": 1, "size": 200, "aggregated": false }
  ],
  "elements": [
    { "id": "fn-connect", "name": "connect", "label": "Function", "unit": 1, "size": 14, "signal": 0 }
  ],
  "links": [ { "from": 2, "to": 1, "label": "imports", "weight": 1 } ],
  "threads": [ { "from": 0, "to": 2, "weight": 1 } ],
  "signals": [
    { "id": "s1", "kind": "complexity/function", "severity": "warning", "message": "…",
      "containers": [], "units": [], "elements": [0], "links": [] }
  ],
  "stats": { "ranks": 3, "hasCycles": false, "insideLinks": 0, "branchLinks": 2, "threadLinks": 1 },
  "theme": { "name": "blossom" }
}
```

Container fields:

| Field | Meaning |
| --- | --- |
| `path` | Names of its ancestors and its own, joined by `/`. |
| `depth` | Number of containers above it in the containment. |
| `containmentParent` | Index of the visible container that contains it, or -1. |
| `collapsed` | True if it has folded containers inside. |
| `treeParent` | Index of the container it hangs from in the drawn tree, or -1 if it is a root. |
| `root` | Index of the root of its tree. The trunk is its own root. |
| `rank` | Height level within its tree. The root has 0. |
| `layer` | Absolute dependency layer. In `containment` it equals `depth`. |
| `component` | Identifier of its cycle group. |
| `inCycle` | True if its group has more than one member. |
| `trunk` | True in exactly one container. |
| `branchWeight` | Weight of the aggregated relation with `treeParent`. 0 at roots. |
| `reach` | How many containers rely on it, directly or indirectly. |
| `fanIn`, `fanOut` | Distinct containers that rely on it and that it relies on. |
| `totals` | What lies below, including folded content: containers, units, elements, size and worst severity. |

Other fields:

- `units[].aggregated`: true if the unit replaces several because the budget was exceeded.
- `elements[].signal`: index of the most severe signal naming that element, or -1.
- `links`: relations between units, already lifted (an edge between elements is lifted to their units). Used for highlighting on selection.
- `threads`: aggregated relations between containers that are not branches.
- `stats.insideLinks`, `branchLinks`, `threadLinks`: how many `links` fall inside a container, on a branch or on a thread. They must add up to the total weight of `links`.

## Order within the projection

So that the output is deterministic:

- Containers: by `path` and, on a tie, by `id`.
- Units: by container index, then by `name`, then by `id`.
- Elements: by unit index, then by the `elementOrder` metric, then by `name`, then by `id`.
- `links` and `threads`: by `from`, then by `to`, then by `label`.

## The cut

The cut decides which containers are visible.

1. A container's depth is the number of containers above it.
2. With `maxDepth = N`, containers with depth less than N are visible. Whatever lies further down is folded into its nearest visible ancestor, which gets `collapsed: true` and receives all the units of the folded content.
3. If the number of visible containers exceeds `containerBudget`, the effective depth is reduced one step at a time until it fits or reaches 1.
4. If the number of units exceeds `unitBudget`, containers are walked from most to fewest units and in each one its units are replaced by a single aggregated unit, until it fits. The aggregated unit carries the summed size and no elements; the container's `totals` keep the real figures.
5. From phase 5 on, the cut also accepts explicit lists of containers to open or close, which take precedence over depth.

Which containers appear in `containers`:

- In `containment`, all visible ones.
- In `dependency-layers`, only the visible ones that have their own units after the cut. Those that only group others are not tree nodes and are reflected in `path`.

Rules 3 and 4 are the initial version. Phase 5 may propose better ones; if it does, this document changes.
