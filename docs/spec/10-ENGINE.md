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
| Engine | `crates/engine` (`egraph-engine`) | The generic mechanism every domain runs through: one sorted walk of the tree, parallel read and parse, one emit. |
| Domain | `crates/domains/<domain>` | One crate per domain. Implements the trait `Domain` in its own `engine.rs`. |
| Adapter | `crates/domains/<domain>/src/adapters/<entity>.rs` | Reads one kind of entity (for code, a language) into the domain's facts. |
| Core | `crates/core` | Every graph algorithm: validation, cycles (Tarjan), `algo` (`Digraph`, `Components`, transitive reach), layers, trunk, branches, totals, projection. A domain never runs its own copy. |

Placement rule: an algorithm that needs only nodes and edges belongs to the core; a rule that needs a word of the
domain belongs to the domain.

## The engine contract

```rust
pub trait Domain: Sync {
    type Facts: Send;
    fn enters(&self, dir: &str) -> bool;          // walk into this directory?
    fn wants(&self, path: &str) -> Want;          // Parse, Note (keep its text: a manifest) or Skip
    fn parse(&self, source: &Source) -> Self::Facts;   // pure; runs in parallel
    fn emit(&self, harvest: Harvest<Self::Facts>) -> Emit;  // the model, then graph + view
}
pub fn run<D: Domain>(domain: &D, root: &Path) -> Result<Emit, Error>;
```

Dispatch is static (`run` is generic over the domain). `.gitignore` is never read; a domain selects by its own globs.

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
  with no `limits` shows every directory that holds files (in `dependency-layers`, containers without units of their
  own are not tree nodes, so a module that only groups directories is absent from `containers`; signals naming it
  keep it in `totals` and `worstSeverity` but list no container).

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

One adapter file, one row in `LANGUAGES`, its dependency lines (the parser is banned outside `egraph-code` in
`deny.toml`), its literals in `bank/<language>.rs`, its facts in `facts/<language>.rs` when the common ones do not suffice, its unit tests, one row in `tests/repos.rs` and one in
`tests/integration/repos.json`. A language that needs more than that says why, in its commit.

## Tests

| Tier | Command | What it proves |
| --- | --- | --- |
| Unit | `cargo test -p egraph-code` | Each rule of each adapter on inline sources and small trees. |
| Real repositories | `make fetch`, then `make parity` | Each adapter on its downloaded repository against Archify's graph of it (modules = 1, files = 1, functions ≥ 0.99, imports ≥ 0.98, signals = 1 by `id|kind|severity|title` and the nodes each id names, Jaccard); C and C++, which have no Archify graph, by integrity floors. A missing checkout fails. |
| Regression | `make repos` | Archify rerun at its pin, our scan beside it: parity and the tenfold time bar. |
| Integration | `make integration` | Scan, project and draw each repository marked `engine` in the viewer, and project its graph in the wasm core. |

Checkouts live in `tests/resources/repos/` (git-ignored), pinned by commit in `tests/integration/repos.json` and
downloaded by `tools/repos/fetch.mjs`, their one owner.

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

## Not built yet

- Rules not ported: `architecture/boundary`, `duplicate-block`, and the partial-init candidate message for Python symbols.
- Annotators, the mechanism: the contract is built (`03-CONTRACTS.md`: namespaces, annotations, the `annotation/0.1` document, merge and roll-up in the core, `egraph annotate`, the viewer). Still to build: the engine running annotators inside the scan (per source, node, partition or graph), the async job runtime with ids, and the Rust, Python and out-of-process bindings. The engine will hold no analysis logic: annotators live in the tools that plug in.
- Other domains (documents, ontologies, episodic memory) and drivers (`08-FUTURE-ENGINES.md`).
