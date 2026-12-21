# Intrinsics

What a domain knows of its nodes by parsing them is **intrinsic**; what enters through the annotator door is
**extrinsic**. Both are knowledge about a node, but they promise different things, so they live apart.

| | Intrinsic | Extrinsic |
| --- | --- | --- |
| Who writes it | the domain crate, in Rust, in the tree | an annotator, any language, through the door |
| When | in the parse pass, on text already in hand | after the graph exists: in the scan, or as a job |
| Promise | deterministic, bounded cost, no configuration needed | whatever its namespace declares |
| Graph | `metrics`, `traits`, `signals` | `namespaces`, `annotations`, `annotationErrors` |
| Projection | always | only the namespaces the view preloads; the rest on demand |

## Three shapes

- **metrics** — numbers per node (`loc`, `complexity`, `nesting`). Sizes and orders read them.
- **traits** — words and flags per node, under the graph's `intrinsics` declaration. Rolled up like annotations.
- **signals** — judgements over a set of nodes and edges, with a severity (a cycle, a hub). Not a value of one node.

## The contract

```json
{
  "intrinsics": { "name": "code", "version": "1", "provenance": "code@0.1.0",
                  "rollup": { "kind": "set", "async": "count", "language": "set" } },
  "nodes": [{ "id": "function:000042", "label": "Function", "name": "QuerySet.filter",
              "traits": { "kind": "method", "owner": "QuerySet", "visibility": "public" } }]
}
```

- `traits` is optional on every node; a node carrying it needs the graph's `intrinsics` (`undeclared-intrinsics`).
- Each trait fits the aggregation its key declares (`invalid-rollup`); an undeclared key is free and does not roll up.
- No annotation namespace may take the intrinsics' name (`reserved-namespace`).
- A flag is written only when true; a word only when the language can say it. Absence means "no" or "cannot say",
  never a guess.
- The projection carries `intrinsics`, each node's `traits`, and on containers and units `traitRollup`: each declared
  trait aggregated over the node and everything below, folded content included.
- Extrinsic layers reach the projection only through the view: `"annotations": { "preload": ["ns", …] }`, `"*"` for
  all. `egraph scan --preload` writes it.

## The code catalogue (`intrinsics.name = "code"`)

Function traits: `kind`, `owner`, `visibility`, `async`, `test`, `entry`, `decorators`. File traits: `language`,
`entry`. Roll-ups: `kind`, `visibility`, `decorators`, `language` as sets; `async`, `test`, `entry` as counts.

| Trait | Python | TypeScript · JavaScript | Rust | Go | Java | C | C++ |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `kind` | `method` in a class body, `nested` in a function, else `function` | `method` in a class body; `nested` in a function; else `function` | `method` in an `impl` or `trait`; else `function` (nested fns are not emitted) | `method` with a receiver; else `function` | `method` (constructors included) | `function` | `method` in a class body or defined `A::f`; else `function` |
| `owner` | the class | the class | the `impl` self type or the trait | the receiver type, `*` dropped | the innermost type | — | the class |
| `visibility` | `__x__` public, `_x` private, else public | class member: `private`/`#x` private, `protected` internal, else public; file level: exported public, else private | `pub` public; `pub(crate\|super\|in …)` internal; none private; trait items and trait impls public | upper-case first letter public, else internal | `public` public; `protected` and package-private internal; `private` private; interface members public | `static` private, else public | free: `static` or anonymous namespace private, else public; in-class: the access in effect (`class` private, `struct` public), `protected` internal; `A::f` out of class: absent |
| `async` | `async def` | `async` | `async fn` | — | — | — | — |
| `test` | name `test*` at module level or in a class named `Test*` | — | an attribute whose last segment is `test` | `Test*`, `Benchmark*`, `Fuzz*`, `Example*` in a `_test.go` file | an annotation `Test`, `ParameterizedTest`, `RepeatedTest`, `TestFactory` | — | — |
| `entry` | — (the file: `if __name__ == "__main__"`) | — | a file-level `fn main` | `func main` in `package main` | `public static main(String[] \| String...)` | `main` | free `main` |
| `decorators` | `@x.y(…)` → `x.y` | `@X(…)` → `X` | outer attributes by path, `doc` left out | — | annotations as written, `@` dropped | — | — |
| `language` | `python` | `typescript` (`ts`, `tsx`, `mts`, `cts`), else `javascript` | `rust` | `go` | `java` | `c` | `cpp` |

Test and generated files stay out of the graph (Archify's selection), so `test` marks only tests that live beside
the code and that selection keeps: Java tests under a source root, Python `test*` in a library module, a Rust
`#[tokio::test]` outside `cfg(test)`. Rust's plain `#[test]` functions and `#[cfg(test)]` modules never reach the
graph.

Edges, as the adapters settle them:

- TypeScript · JavaScript: object-literal methods are `function`, `private`, even when the object is exported;
  CommonJS exports are `private`; class decorators are not carried down to the methods.
- Rust: a decorator is the attribute's path joined by `::` (`tokio::test`).
- Java: instance initializers and field lambdas are `method` with no `visibility`; `main`'s return type is not
  checked, and `java.lang.String[]` is not read as `String[]`.
- Go: interface methods are `function`.
- C++: `n::f` reads as a `method` owned by `n` even when `n` is a namespace; `main` inside a named namespace is no
  entry; `friend` definitions are free functions.

Gate: the core's `intrinsics` tests (`crates/kernel/src/rollup/tests.rs`); each adapter's fixture asserting every
function's traits.

## Loading: intrinsics at once, extrinsics on demand

Intrinsics are light and always projected: the viewer's panel lists a node's traits and roll-up under the intrinsics'
name, before any extrinsic namespace, and its filter offers every trait key from the first draw.

Extrinsic layers the view did not preload are asked of `egraph serve`, a door over one graph:

```text
egraph serve --graph G --view V [--doc annotation.json …] [--host 127.0.0.1] [--port 45176]   # 0: any free port
             [--strategy JSON] [--root TREE] [--annotators annotators.toml] [--jobs DIR]
GET /projection                                   # byte for byte what `egraph project` writes
GET /annotations?node=<id>&depth=node|subtree&ns=<a,b>
    → { "node": id, "layers": { id: { ns: { key: value } } }, "rollups": { id: { ns: { key: value } } } }
GET /load?node=<id>&depth=node|subtree
    → { "nodes": n, "levels": [n0, n1, …], "bytes": b }
GET /slice?node=<id>&depth=node|subtree
    → { "node": id, "nodes": [graph/0.1 node, …], "edges": [graph/0.1 edge, …] }
```

- `depth=node` answers the node's own layers and its roll-up; `subtree` those of every node under it, so a preloaded
  subtree needs no further request. Roll-ups cover every declared namespace, preloaded or not. `ns` keeps only the
  named ones (all when absent).
- With `--root <dir>` the same door answers `GET /content`: the literal text a node stands for ([13-CONTENT](13-CONTENT.md)).
- `/load` says what a node, or its subtree, weighs before anything runs, so a caller can size batches and choose inline
  or async: `nodes` the count, `levels` the nodes per containment level (level 0 is the node), `bytes` the sum of
  `source.range.end - start` over those nodes. A whole-file node (a `uri`, no range) counts no bytes: the file's size is
  the content crate's business, and its functions' ranges already count the text. `kernel::lookup::Lookup::load`
  answers from tables built once with the index (O(n)), in O(levels · log n) per ask: it never walks the subtree.
  Gate: `crates/kernel/src/load/tests.rs` (against a naive walk, every node), `tests/integration/tests/cli/serve.rs`.
- `/slice` is the structure of a slice, for an exporter: the nodes `depth` reaches (the node first, depth first), as the
  graph holds them, and the edges whose two ends are both among them, in the graph's order
  (`kernel::lookup::Lookup::cut`, one pass over the edges). Layers and content are their own asks.
  Gate: `crates/kernel/src/lookup/tests.rs`, `tests/integration/tests/cli/serve.rs`.
- Refusals are the core's codes: `unknown-node` (404), `undeclared-namespace` and a malformed query (400).

### Work on demand

With `--annotators` the door loads the registry (its stdio annotators) and the file's `[tuning]`; with `--jobs DIR` it
keeps async asks as jobs (`DIR/jobs/<id>`, the store of `10-ENGINE.md`). Every refusal is `{code, message}`.

```text
POST /annotate?node=<id>&depth=node|subtree&ns=<annotator>[&async=true]
    inline → the annotation/0.1 document of that run                 async → 202 { "job": id, "status": {state, progress, pid, …} }
GET  /content?node=<id>&depth=node|subtree[&async=true]             (needs --root)
    inline → { node, content }                                       async → 202, the same shape
GET  /annotators                                                    → { annotators: [{name, scope, cascade, content}], jobs }
                                                                    what the door can run (never a source-scope one), and whether it keeps jobs; empty without --annotators
GET    /jobs/<id>            → the status: state queued|running|done|failed|cancelled, progress 0..1, pid
GET    /jobs/<id>/result     → the document of an annotator job, or `{ node, content }` of a content job
DELETE /jobs/<id>            → cancel: the worker is signalled by pid and kills its annotator; ends `cancelled`, nothing left running
```

- Every answer carries `Access-Control-Allow-Origin: *`, and a preflight `OPTIONS` on any path answers `204` with
  `Allow-Methods: GET, POST, DELETE` and `Allow-Headers: content-type`, so a viewer served elsewhere can `POST` and `DELETE`.
- `ns` names the annotator by its namespace; it runs over the slice the node and depth cut, whatever its scope (node,
  partition or graph) and its mode (`direct` or `job`). A `cascade` annotator runs bottom-up and each parent sees only
  its direct children. Source-scope annotators read files beside the parse: they have nothing to read in a finished graph
  (`source-scope`, 400).
- **Inline or job is the caller's, the limit the door's.** `async=true` always answers a job id (202), even for one node.
  Without it the door runs inline, but a load above the tuning's `inline_limit` nodes (the `nodes` of `/load`) is refused
  `too-large` (413), for `/content` too. An inline run is not a job: nothing is kept.
- An async ask is one detached worker process per job (`egraph jobs work`), the annotator started again from its
  `annotators.toml` entry; a job survives the door, and the same ask is the same job (its id hashes manifest, graph
  digest, scope, node and depth). Inline and async runs of the same ask give byte-identical documents: both are the
  document pretty-printed with a trailing newline. A run that failed still answers 200 inline; the failure is in the
  document's `errors`, as in a job that ends `failed` with its result kept.
- **A content job's result** is a sibling file, `content.json`, holding exactly what inline `/content` answers. Content
  is not an annotation (merging a file's text into a graph is not what anyone wants), and a content job has no
  namespace to write; it lists as `egraph.content` and `/jobs/<id>/result` picks the file by the job's kind.
- The worker reads the graph from a file: the one given to `--graph`, or, when `--doc`s were merged first, a copy
  (`DIR/graphs/<sha256>.json`) so the annotator sees the same layers the door does.
- Codes: `too-large` 413, `unknown-annotator` 404, `no-annotators` 404 (no `--annotators`), `no-jobs` 404 (async, or
  `/jobs`, without `--jobs`: there is no hidden default directory), `no-root` 404, `unknown-job` 404, `not-ready` 409 (a
  result asked of a job that has not ended), `source-scope` 400.

Gate: `tests/integration/tests/cli/work.rs` (`/annotators`, the preflight, a live door, a stdio cascade probe `tests/resources/annotators/tally.py`, real
workers).
- The graph is validated and indexed once (`kernel::lookup::Lookup`); a request walks only the subtree asked.
  Answers are open to any origin: the door is local, the viewer is served elsewhere.
- The renderer takes `door` (the door's URL: a selected container, unit or element is asked for once, then cached)
  and `under` (graph ids whose subtrees are asked as soon as the projection is drawn). What arrives lands on the
  projection's items, so panel and filter read it as their own; `data-egraph-lazy` reads `loading`, `ready` or
  `failed`. The demo: `?door=<url>&under=<id,…>`.

Gate: `crates/kernel/src/lookup/tests.rs`, `tests/integration/tests/cli/serve.rs` (a live door over HTTP), `renderer/tests/lazy.test.js`,
`renderer/tests/intrinsics.test.js`, and `tests/acceptance/lazy.spec.mjs` (traits, a click, a preloaded parent, a
dead door) in `make acceptance`.
