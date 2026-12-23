# Core (Rust)

## Responsibility

Turn a graph and a view into a projection. Nothing more. The core knows no domain and computes no coordinates.

## Projection steps

```
graph + view + cut
   1. validate
   2. apply the cut                -> visible containers, units, elements
   3. lift and aggregate relations -> links between units, edges between containers
   4. apply the strategy           -> treeParent, root, rank, layer, component, trunk
   5. separate branches and threads -> branchWeight, threads
   6. compute totals and signals   -> totals, signals, elements[].signal
   7. sort and emit                -> projection
```

### 1. Validate

Returns an error with a stable code, without `panic`, in these cases:

- Duplicate node identifier.
- `parent` that does not exist, or containment with a cycle.
- Node label with no role in the view.
- Containment that breaks the role rules (see `03-CONTRACTS.md`).
- Edge or signal naming a node that does not exist.
- Edge weight outside (0, 2^53] (`invalid-weight`), or a size metric named by the view outside [0, 2^53] (`invalid-metric`): 2^53 is the largest integer a JS number holds exactly, and a negative or infinite size has no drawing. The bound is per value: it keeps every sum finite, but a total may pass 2^53 and lose integer precision.
- Cut naming an id that is not a container (`unknown-cut-node`).
- Annotations: a namespace declared twice (`duplicate-namespace`), a value under an undeclared namespace (`undeclared-namespace`), a value on a node that does not exist (`unknown-annotation-node`), a node value its key's declared aggregation cannot take (`invalid-rollup`).
- `dependency-layers` strategy with no edge carrying the declared labels: not an error, but flagged in `stats`.

### 2. Apply the cut

Per the rules of `03-CONTRACTS.md`. Without `limits`, everything is visible.

### 3. Lift and aggregate relations

- Each edge is lifted to units: if an endpoint is an element, its unit is used. If an endpoint is a container, the edge produces no `link` and takes no part in the next step or in `stats`: every figure of the split sums `links`.
- Lifted edges with the same endpoints and label are summed into one `link` with its weight.
- For the strategy, the **container graph** is built: for each `link` whose label is in `strategy.relations` and whose endpoints are in distinct visible containers, its weight is added to the edge `source container → target container`. Those that stay within one container are counted in `stats.insideLinks`. A `link` whose label is not in `strategy.relations` does not order: its weight is counted in `stats.otherLinks`.

### 4. Strategy catalogue

A domain names the kind of its relations; the kind picks the strategy; the view may pick another and tune its
parameters. Every strategy fills the same container fields (`03-CONTRACTS.md`), each with the one meaning below.

| Kind | Reads `A → B` as | Strategy | Algorithms | Parameters |
| --- | --- | --- | --- | --- |
| ordered | A relies on B | `dependency-layers` | Tarjan SCC, condensation layers, bitset reach, max-weight branch growth, height rank | `relations`, `emitCycleSignals`, `tiebreak` |
| hierarchy | — (containment only) | `containment` | containment forest, depth | none |
| flow | B follows A, so B relies on A | `flow` | DFS back-edges, topological generations, bitset reach, max-weight parent | `relations` |
| associative | A and B go together, no direction | `communities` | Louvain, maximum spanning forest (Kruskal), `PageRank` | `relations` |

One meaning per field, whatever the strategy:

| Field | Meaning | `dependency-layers` | `containment` | `flow` | `communities` |
| --- | --- | --- | --- | --- | --- |
| `layer` | absolute level | longest path to a group with no outgoing relation | `depth` | topological generation over forward edges | `rank` |
| `rank` | level within its tree | height rank (§4a) | `depth` | `layer` minus its root's `layer` | hops from its root |
| `component`, `inCycle` | its group, and whether that group is a cycle | Tarjan group | itself, false | Tarjan group (a loop) | Louvain community, false |
| `reach` | containers that rely on it, transitively | containers reaching it | descendant containers | containers downstream of it | descendant containers |
| `fanIn`, `fanOut` | direct dependants, direct dependencies | distinct sources, targets | children, 1 if it has a parent | distinct successors, predecessors | distinct neighbours, both |
| `treeParent`, `branchWeight` | the drawn tree, and the weight of the relation along its branch | branch growth | `containmentParent` | heaviest forward predecessor | maximum spanning forest, both directions summed |
| `score` | centrality, optional | — | — | — | `PageRank` |

### 4a. Strategy `dependency-layers`

Reproduces the computation of Archify's Atlas 3D view, generalised. Recall that `A → B` means "A relies on B".

**Reach (`reach`).** For each container, the number of distinct containers that reach it by following the edges, not counting itself.

**Cycle groups.** Strongly connected components of the container graph via `petgraph::algo::tarjan_scc`. A group with more than one member is a cycle.

**Layers.** On the condensed graph (each group as one node), a group's layer is 0 if it has no outgoing edges to other groups and, if it does, 1 plus the largest layer of its targets. All members of a group share the layer. `tarjan_scc` returns the groups in reverse topological order, so a single pass in that order suffices.

**Trunk.** The container with the largest `reach`. Tie-breaks, in this order: largest `fanIn`, largest total size, smallest container index.

**Branch growth.** The tree starts with the trunk. Repeat until there are no candidates:

- Candidate: a container `m` outside the tree with an edge `m → x` to a container `x` already in the tree.
- Pick the candidate with the largest weight on that edge. Tie-breaks, in this order: largest `reach` of `x`, name of `m` alphabetically smallest (its `strategy.tiebreak` prop when the view names one: Archify compares module labels, not paths), smallest index of `m`, smallest index of `x`.
- `m` enters the tree with `treeParent = x` and the same root as `x`.

**Forest.** If containers remain outside, pick a new root and repeat the growth from it:

- Preference: remaining containers that have no edges to other remaining containers of a different group.
- Among them (or among all remaining ones if there are none): largest `reach`, then largest total size, then smallest index.
- The new root has `treeParent = -1` and is its own root.

**Height level (`rank`).** Assigned in the order in which containers entered the tree:

- Root: 0.
- Same cycle group as its parent: the parent's `rank` plus 1.
- Otherwise: the larger of the parent's `rank` plus 1 and the difference between its layer and its root's layer.

**Cycle signals.** If the view asks for them, one signal per group with more than one member, naming its containers.

### 4b. Strategy `containment`

For domains with no ordering relation.

- `treeParent` is `containmentParent`.
- `rank` and `layer` are `depth`.
- The trunk is the root container. If there are several roots, the one with the largest total size (tie-break by smallest index); the others are roots of their own tree.
- `reach` is the number of descendant containers. `fanIn` is the number of direct children and `fanOut` is 1 if it has a parent and 0 otherwise.
- Each container is its own group; `inCycle` is always false.
- `branchWeight` is the weight of the relation from the container to its own, 0 when there is none and at a root; every
  other relation is a thread (§5), so branches, threads and inside links still add up to the links.
- There is no container graph to order by, but `links` between units of different containers are still aggregated as `threads`.

### 4c. Strategy `flow`

For processes: steps, transitions, agent topologies. `A → B` means B follows A. A loop is drawn, never hidden.

- **Back-edges.** One iterative depth-first search over the container graph: starts at containers with no incoming
  relation, ascending index, then at any container still unvisited, ascending index; successors in ascending index. An
  edge to a container still on the stack is a back-edge. Every other edge is forward; forward edges form a DAG.
- **Layers.** A container's `layer` is 0 if it has no forward predecessor, else 1 plus the largest `layer` of its forward
  predecessors. Every container gets one, loops included.
- **Cycle groups.** Tarjan groups over all edges, as in §4a: `component` and `inCycle`. The `cycles` signals follow
  `emitCycleSignals` only in `dependency-layers`.
- **Tree.** A container with forward predecessors hangs from the one with the heaviest forward edge; ties: largest
  `layer`, then smallest index. The others are roots. `rank` is its `layer` minus its root's `layer`.
- **Reach.** The number of distinct containers reachable from it along forward edges, not counting itself.
- **Trunk.** The root with the largest `reach`; ties: largest total size, then smallest index.
- Back-edges and forward edges that are not branches are threads (§5).

Complexity: O(V + E) for the search and the layers, O(V·E/64) for reach by bitsets, as in §4a. The output depends
only on the projection's container order, which is sorted, never on input order.

### 4d. Strategy `communities`

For associative relations: co-occurrence, similarity, mentions. Direction is ignored; `w(a, b)` is the weight of the
container relations between `a` and `b` either way, summed.

- **Communities.** Louvain modularity optimisation (`kernel::algo::community::louvain`) over the container graph read
  undirected and weighted: local moving in container order, a tie keeps the current community, else the smallest;
  levels fold until nothing moves. `component` is the community, labelled by its smallest container index; `inCycle`
  is false.
- **Score.** `PageRank` (`kernel::algo::centrality::pagerank`, Graphalytics' definition, damping 0.85, 20 rounds) over
  the container graph read undirected, unweighted. Emitted as `score`; no other strategy emits it.
- **Tree.** A maximum spanning forest by Kruskal over the pairs with `w > 0`, in this order: pairs inside one community
  first, then larger `w`, then smaller `(a, b)`. A community that is connected is one subtree. Each tree hangs from its
  container with the largest `score` (ties: larger total size, then smaller index); `rank` and `layer` are the hops
  from that root; `branchWeight` is `w` with the parent.
- **Trunk.** The root with the largest `score`; ties as above.
- **Reach** counts descendant containers in the drawn tree; `fanIn` and `fanOut` both count distinct neighbours.
- Every container relation not along a branch, in either direction, is a thread.

Complexity: Louvain O(levels · sweeps · (V + E log E)), `PageRank` O(20 (V + E)), Kruskal O(E log E).

### 5. Branches and threads

- A container's `branchWeight` is the weight of its edge to `treeParent`.
- Every edge of the container graph that is not `m → treeParent(m)` is a thread.
- `stats.branchLinks` and `stats.threadLinks` are the sums of the weights of each.
- `insideLinks + branchLinks + threadLinks + otherLinks` is the total weight of `links`.

### 6. Totals and signals

- Each container's `totals` includes everything below it in the containment, visible or folded.
- `worstSeverity` is the highest severity among the signals that name the container or something below it.
- Each graph signal is translated to projection indices. A folded node is replaced by its visible ancestor.
- `elements[].signal` is the index of the most severe signal naming that element; on a tie, the one with the smallest index.

### 6b. Annotations: roll-up

The core stores annotations and reads none of their meaning; it only aggregates the keys a namespace declares an aggregation for.

- One pass over the containment forest, children before parents: a node merges its own value into its running figure, then hands the figure to its parent once. The work is linear in nodes whatever the depth, with no rescan of a subtree. With no declared aggregation or no node annotation the pass does not run.
- A node's roll-up covers itself and everything below, folded content included, so a container's figures do not depend on the cut. Containers and units get it; an element has nothing below it.
- Order of the pass follows the node order of the graph, so a floating sum is the same on every run.

### 7. Sort and emit

Per the order in `03-CONTRACTS.md`. Serialisation must be stable: same inputs, same bytes.

## Merge

`merge(graph, documents)` places `annotation/0.1` documents into a graph and returns the annotated graph, or the first refusal:

- Documents are taken in the alphabetical order of their namespace, so the result and the error do not depend on the order they arrive in.
- Refused: another schema (`unsupported-schema`), a namespace the graph or a second document already holds (`duplicate-namespace`), a `digest` that is not the graph's (`digest-mismatch`), and anything `validate` refuses about annotations once placed.
- Declarations are sorted by name and errors by namespace, kind, message and target; every map is sorted by key.
- `digest(graph)` is the hex SHA-256 of the graph's canonical JSON (sorted keys, compact) without `namespaces`, `annotations` and `annotationErrors`.

## Performance

Archify's branch growth walks every container at each step, which grows with the square of their number. Acceptable for a few hundred, not for tens of thousands.

- Implement the direct version first; it serves as the reference.
- Then a priority-queue version whose key reproduces the tie-breaks exactly. A property test must check that both give the same result on random graphs, with and without cycles.
- Provisional target (see `09-OPEN-DECISIONS.md`): project 10,000 containers and 200,000 units in under one second on an ordinary laptop.

## Interface

Library (`kernel`), indicative names:

```rust
pub struct Graph { /* nodes, edges, signals */ }
pub struct View { /* roles, strategy, metrics, limits, theme */ }
pub struct Cut { /* expanded, collapsed */ }
pub struct Projection { /* see contract */ }

pub fn validate(graph: &Graph, view: &View) -> Result<(), Error>;
pub fn project(graph: &Graph, view: &View, cut: &Cut) -> Result<Projection, Error>;
pub fn merge(graph: Graph, documents: &[Document]) -> Result<Graph, Error>;
pub fn digest(graph: &Graph) -> String;
```

Strategies are implemented behind an internal `trait` so more can be added without touching the rest. It need not be exposed yet.

Command line (`cli`, binary `egraph`):

```
egraph validate --graph graph.json --view view.json
egraph project  --graph graph.json --view view.json [--cut cut.json] [--strategy JSON] --out projection.json
egraph annotate --graph graph.json --doc a.json [--doc b.json ...] --out annotated.json
egraph relabel  graph.json --rules relabel.json --out relabeled.json
```

`--strategy` replaces the view's strategy with one of the catalogue (§4), written as the view contract writes it:
`--strategy '{"type":"flow","relations":["next"]}'`. `egraph serve` takes it too.

Errors go to standard error with their code and the process exits with a non-zero status.

## Tests

- **Minimal example.** `tests/resources/contracts/graph.json` and `tests/resources/contracts/view.json` must produce exactly `tests/resources/contracts/projection.json`. This example has been checked against Archify's original code.
- **Parity.** For each Archify dataset, the values `trunk`, `treeParent`, `root`, `rank`, `layer`, `inCycle` and the list of threads must match the oracle's (see `06-PHASES.md`, phase 0).
- **Properties.** On random graphs: there is exactly one trunk; `treeParent` forms a forest; a child's `rank` is greater than its parent's; the members of a cycle share `layer`; `insideLinks + branchLinks + threadLinks + otherLinks` equals the total weight of `links`; the output does not change when the order of input nodes and edges is shuffled.
- **Validation.** One case per error code.
- **Annotations.** `tests/resources/contracts/annotated/` is the example graph with two namespaces, merged from the two documents beside it, and its projection. Tests cover each annotation error code, the merge's refusals (taken namespace, wrong digest), the digest (blind to annotations, to the key order of props, sensitive to the rest), a roll-up per aggregation, folded content, merge in any document order, and that no committed graph gains an annotation field.
