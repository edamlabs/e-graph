# What comes next: framework and engines

This document explains where the project is heading so that the core and the renderer make no decisions that rule it out. The engine layer now exists, in Rust rather than Python, for the code domain: see `10-ENGINE.md`. What follows remains the horizon for the other domains and for drivers.

## The missing layer

Between the data sources and the core there will be a **framework**, presumably in Python with bindings to the Rust core. **Engines** are defined in it, one per domain.

```
sources -> adapters -> engine (own model + rules) -> graph.json + view.json -> core
                              |
                              +-> drivers -> graph database
```

| Piece | What it is |
| --- | --- |
| **Engine** | A domain: its data model, its entities and hierarchies, and its rules. |
| **Adapter** | Reads an input format and produces data in the engine's model. It is defined by the data format it delivers, not by the language it is written in: it may be Python or Rust. |
| **Driver** | Stores the engine's model in a graph engine (Cypher, SPARQL or others). |
| **Rules** | Produce signals. Generic graph rules (cycles, nodes with too many connections) may live in the core; domain rules, in the engine. |
| **View** | Each engine brings its own: which label has which role, which relation orders, which metrics and which theme. |

Each engine keeps its full model. What it hands the core is a translation into `graph.json`, and what the renderer sees is the projection.

## Equivalence matrix

The Code column describes what Archify does today. The Ontologies column is built (`10-ENGINE.md`, the ontology
domain): there a class is a container holding one Term unit, so its relations can be drawn. The other two columns are a
proposal to be validated.

| Layer or role | Code | Documents (RAG) | Ontologies (OWL, SHACL) | Episodic memory (Recall) |
| --- | --- | --- | --- | --- |
| Adapters | JS/TS, Python, Java, Go, Rust, C and C++ | PDF, DOCX, Markdown, HTML, PPTX, XLSX/CSV, email, image with OCR | OWL (RDF/XML, Turtle, JSON-LD), RDFS, SHACL, SKOS, OBO | Harness session transcript, chat export, tool-call log, messaging thread |
| Engine model | Facts, module graph and findings | Document tree, chunks, entities and links | Axioms, shapes and vocabularies | Episodes, entities and facts with temporal validity |
| Container | Module | Collection, document, H1–H6 section | Ontology, class branch, SKOS scheme | Agent or user, session, entity community |
| Unit | File | Block: paragraph, table, list, image, code, formula | Class, concept, NodeShape | Episode: one turn or a block of turns |
| Element | Function, method | Chunk or sentence, mentioned entity, cell | Property, individual, PropertyShape | Fact, entity, preference, tool call |
| Ordering relation | Import | Citation or reference | `subClassOf`; between ontologies, `owl:imports` | Derivation (fact extracted from an episode) or, by value, time |
| Other relations | — | Link, same entity, semantic similarity | Domain and range, equivalence, disjointness, `sh:targetClass` | Mentions, follows, contradicts or invalidates |
| Size | Lines of code | Words or tokens | Number of individuals and properties | Tokens or number of turns |
| Signal | Cycles, concentration, complex function, layer skip, duplicates | Broken link, orphan section, duplicate, chunk too long | Unsatisfiable class, SHACL violation, subclass cycle, unlabelled term | Contradicted fact, expired fact, duplicate entity |
| Origin | File, range and text fingerprint | Document, page or offset, and fingerprint | IRI, file and line | Session, turn and timestamp |
| Drivers | To do | Cypher plus vector index | Triplestore, Cypher | Cypher plus vector index |

## What it implies for the current work

- **Nested containers.** Folders, sections and class hierarchies nest. That is why the contract allows containers inside containers, even though Archify does not need it.
- **More than one strategy.** Some domains order by a relation and others by containment. There will be more: for example, ordering by a numeric value such as time. The strategy must be a replaceable piece.
- **Multiple inheritance.** In ontologies a concept may have several parents. Branch growth already handles it: it hangs from the strongest and the rest are threads.
- **Bulk data.** Python will pass whole graphs to the core, not node by node. The core interface must accept the complete document.
- **Origin always present.** Being able to return to the source is what makes the renderer useful in any domain. The `source` field is kept end to end.
- **Open labels.** Core and renderer cannot have a closed list of labels.
