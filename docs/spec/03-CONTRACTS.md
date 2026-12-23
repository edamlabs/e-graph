# Contracts

Three JSON documents join the pieces. Their schemas are in `docs/schemas/` and there is a consistent example of each in `tests/resources/contracts/` (the same small case end to end).

| Document | Schema | Direction |
| --- | --- | --- |
| Graph | `docs/schemas/graph.schema.json` | Core input |
| View | `docs/schemas/view.schema.json` | Core input |
| Projection | `docs/schemas/projection.schema.json` | Core output, renderer input |
| Annotation | `docs/schemas/annotation.schema.json` | One annotator's contribution, merged into a graph |
| Relabel | `docs/schemas/relabel.schema.json` | A map of old labels to new ones, applied to a graph |

Each carries a `schema` field with name and version (`graph/0.1`, `view/0.1`, `projection/0.1`, `annotation/0.1`). An incompatible change bumps the number.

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
- No node or signal `id` ends in `#units` or starts with `cycle:` (`reserved-id`): the core mints those for an aggregated unit (`<container id>#units`) and a cycle signal (`cycle:<group>`), so a projection never holds two entries with one id.
- `parent` expresses containment. It must form a forest: no cycles and a single parent per node.
- `metrics` accepts numbers only. `props` accepts any value and the core ignores it.
- `source` is the locator of the node's literal content: `uri`, and where relevant `range` and `hash`. The core copies it as is; [`13-CONTENT.md`](13-CONTENT.md) says what each field means and how it is read back.
- In `edges`, `from → to` reads "`from` relies on `to`" when the relation is used for ordering: the importer points to the imported, the subclass to the superclass, the citer to the cited.
- `weight` is 1 when omitted; otherwise it lies in (0, 2^53].
- The metrics the view names as sizes (`unitSize`, `elementSize`) lie in [0, 2^53]; any other metric is free.
- A signal names the affected nodes in `nodes` and, if it refers to specific relations, the pairs in `edges`.

### Annotations

A graph may carry what annotators say about it. The fields are additive and omitted when empty: a graph without them is byte-identical to one written before they existed.

```json
{
  "namespaces": [
    { "name": "acme.risk", "version": "1.0.0", "provenance": "probe:risk@1.0.0",
      "rollup": { "score": "max", "findings": "sum" } }
  ],
  "annotations": {
    "graph": { "acme.risk": { "model": "probe-v1" } },
    "nodes": { "fn-connect": { "acme.risk": { "score": 9, "findings": 2 } } }
  },
  "annotationErrors": [
    { "namespace": "acme.tags", "kind": "timeout", "message": "tag pass timed out", "target": "f-main" }
  ]
}
```

- A **namespace** is declared once and has one writer. `name` is unique in the document; `version` and `provenance` (`<tool>:<name>@<version>`) say who wrote the values and with what. `rollup` maps each key that aggregates up the containment to `count`, `sum`, `min`, `max`, `any`, `all` or `set`. `schema` (optional) is a JSON Schema for the values: the core copies it and never evaluates it.
- `annotations.graph` holds values about the graph itself, and `annotations.nodes` values about nodes by id, both as `{ <namespace>: { <key>: <value> } }`. Values are any JSON. Keys are sorted.
- A value under a namespace that is not declared (`undeclared-namespace`), a node id that is not in `nodes` (`unknown-annotation-node`), two declarations of one name (`duplicate-namespace`) and a node value that its key's aggregation cannot take (`invalid-rollup`) are validation errors. `count` takes any value; `sum`, `min` and `max` numbers; `any` and `all` booleans; `set` a scalar or an array of scalars.
- `annotationErrors` records an annotator that produced nothing for a target (`kind`: `panic`, `timeout`, `error` or `refused`). `target` is a node id, or `source:<uri>` when the annotator could not resolve it to a node; absent when the failure concerns the graph. The scan finished anyway.

#### Annotation document (`annotation/0.1`)

What one annotator, in or out of process, hands back; `egraph annotate` and `kernel::merge` place it in a graph.

```json
{
  "schema": "annotation/0.1",
  "namespace": { "name": "acme.risk", "version": "1.0.0", "provenance": "probe:risk@1.0.0", "rollup": { "score": "max" } },
  "graph": { "model": "probe-v1" },
  "nodes": { "fn-connect": { "score": 9 } },
  "errors": [],
  "digest": "84f5c27b…"
}
```

- The document has one namespace, so it cannot write under another: `graph` and `nodes` are `{ <key>: <value> }`.
- `digest` (optional) is the hex SHA-256 of the graph it read: the canonical JSON of the graph (object keys sorted, no whitespace) without `namespaces`, `annotations` and `annotationErrors`. Merging refuses a graph whose digest differs (`digest-mismatch`), so a stale annotation is detectable. Because annotations are stripped, the digest does not change as documents are merged.
- Merging refuses a namespace the graph or another document already holds (`duplicate-namespace`): one writer per namespace.

#### Relabel document (`relabel/0.1`)

What a domain's parse is renamed by before any driver, the SDK export or the viewer reads it: `egraph relabel` and `kernel::relabel` apply it to a graph. Drivers never rename; the labels that land in a database are the ones decided here. Schema: `docs/schemas/relabel.schema.json`.

```json
{
  "schema": "relabel/0.1",
  "nodes": { "Class": "Type", "Struct": "Type" },
  "edges": { "calls": "CALLS" }
}
```

- `nodes` and `edges` each map an old label to its new one; both are optional, and an empty document is the identity. A label the map does not name is kept. Two old labels may name one new: merging kinds is legitimate.
- A target must be non-empty (`empty-label`); a document of another schema is refused (`unsupported-schema`).
- A key no label of the graph carries is not an error: the core returns it beside the graph (`Relabeled.unused`, sorted, nodes and edges apart) and the CLI prints `unused node label: <key>` or `unused edge label: <key>` on stderr, exit 0.
- Only `label` changes. Node ids, edge endpoints, weights, metrics, props, traits, signals and annotations are untouched, so the result is still a `graph/0.1`; it validates against a view whose roles name the new labels (a view that still names the old ones fails with `unknown-role`). Renaming is not conditional, pattern-based or derived from traits.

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
  "stats": { "ranks": 3, "hasCycles": false, "insideLinks": 0, "branchLinks": 2, "threadLinks": 1, "otherLinks": 0 },
  "theme": { "name": "blossom" }
}
```

When the graph carries annotations the projection adds, all omitted when empty: `namespaces` (the declarations, sorted by name), `annotations` (the graph's own values), `annotationErrors` (sorted by namespace, kind, message, target), and on each container, unit and element its own `annotations`, and on containers and units a `rollup`. Both have the shape `{ <namespace>: { <key>: <value> } }`. The renderer shows them without knowing any namespace or key.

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
| `component` | Identifier of its group: the cycle group, or the community under `communities`. |
| `inCycle` | True if its group is a cycle: a cycle group of more than one member. |
| `trunk` | True in exactly one container. |
| `branchWeight` | Weight of the aggregated relation with `treeParent`. 0 at roots. |
| `reach` | How many containers rely on it, directly or indirectly. |
| `fanIn`, `fanOut` | Distinct containers that rely on it and that it relies on. |
| `score` | Optional: its centrality, emitted by `communities` only (`PageRank`). |
| `totals` | What lies below, including folded content: containers, units, elements, size and worst severity. |

Other fields:

- `units[].aggregated`: true if the unit replaces several because the budget was exceeded.
- `elements[].signal`: index of the most severe signal naming that element, or -1.
- `links`: relations between units, already lifted (an edge between elements is lifted to their units). Used for highlighting on selection.  A relation between two units of one aggregate is not a link: an aggregate never links to itself.
- `threads`: aggregated relations between containers that are not branches.
- `containers[].rollup` and `units[].rollup`: each key a namespace declares an aggregation for, over the node itself and everything below it in the containment, folded content included. A key with no value anywhere below is absent. `count` is the number of nodes carrying the key, `sum`, `min` and `max` the number, `any` and `all` the boolean, `set` the distinct scalars sorted (null, booleans, numbers, text; an array contributes its members). Elements have no rollup, and an aggregated unit has neither `annotations` nor `rollup`: it stands for many, and the container's rollup carries the real figures.
- `stats.insideLinks`, `branchLinks`, `threadLinks`, `otherLinks`: the weight of the `links` that order and fall inside a container, on a branch or on a thread, and of those that do not order (a label outside `strategy.relations`). The four must add up to the total weight of `links`.

## Order within the projection

So that the output is deterministic:

- Containers: by `path` and, on a tie, by `id`.
- Units: by container index, then by `name`, then by `id`.
- Elements: by unit index, then by the `elementOrder` metric, then by `name`, then by `id`.
- `links` and `threads`: by `from`, then by `to`, then by `label`.
- Namespaces by `name`; the keys of every annotation and rollup object sorted.

## The cut

The cut decides which containers are visible.

1. A container's depth is the number of containers above it.
2. With `maxDepth = N`, containers with depth less than N are visible. Whatever lies further down is folded into its nearest visible ancestor, which gets `collapsed: true` and receives all the units of the folded content.
3. If the number of visible containers exceeds `containerBudget`, the effective depth is reduced one step at a time until it fits or reaches 1.
4. If the number of units exceeds `unitBudget`, containers are walked from most to fewest units and in each one its units are replaced by a single aggregated unit, until it fits. The aggregated unit carries the summed size and no elements; the container's `totals` keep the real figures.
5. From phase 5 on, the cut also accepts explicit lists of containers to open or close, which take precedence over depth.

Which containers appear in `containers`:

All the visible ones, in every strategy: a container that only groups others is listed too, so the signals of its own subtree are not left to `totals` alone; its `path` still reflects its ancestors.

Rules 3 and 4 are the initial version. Phase 5 may propose better ones; if it does, this document changes.
