# Specification: graph core and 3D renderer

Work package for a coding agent. It describes how to build, from scratch and in a new repository, two decoupled pieces:

1. **Core** (Rust): takes a generic graph, computes its structure (cycles, layers, trunk, branches, totals) and emits a **projection** ready to draw.
2. **Renderer** (JavaScript, three.js): draws that projection as a 3D particle tree, with the look of Archify's Atlas 3D view.

The project is named `egraph`. Its crates are `kernel`, `cli`, `wasm`, `engine` and one per domain (`code`), unpublished (`publish = false`) until a public name is chosen.

## Reading order

| File | Purpose |
| --- | --- |
| `00-AGENT-BRIEF.md` | Start here. The assignment, working rules and how to report. |
| `01-CONTEXT.md` | Where the idea comes from, what is wanted and what is not, glossary and fixed premises. |
| `02-ARCHITECTURE.md` | The three layers, their boundaries and the repository structure. |
| `03-CONTRACTS.md` | The three JSON documents that join the pieces: graph, view and projection. |
| `04-CORE.md` | Specification of the core and its algorithms. |
| `05-RENDERER.md` | Specification of the renderer: what is reused from Archify and what is generalised. |
| `06-PHASES.md` | Phases, deliverables and acceptance criteria. |
| `07-ARCHIFY-REFERENCE.md` | Map of the Archify code used as reference, and licences. |
| `08-FUTURE-ENGINES.md` | What comes next (framework, engines, adapters, drivers). Out of scope now. |
| `09-OPEN-DECISIONS.md` | What the project owner has decided and what is still open. |
| `10-ENGINE.md` | The engine layer as built: the domain contract, the code domain, its languages and their tests. |
| `11-DOMAINS.md` | The shape every domain crate takes: required modules, splitting, gates. |
| `12-INTRINSICS.md` | Intrinsic traits against extrinsic annotations: the contract, the code catalogue, the lazy door. |
| `13-CONTENT.md` | The locator and the content door: how a node reaches the literal text it stands for, lazily. |
| `14-DRIVERS.md` | The Cypher-family drivers: Neo4j, Memgraph, Ladybug; the mapping, ingest, retrieval, dialect differences; the native algorithms and the bench arm live in `tests/bench/arms`. |
| `15-SPARQL.md` | The SPARQL driver: a graph as RDF in Oxigraph, QLever and Fuseki, no algorithm (the BFS and the arm are the bench's); the ontology converter moved to the ontology domain. |
| `docs/schemas/` | JSON Schema of the three contracts (version 0.1). |
| `tests/resources/contracts/` | A minimal, consistent example of each contract. |

## Scope of this specification

In: phases 0 to 5 of `06-PHASES.md` (core, renderer, decoupling proof, collapse and filter).

Out: Python bindings, domain framework, engines for code, documents, ontologies and episodic memory, adapters and drivers. They are described in `08-FUTURE-ENGINES.md` only so that today's design does not rule them out.
