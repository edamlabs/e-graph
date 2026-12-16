# Agent brief

## The assignment

You will build a graph visualisation system in two independent pieces: a **core in Rust** that computes the structure of a graph, and a **renderer in JavaScript** that draws it as a 3D particle tree.

The starting point is the Atlas 3D view of the open-source project Archify. That view is very appealing, but it is written for source code only and mixes, in a single file, the computation of the tree and the drawing. We want its look and its idea of a tree, split into two pieces that work for any domain: code, folders, documents, ontologies, agent memory.

We are neither copying Archify nor competing with it. Archify analyses code and does that job well. We take one specific part of it (the 3D view) and go in another direction: a generic core with graphing strategies, on top of which engines, adapters and drivers usable from Rust and from Python will later be built.

The current work ends when core and renderer are decoupled and tested with two inputs from different domains. That is the milestone that allows the engine layer to start.

## Before writing code

1. Read every file of this specification in the order given by `README.md`.
2. Clone Archify (`https://github.com/tt-a1i/archify`) into a reference folder outside the new repository and check out the commit given in `07-ARCHIFY-REFERENCE.md`. Read the files that document points to. This specification describes the algorithms, but the code is the source of truth for parity.
3. Check the current versions of the libraries before pinning them (`petgraph`, `serde`, `three`, `wasm-bindgen`, build tools). Do not trust memory for function names or versions: consult the published documentation.
4. Review `09-OPEN-DECISIONS.md`. If an unresolved decision blocks the phase you are in, ask before continuing. If it does not block, use the provisional value proposed there and record it.

## How to work

**By phases.** Follow `06-PHASES.md` in order. Each phase has verifiable deliverables and acceptance criteria. Do not start a phase without having met the criteria of the previous one.

**Parity first, generalisation after.** The way to know that the new core and renderer are correct is that they reproduce what Archify does with its own sample data. That is why the first phases build an oracle (the original code run on fixed data) and compare against it. Only once there is parity do you generalise.

**The contracts rule.** Core and renderer communicate only through the JSON documents of `03-CONTRACTS.md`. If you need to change a contract, update the schema, the example and the document in the same change, bump the schema version and explain the reason in the phase report. Do not add fields that only one of the two pieces understands.

**No domain in core or renderer.** Neither the core nor the renderer may contain words or assumptions from a specific domain: module, file, function, import, finding, lines of code. All of that arrives as labels and metrics in the data. Phase 4 checks this with an automated search.

**Determinism.** The same input must always produce the same output, byte for byte in the core and particle for particle in the renderer. Do not depend on hash-map iteration order, the clock or unseeded randomness. Every tie-break must end in a total criterion (ultimately, the identifier).

**Reuse with attribution.** From Archify's code, only the drawing part of the view is reused, which lives in an MIT-licensed module. Keep the copyright notices as `07-ARCHIFY-REFERENCE.md` describes and mark with a header every file derived from Archify code. The structure algorithms are reimplemented in Rust from their description; they are not translated line by line.

**No scope creep.** Do not build code parsers, adapters, graph-database drivers, Python bindings or domain rules. If something of that kind seems necessary to make progress, stop and ask.

**Decisions recorded.** Every design decision not in this specification is recorded in `docs/decisions.md` of the new repository, as a dated entry: context, options, choice and reason, in under a page.

## Conventions

- Code identifiers, contract field names and commit messages: in English.
- Repository documentation and design comments: in English.
- Rust: current stable edition, `cargo fmt` and `cargo clippy` with no warnings, no `unsafe`.
- JavaScript: ES modules, no UI framework. JavaScript with JSDoc types throughout the renderer, built and tested with vite and vitest.
- Automated tests for every acceptance criterion. A phase is not finished if its criterion has only been checked by hand.

## Report at the end of each phase

When closing a phase, stop and deliver a short report with this content:

1. What was delivered, with the paths of the main files.
2. Result of each acceptance criterion: met or not, and how it is checked (the exact command).
3. Decisions taken that were not in the specification.
4. Changes to the contracts, if any.
5. Doubts or risks worth resolving before the next phase.

Wait for confirmation before starting the next phase, unless you have been told to chain several.

## When to ask

Ask when a decision is hard to undo and admits more than one reasonable answer: the public name of the project, an incompatible change to a contract, or giving up parity at some point. For everything else, pick the simplest option that meets the acceptance criterion, record it and carry on.
