# Context and premises

## Where we start

Archify is an open-source tool that generates architecture diagrams. It includes a code-analysis module with a view called Atlas 3D: it draws an entire project as a tree of glowing particles.

In that view, everything visible has a meaning:

| What you see | What it represents in Archify |
| --- | --- |
| Trunk | The module that most modules depend on, directly or indirectly |
| Height | The dependency layer: how many steps to a module that depends on nothing |
| Branch | Each module hangs from its strongest dependency on something already in the tree |
| Thread | Any other dependency between modules |
| Flower | A file |
| Bright point | A function, coloured by the problems detected in it |
| Haze | The file's lines of code (one mote every 4 lines) |

Technically it is a single three.js particle cloud with custom shaders and additive blending. Everything sits in one JavaScript file of about 730 lines that does four things at once: it interprets the data, computes the tree, places each element and draws it.

## What we want

Separate those four things and keep a system that knows nothing about source code:

- A **core** that takes any graph and computes its structure.
- A **renderer** that only draws what the core hands it.
- Later, per-domain **engines** that produce graphs for the core.

The insight that makes it possible: what Archify draws is not "code" but three levels of containment (something that groups, something that is the unit, something inside the unit) plus a directed relation that orders the groups. That exists in many domains.

## What we do not want

- To copy Archify or its code analysis.
- Archify's 2D view (the radial map), architecture diagrams, findings panel or local server.
- Language parsers. The core does not read code: it reads graphs.

## Glossary

These terms are used throughout the specification with exactly this meaning.

| Term | Meaning |
| --- | --- |
| **Graph** | Input document of the core: nodes with a label, containment and relations. |
| **Label** (`label`) | The type of a node or a relation in its domain: `Module`, `Folder`, `Paragraph`, `imports`, `cites`. |
| **Role** | The visual role of a label. There are three for nodes: container, unit and element. |
| **Container** | A node that groups. Drawn as a branch. May contain other containers and units. |
| **Unit** | Leaf node of the visible containment. Drawn as a flower. Belongs to a container. |
| **Element** | Something inside a unit. Drawn as a bright point. |
| **Containment** | The "is inside" relation. It forms a tree: each node has at most one parent. |
| **Relation** | Any edge that is not containment. Goes from one node to another and has a label and a weight. |
| **Ordering relation** | The directed relation that decides trunk, branches and height. `A → B` means "A relies on B". |
| **Signal** | Something worth attention about one or more nodes, with a severity (`info`, `warning`, `error`). Drawn as colour. |
| **View** | Document that says how to read a graph: which label has which role, which strategy to use, which metrics and which limits. |
| **Strategy** | The way to turn the graph into a tree. There are two at first: by dependency layers and by containment. |
| **Projection** | Output document of the core and sole input of the renderer: the structure already computed. |
| **Cut** | The set of containers visible at a given moment. What lies below is folded. |
| **Cycle** | A group of nodes that reach each other by following the ordering relation. |
| **Layer** | Length of the longest chain from a node to one that relies on nothing, with cycles treated as a single node. |

## Premises

Agreed with the project owner. Do not change them without asking.

1. From Archify's view, the look is kept. Building the graph moves to the core.
2. Each future engine will have its own data model. The renderer reads only the projection, never a domain model.
3. Each domain declares an ordering relation (imports, `subClassOf`, citations). Trunk, branches and height derive from it. If a domain has none, containment is used.
4. Cycles are detected with Tarjan's algorithm. Each cycle is treated as a single node before computing layers.
5. The core's graph library is `petgraph` (`tarjan_scc`, `condensation`). The Python equivalents, for future reference, are `rustworkx` and `networkx`.
6. Cycles and layers are computed once, in the core. The renderer does not recompute them. The cycles found also serve as signals.
7. Depth and node-count limits are applied by the core when projecting, not by whoever produces the graph.
8. Three layers: core in Rust, framework in Python with bindings to the core, renderer in JavaScript. The first and third are built now.
9. The core must compile to WebAssembly so the renderer can recompute the projection when containers are opened or closed.
10. 3D positions and particles are the renderer's business. The core delivers structure, not coordinates.
