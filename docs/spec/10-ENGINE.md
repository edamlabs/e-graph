# Engine and domains (Rust)

The layer `08-FUTURE-ENGINES.md` anticipated, as built. It reads a domain's sources and emits `graph.json` and
`view.json` for the core. It is written in Rust, not Python: the parsers it relies on are Rust, it must stay at least
ten times faster than Archify, and it must be able to run in WebAssembly. See `docs/decisions.md`, 2026-12-16.

```
sources -> adapter (one per entity kind) -> domain engine (model, rules, view) -> graph.json + view.json -> core
```

## Pieces

| Piece | Where | What it is |
| --- | --- | --- |
| Engine | `crates/engine` (`engine`) | The generic mechanism every domain runs through: one sorted walk of the tree, parallel read and parse, one emit. |
| Domain | `crates/domains/<domain>` | One crate per domain. Implements the trait `Domain` in its own `engine.rs`. |
| Adapter | `crates/domains/<domain>/src/adapters/<entity>.rs` | Reads one kind of entity (for code, a language) into the domain's facts. |
| Core | `crates/kernel` | Every graph algorithm: validation, cycles (Tarjan), `algo` — one public module per category (`traversal`, `components`, `layers`, …), one free function per algorithm, and the `Algorithm`/`Category` names the bench shares, layers, trunk, branches, totals, projection. A domain never runs its own copy. |

Placement rule: an algorithm that needs only nodes and edges belongs to the core; a rule that needs a word of the
domain belongs to the domain.

## The engine contract

```rust
pub trait Domain: Sync {
    type Facts: Send;
    fn enters(&self, dir: &str) -> bool;          // walk into this directory?
    fn wants(&self, path: &str) -> Want;          // Parse, Note (keep its text: a manifest) or Skip
    fn ignores(&self) -> bool { false }           // honour .gitignore, .ignore and .git/info/exclude?
    fn reads(&self) -> Reading { Reading::Text }  // Text (decoded into the source) or Bytes (raw only)
    fn parse(&self, source: &Source, bytes: &[u8]) -> Self::Facts;  // pure; runs in parallel
    fn emit(&self, harvest: Harvest<Self::Facts>) -> Emit;  // the model, then graph + view
}
pub fn run<D: Domain>(domain: &D, root: &Path) -> Result<Emit, Error>;
```

Dispatch is static (`run` is generic over the domain). The walk is `ignore`'s parallel walker (up to 8 threads; serial
on one), never following links; ignore files are read only when the domain's `ignores()` says so, never the global
excludes. `Harvest` hands the domain every directory entered (`""` the root, depth-first) and the parsed sources in path
order, whatever the threads. A file as the root is a tree of that file alone in every domain: its directory is the base, its name the
path and the title, read whatever an ignore file beside it says.

## Domain taxonomy

Every domain has the same modules, by the same names. The standard (crate layers, required modules, the import
table and the gates that hold them) is [11-DOMAINS](11-DOMAINS.md); this table is how the code domain fills it:

| Module | Holds |
| --- | --- |
| `facts` | What one adapter returns for one source: the only thing the model reads. `Facts` carries the common part (`loc`, `functions`, `imports`) and an `Extra`, a closed enum with one typed variant per entity kind whose resolution needs more. |
| `facts/` | One file per `Extra` variant: the types the facts layer owns and adapters return (`facts/rust.rs`, `facts/java.rs`, `facts/cpp.rs`). |
| `adapters/` | One file per entity kind, all behind one trait, all returning the same facts. A kind large enough to split is a file beside a folder of its concerns (`rust.rs` + `rust/`: parse, scope, cfg). Adapters import only `facts`, `bank` and `adapters`. |
| `model` | Facts grouped into the domain's containers, units and elements; relations resolved. |
| `model/` | One file per part of the model that outgrew it: `model/directories.rs`, the directory tree of a module. |
| `rules` + `rules/` | The domain's signals: one file per rule family, each a `Rule` over the model; thresholds, titles and patterns in `bank/rules.rs`. Rules import only `model`, `facts`, `bank` and the core's algorithms. |
| `view` | The domain's view: roles, ordering relation, metrics, theme. |
| `bank` | What every entity kind shares: globs, markers, depth, labels, metric keys. |
| `bank/` | One file per entity kind with the literals of its own: manifests, grammar node kinds, cfg tables (`bank/go.rs`, `bank/java.rs`…), re-exported at `bank::<kind>`. |
| `engine` | The domain's `impl Domain`. |

## The code domain

Containers are modules and, below them, directories; units are files, elements are functions; `imports` orders. Ids:
`module:<slug>`, `dir:<module slug>/<path>`, `file:<path>`, `function:<index>`.

### Directories

A module holds its directory tree, so the cut and the fold work on code (`Directory` is a container label, `props.label`
equal to its `name`):

- The tree is relative to the module's base, the longest directory every file of the module lies within; `<path>` in the
  id is from that base. A module whose files all share one directory, and a root-file module, have no directories.
- A directory with no files of its own and one child directory is not a container: the chain compacts into the deepest
  one, whose `name` is the whole chain below its parent (`main/java/com/google/gson`).
- A file's parent is its deepest directory, the module when it sits in the base; a function's parent is still its file.
- The view cuts at `limits.maxDepth` = 1: only `maxDepth` is set, the budgets stay absent. The cut folds every directory
  into its module, which receives their units, so the first projection is the module projection Archify draws (the
  module's `collapsed` flag and its `totals.containers` apart). `egraph scan --depth N` writes `maxDepth: N`; a view
  with no `limits` shows every directory, a module that only groups directories included).

### The language contract

```rust
pub trait Language: Sync {
    fn extensions(&self) -> &'static [&'static str];
    fn manifests(&self) -> &'static [&'static str];        // files whose text it needs: go.mod, Cargo.toml…
    fn parse(&self, source: &Source) -> Facts;              // one file, pure
    fn scope<'a>(&'a self, tree: &'a Tree, files: &'a [&'a Entry]) -> Box<dyn Scope + 'a>;  // once per scan
}
pub trait Scope {
    fn keeps(&self, path: &str) -> bool;                    // the language's own selection (Go build constraints)
    fn module(&self, path: &str) -> Option<(String, String)>; // its own grouping (crate, package); None = directory rule
    fn resolve(&self, facts: &Facts, from: &str) -> Vec<String>;  // files the imports of `from` land on
}
```

`parse` sees one file. Everything that needs the whole project — a package index, a crate's module tree, a suffix
index of headers — is built once in `scope`, over the scan's `Tree` (every path, every directory, the text of every
noted manifest), and never touches the disk.

The model groups files into modules by the language's rule, or else by Archify's directory rule (depth 2, lifted to the
nearest package marker, a root file as its own module), drops test and generated files, and keeps one edge per pair of
distinct files joined by at least one resolved import.

### Languages

The parser of each language was chosen by a fenced bench (`.ergon/reports/bench/parsers.md`): a native Rust parser
where one wins by a notable margin and passes `cargo deny`, tree-sitter otherwise.

| Language | Parser | Repository | Against Archify |
| --- | --- | --- | --- |
| Python | `ruff_python_parser` 0.0.24 | Django @ 7045038 | 1.000 on all four sets |
| Rust | `syn` 3.0.10 | e-law @ a7edd81 | 1.000 on all four sets |
| JavaScript, TypeScript | `oxc` 0.163.0 | hono @ aa9467b | 1.000 on all four sets |
| Go | `tree-sitter-go` 0.25.0 | gin @ c46982b | 1.000 on all four sets |
| Java | `tree-sitter-java` 0.23.5 | gson @ e44a74a | 1.000 on all four sets |
| C | `tree-sitter-c` 0.24.2 | redis `src` @ 73407d8 | no reference; 227 files, 6,554 functions, 580 imports |
| C++ | `tree-sitter-cpp` 0.23.4 | nlohmann/json @ 46e8cf9 | no reference; 446 files, 5,200 functions, 325 imports |

The four sets are modules with their labels, files with their module and size, functions with their line, complexity,
nesting and length, and file import pairs. Archify's C and C++ extractor needs a compilation database, so those two are
held to integrity floors instead.

Each language keeps the gaps its adapter documents in its module comment. The main ones:

- **Rust:** `cfg(feature = …)` items are kept, and the cfg profile is fixed to Linux on x86_64.
- **JS/TS:** package `exports`/`imports`, `rootDirs` and project references are not resolved.
- **C, C++:** every preprocessor branch is seen, macro-generated functions are not, and includes resolve by path and
  unique suffix rather than through include paths.

### Adding a language

One adapter file, one row in `LANGUAGES`, its dependency lines (the parser is banned outside `code` in
`deny.toml`), its literals in `bank/<language>.rs`, its facts in `facts/<language>.rs` when the common ones do not suffice, its unit tests, one row in `tests/repos.rs` and one in
`tests/resources/domains/code/repos.json`. A language that needs more than that says why, in its commit.

## The filesystem domain

A directory tree as it is on disk: every directory a container under its parent, the root named by the title; every
file a unit, sized by `bytes`; no elements, no edges. Ids: `dir:<path>` (the root `dir:`), `file:<path>`, `%` and `#`
escaped. View: `containment`, theme `moss`. Options, on the CLI and in Python alike: hidden entries, ignore files, the
token count.

| Fact | How | Why this one |
| --- | --- | --- |
| text or binary | a NUL in the first 8 KiB | git's and ripgrep's rule; 99.1% agreement with libmagic on the bench corpus |
| `format` (binary) | `file-format`, by signature | +5.8 pp over `infer`; Magika 443× slower |
| `lines` (text) | `memchr`, newlines (as `wc -l`) | 13 GB/s; tokei's counter 51× slower |
| `tokens` (text) | bytes/3 rounded up; `o200k` by `tiktoken-rs` when asked, declared on the root's props | the corpus median is 3.0 bytes a token, bytes/4 undercounts 23%; the exact count runs at 25 MB/s |
| `language` (text) | `linguist`: name, modeline, shebang, heuristics over the head; none when ambiguous | GitHub Linguist's strategies; tokei's table brings an MPL-2.0 crate and an unmaintained one |
| locator | `{uri, hash}`, SHA-256 of the bytes | the content door's contract (`13-CONTENT.md`) |

No `mtime`: the graph of a tree is the same on every machine. Evidence: `.ergon/reports/filesystem/bench/report.md`
and the decision of 2026-12-22. Linux (97 048 files): 1.44 s estimated, 20.5 s exact.

## The ontology domain

A tree of OWL, RDFS and SKOS files. Every file is an `Ontology` container under the `Tree` root. Every named class is
a `Class` container that nests under its primary superclass (the first one asserted), or under its ontology when it
has none. Each class holds one `Term` unit, and every relation runs between Term units:
- `subclass` for every named superclass;
- one edge per `∃ property . filler` restriction, labelled by the property;
- `type` for an individual's extra classes;
- `imports` between Ontology containers whose import is in the tree.

A `Property` is an element of its domain's Term, or of its ontology's `Properties` unit when it has no domain. An
`Individual` is an element of its first class's Term. Each class draws at most 500 individuals and counts the rest as
`hidden`. Deprecated classes are kept, marked `deprecated`. Ids are `<kind>:<IRI or path>`, with `%` and `#` escaped.
View: `containment` (default, the class tree) or `layers` (`dependency-layers` over `subclass`), theme `blossom`.

| Fact | How | Why this one |
| --- | --- | --- |
| syntax | sniffed from the bytes, never the extension: RDF/XML, JSON-LD, Turtle (N-Triples within it); functional, Manchester, OWL/XML and OBO read by `horned-owl` 7.1.0 under the `owl` feature, named and unread without it | the corpus holds functional syntax in `.owl` and Turtle in `.rdf`; horned-owl equals the RDF form on GO and on ofn/omn/owx round trips, fastobo gives no restrictions |
| triples | `oxrdfio` 0.2.8, strict; a fault keeps what came before it, beside the `error` | 547/549 W3C syntax tests, GO 733 ms / 3 MB; `lenient()` accepted 12 negative tests; sophia and horned-owl slower |
| `unsatisfiable` | `rustdl` 0.8.0 (OWL 2 DL), only with `--reason` / `reason=True` in a build with the `reason` feature (opt-in); each file with the closure of its imports inside the tree, in parallel, any syntax; a closure of unchanged files read from the cache (`<out>/reason.json`, `cache=`) | exact on subclass and unsat over 12 cases against HermiT and ELK; GO 6.8 s from `.owl`, 3.4 s from `.obo` |
| `shacl-violation` | `purrdf-shapes` 5.1.2, when a file states SHACL terms: the files with shapes or individuals, minus `owl:imports`, plus every named superclass, as one data-and-shapes graph | 98/98 W3C SHACL Core; faster than `shacl` 0.3.50 with a quarter of its dependencies |

Signals:
- `subclass-cycle`: the core's SCC, and self-loops.
- `unlabelled`: a live class with no `rdfs:label` or `skos:prefLabel`.
- `deprecated-in-use`: a deprecated class still used as a superclass or a filler.
- `unsatisfiable`: error.
- `unreasoned`: the reasoner could not classify the file; an import that failed is named (`imports <path>: …`).
- `shacl-violation`: lands on the class or the drawn individual, otherwise on the file stating it, otherwise on the
  tree.
- `unvalidated`: the validator refused to run.

Evidence:
- `.ergon/reports/ontology/bench/` (parse, reason, allianz) and `.ergon/reports/ontology/sparql.md`.
- The decision of 2026-12-23.
- GO (51 986 classes) scans in 2.0 s / 268 MB.
- `.ergon/reports/ontology/bench/syntax.md`; the decision of 2026-12-25.

Features, chosen as an extra is (`cargo add ontology --features reason`, `cargo install … --features reason`): none by
default; `owl` reads the four syntaxes beside RDF; `reason` adds the reasoner and `owl`. The wheel is built with
`reason` (pip cannot choose a compiled feature).

## Annotators

The door, not a tool. The engine holds no analysis: an annotator is whatever a tool plugs in to write values onto the
graph (its contract is `03-CONTRACTS.md`: namespaces, `annotations`, `annotationErrors`, the `annotation/0.1` document).
What a domain knows by parsing is not an annotation: it rides the graph as `traits` under the domain's `intrinsics`
(`12-INTRINSICS.md`), projected always, while annotations reach the projection only when the view preloads them and
otherwise through `egraph serve`.
Annotators exist in this repository only as test probes, in Rust and in Python (`tests/resources/annotators/`).

```rust
pub trait Annotator: Send + Sync {
    fn manifest(&self) -> &Manifest;
    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure>;
    fn run_batch(&self, inputs: &[Input<'_>]) -> Result<Patch, Failure>;   // default: run each, in turn
    fn stop(&self) {}                                                      // cut short what it holds open
}
pub fn run_with<D: Domain>(domain: &D, root: &Path, registry: &Registry) -> Result<Emit, Error>;
```

**Manifest**: `namespace` (the core's declaration: name, version, provenance, roll-up per key), `scope`, `mode`
(`direct`, the default, or `job`), `stage` (0), `reads` (namespaces of earlier stages), `languages` (file extensions;
every source when empty), `content` (`none`, the default and left out, or `node`), `cascade` (`none`, the default and left out, or `up`) and `api_version` (1). A registry refuses a second writer of a namespace, an `api_version`
this engine does not speak, a `source` annotator in job mode (a job reads a finished graph), and a `cascade` outside the node scope. Registration order
never matters: entries are kept in namespace order.

**Scopes** — what `Input` carries:

| Scope | Input | Runs |
| --- | --- | --- |
| `source` | `{path, text}` of one source | inside the rayon parse, beside the domain's own `parse`; one call per matching source |
| `node` | the node, its ancestors (nearest first), incoming and outgoing edges, and the `reads` layers | in batches of `Tuning.batch` nodes (256), in parallel |
| `partition` | a root container (`parent` absent) and its whole subtree, every edge touching it, the `reads` layers | one call per root, in parallel |
| `graph` | the whole graph, with what earlier stages wrote | alone, one annotator at a time |

**Content**: a node annotator of a direct scan whose manifest says `content: "node"` finds in its input `content`, the
literal text its node stands for — the whole file when the locator has no range, the bytes `start..end` of it otherwise
(`13-CONTENT.md`). The texts are those the parse already read, kept past the emit only when an entry asks, so content
costs nothing to a scan that does not. A node without a locator and a file that was not UTF-8 get none: the field is
absent, never a guess. A job reads a finished graph, so it resolves its content from disk instead (see Jobs).

**Cascade**: a node annotator whose manifest says `cascade: "up"` runs bottom-up. The scheduler cuts the graph into
levels by containment depth (`parent`) and runs them from the deepest to the roots; inside a level the calls are
parallel batches, and a level starts only when the one below it has finished. Each node's input carries `below`:
`{child id → the key-values this annotator put for that child}`, its direct children only, left out when empty. `below`
is what was put, before the roll-up check; a child the annotator skipped (`languages`) or wrote nothing for is absent.
A node inside a containment cycle, or below one, is its own root: no level above it, nothing below. Failure stays all or
nothing: a failing level ends the cascade and the annotator's values are discarded. The bytes depend on neither workers
nor batch (patches are sorted `(target, key)` at the barrier).

**Tuning**: `Tuning { batch: 256, workers: 0, inline_limit: 5000 }`, `Default` is what the engine did before it could be
tuned; `Schedule::new(..).tuned(t)` and `run_tuned(domain, root, registry, t)` take it, `run_with` is `run_tuned` with the
default. `annotators.toml` may carry it as a `[tuning]` table (any key; an unknown one is refused) and the CLI hands it
to the scan. `workers` set bounds the annotators' parallel calls to a pool of that size and the batch of a run becomes
`clamp(nodes / workers, 1, batch)`, so a small load spreads over every worker; `workers = 0` is rayon's default pool with
the fixed `batch`, as before. `inline_limit` is the most nodes a door runs inline; the engine only carries it (the doors
read it).

**Stages**: after the emit, per stage in ascending order: node and partition annotators in parallel, then graph
annotators alone, then a barrier where the patches are sorted `(target, key)`, checked and merged through
`kernel::merge`. An annotator reads the model and the namespaces of earlier stages, never its own stage's. Source
annotators run before stage 0.

**Patch**: a list of `{target, key, value}` under the annotator's own namespace. `target` is a node id, `graph`, or
`source:<uri>`, resolved to the node whose `source.uri` matches and has no `range` (the unit). A target that names no
node, or a value its key's declared roll-up cannot take, becomes an error record `refused` for that value alone.

**Failure**: a panic (`catch_unwind`), an error, or a call that outlives its deadline becomes an `annotationErrors`
record, and the scan completes. An annotator is all or nothing: one failure discards every value it put, so the result
never depends on which thread reached which call first. The deadline of an in-process annotator is checked after the
call (a thread cannot be preempted); the preemptive deadline is the out-of-process binding's. The records are sorted
and identical ones are one. `run` with no registry is the plain run, and `run_with` over an empty one costs nothing
measurable (`make acceptance` times it).

**Out of process** (`stdio`, in this crate because the job worker needs it too): an annotator is a command speaking
JSON lines. `{"op":"manifest"}` answers the manifest. `{"op":"run","scope":"node","inputs":[…]}` answers
`{"patches":[{"target":…,"key":…,"value":…}]}` or `{"error":"…"}`; the inputs are those of the table, serialized. One
process per annotator, asked one message at a time, a message being a source, a partition, or a chunk of nodes, never
one node. A crash, a closed pipe or a silence past `timeout_ms` (30 s) kills the process by its own handle and fails the
annotator for good with one failure, whichever call met it. Processes die with the registry. Python needs only the
standard library: `tests/resources/annotators/probe.py` is the whole protocol in a dozen lines.

```toml
# annotators.toml
[[annotator]]
command = ["python3", "probe.py"]
mode = "job"        # optional: overrides the manifest's
timeout_ms = 5000   # optional: silence allowed before the process is killed
```

**Jobs** (`crates/jobs`, `jobs`, the only crate on tokio): a `job`-mode annotator is not run by the scan; the scan
submits it and prints its status. The job id is the SHA-256 of the manifest, the digest of the graph it reads and its
scope, so the same job submitted twice is one. The store is plain files, `<dir>/jobs/<id>/`: `spec.json` (graph path,
digest, manifest, how to start the annotator), `state.json` (`queued | running | done | failed | cancelled`, progress,
pid, timestamps), `pid`, and `result.json`, an `annotation/0.1` document carrying the graph digest, which
`egraph annotate` merges (and refuses against another graph). `egraph jobs submit` starts a detached worker, `egraph jobs
work <id>`, in its own process group and records its pid; a `TERM` to that pid makes the worker kill its annotator and end
`cancelled`; a worker that dies without ending its job is reported `failed`. Rust callers have the same API in process,
async: `Jobs::new(dir, concurrency)`, `submit(graph, annotator)`, `submit_over(graph, annotator, Aim)` (a slice and its
root), `status`, `result`, `cancel`. `egraph serve` runs jobs on demand over HTTP (`12-INTRINSICS.md`, Work on demand).

**Two kinds of job.** `spec.work` is `annotate` (the default, and left out) or `fetch`: a content job reads the content
of `node`/`depth` from `root` and leaves `content.json`, the answer `/content` gives, beside `state.json` (`Store::content`;
`result.json` stays the annotator's document). A fetch job carries the fixed manifest `egraph.content`, so its id is its
own. `spec.tuning` carries the `[tuning]` the job runs under (batch and workers; the bytes do not depend on it).

**A job over a slice, with content.** `spec.json` may also name `node`, `depth` (`node` | `subtree`, `node` when absent)
and `root` (the directory the graph was scanned from). The id then hashes the node and the depth too, so the same slice
is one job and a whole-graph job (no `node`) keeps the id it always had. `Exec` hands the schedule only the slice: the
node (and its subtree) and every edge touching it, the far end of an edge outside the slice left dangling. Ancestors
are dropped on purpose: a node annotator's `ancestors` stop at the slice's top, and a value aimed at a node above it is
refused as naming no node, so the document writes only nodes of the slice; the digest it carries is that of the whole
graph, so `egraph annotate` merges it into the graph it was cut from. A graph-scope annotator over a slice sees the
slice, and its graph-level values describe it. An annotator whose manifest says `content: "node"` gets each node's text
resolved through `content` from `root`: each file once, checked against the digest of its file node, and fed to
the same `Texts` map the scan uses. A file that changed since the scan (`stale`) or is gone (`missing`) gives its nodes
no content and one `refused` record in the document's `errors`, target `source:<uri>`; a content job with no `root`
records one `refused` too. The job still ends `done`: a refusal is not the annotator's failure.

```sh
egraph scan <root> --out out/ --annotators annotators.toml [--jobs dir]   # direct annotators run; job ones are submitted, ids printed
egraph jobs submit --graph out/graph.json --annotators annotators.toml --dir D [--node ID --depth node|subtree] [--root TREE]
egraph jobs status <id> --dir D        # {"state":"running","progress":0.4,"pid":…}
egraph jobs result <id> --dir D        # the annotation/0.1 document
egraph jobs cancel <id> --dir D
egraph annotate --graph out/graph.json --doc result.json --out annotated.json
```

Acceptance (`make acceptance`, `tests/acceptance/annotators.spec.mjs`, `tests/integration/tests/code/annotators.rs`): on
gin, scanned with the probes, every byte outside the annotations equals the plain scan; two runs, one thread against
sixteen, and a shuffled `annotators.toml` give the same bytes; the crash and the hang probes are records and no process
outlives the scan; a job answers at once, ends `done`, merges, and a cancelled sleeping one leaves nothing alive; the
viewer's panel shows a probe's roll-up. On django, the empty registry is timed against the plain scan.

### The Rust SDK (`sdk`)

A typed layer over the trait above. An annotator implements `Declare` (its `Identity`, its `Values` type, and the
manifest's defaults: mode, stage, reads, languages, content, cascade — `NodeView.content` carries the text when asked, `NodeView.below` the children's values under `cascade() -> Cascade::Up`, as the raw key-values record, not decoded back into `Values`) and the one scope trait it serves — `SourceAnnotator`,
`NodeAnnotator`, `PartitionAnnotator`, `GraphAnnotator` — whose `async fn run` takes the scope's view and answers its
`Values` (one target) or `Targets<Values>` (many). `values!` declares a `Values` type: each field a key, `=> Sum`
(any `Aggregation`) its roll-up. `Typed::node(annotator)` (and `source`, `partition`, `graph`) is the engine
`Annotator`: the manifest derived, never written; each call driven on a runtime of its own (`Typed::on(handle, …)`
for the caller's); every input of a batch in flight at once; a `None` field writes nothing.

```rust
sdk::values! { pub struct Size { lines: u64 => Sum, long: bool => Any } }
impl Declare for Sizer { type Values = Size; fn identity(&self) -> Identity { Identity::new("acme.size", "1", "acme:size@1") } }
impl NodeAnnotator for Sizer {
    async fn run(&self, view: NodeView<'_>) -> Result<Option<Size>, Failure> { /* … */ }
}
registry.add(Arc::new(Typed::node(Sizer)?))?;
```

Gate: `tests/integration/tests/sdk/typed.rs` and `crates/sdk/src/typed/tests.rs` — a typed annotator writes the same graph bytes as its hand-written twin; every scope
writes where it targets; a failed run is a record; an input of another scope is refused; sixteen 100 ms calls of one
batch finish under 300 ms.

## Tests

| Tier | Command | What it proves |
| --- | --- | --- |
| Unit | `cargo test -p code` | Each rule of each adapter on inline sources and small trees. |
| Real repositories | `make fetch`, then `make parity` | Each adapter on its downloaded repository against Archify's graph of it (modules = 1, files = 1, functions ≥ 0.99, imports ≥ 0.98, signals = 1 by `id|kind|severity|title` and the nodes each id names, Jaccard); C and C++, which have no Archify graph, by integrity floors. A missing checkout fails. |
| Regression | `make repos` | Archify rerun at its pin, our scan beside it: parity and the tenfold time bar. |
| Viewer | `make viewer` | Scan, project and draw each repository marked `engine` in the viewer, and project its graph in the wasm core. |

Checkouts live in `tests/resources/domains/code/repos/` (git-ignored), pinned by commit in `tests/resources/domains/code/repos.json` and
downloaded by `tests/resources/domains/code/fetch.mjs`, their one owner.

### Rules

Signals follow Archify's evaluate step id for id: `COUP-` (coupling) or `COMP-` plus 12 hex of sha256 over the JSON of `[code, identity]`
(a repeat appends `#2`, `#3`… before hashing), kind = the code, message = the Atlas title; output sorted by code, then
subject. Thresholds live in `bank/rules.rs`.

| Code | Id | Fires when | Default severity |
| --- | --- | --- | --- |
| `import-cycle` | `COUP` | A strongly connected set of files (size > 1) | Language policy below |
| `cycle` | `COUP` | A strongly connected set of modules | Language policy below |
| `hub` | `COUP` | A module with fan-in ≥ 5 and fan-out ≥ 5 | warning |
| `concentration` | `COUP` | Reach share ≥ 0.5 or size share ≥ 0.4, with ≥ 6 modules; or a file ≥ 1500 lines | warning; info for a kernel (reached only, fan-out 0) |
| `internal-leak` | `COUP` | An import into a module with ≥ 3 files that bypasses its entry file (`index.*`, `__init__.py`); vendored paths skipped | info |
| `complexity` | `COMP` | A function with complexity ≥ 15 and nesting ≥ 5 | info; warning at 25 and 6 |

Cycle grading by dialect: Python, Script and Go grade by eager edges (a cycle that survives the eager edges is an
error, one broken by lazy, conditional or type-only imports a warning, eager sub-cycles inside it are emitted beside
it); Java files warning, modules error; Rust and C/C++ warn or inform without grading; Java and C/C++ skip
`internal-leak`. Import flags (lazy, conditional, type-only, kind, implicit) are typed fields of the facts.

Gaps against Archify: self-loop cycles are not emitted (the model drops self edges); an internal-leak signal lists its
edges as unique sorted pairs where Archify keeps one per import; optional-chain conditional requires and `tsconfig`
`verbatimModuleSyntax` are not read; Python dynamic imports are detected syntactically (`__import__`,
`import_module` with a literal); a scan mixing languages picks the cycle policy by the first file's dialect.

Opt-in rules read `egraph scan --config <file>` in Archify's shape and do nothing, not even read a source, without
their key. `redundancy/duplicate-block` (`REDU`, warning) runs when `duplicates.enabled` is true: jscpd 5.4.3's own
tokenizer and detection (`cpd-tokenizer` 0.1.22, `cpd-core` 0.1.23, the versions its lockfile resolved) in weak mode
over the candidate files of the dialects Archify supports (py, ts/js, java, go, rust), pooled by jscpd format, `minTokens`
50, `minLines` 5, `identifiers` `exact` or `consistent`, `maxFileBytes`. Each occurrence is named by its file, its
smallest enclosing function and the digest of its text, so ids and occurrences equal Archify's (`make duplicates`); the
signal's `props` carry `kind`, `tokens`, `lines` and the `locations`. `executable` and `timeoutMs` are validated and
unused: the engine runs in the process. Not read: parse errors do not leave a file out, and the coverage record
(selected, analyzed, omitted) is not emitted.

## Not built yet

- Rules not ported: the partial-init candidate message for Python symbols.
- Annotators: the contract, the mechanism, the stdio binding and the jobs are built (above). Not built: a PyO3 binding (a Python annotator already plugs in over stdio with no Rust), progress finer than the stage, an annotator knowing a deadline in process, and a driver that keeps annotations across runs. The engine holds no analysis logic: annotators live in the tools that plug in.
- Other domains (documents, episodic memory) and drivers (`08-FUTURE-ENGINES.md`). Built: code, filesystem, ontology.
- Ontology:
  - an OBO adapter (`fastobo`, the bench's pick);
  - the functional, Manchester and OWL/XML syntaxes;
  - reasoning across `owl:imports`;
  - one property under two kinds: the first is kept;
  - incremental reasoning.
