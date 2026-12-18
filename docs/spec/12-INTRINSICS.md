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
  "intrinsics": { "name": "code", "version": "1", "provenance": "egraph-code@0.1.0",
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

Gate: the core's `intrinsics` tests (`crates/core/tests/intrinsics.rs`); each adapter's fixture asserting every
function's traits.

## Loading: intrinsics at once, extrinsics on demand

Intrinsics are light and always projected: the viewer's panel lists a node's traits and roll-up under the intrinsics'
name, before any extrinsic namespace, and its filter offers every trait key from the first draw.

Extrinsic layers the view did not preload are asked of `egraph serve`, a door over one graph:

```text
egraph serve --graph G --view V [--doc annotation.json …] [--host 127.0.0.1] [--port 45176]   # 0: any free port
GET /projection                                   # byte for byte what `egraph project` writes
GET /annotations?node=<id>&depth=node|subtree&ns=<a,b>
    → { "node": id, "layers": { id: { ns: { key: value } } }, "rollups": { id: { ns: { key: value } } } }
GET /load?node=<id>&depth=node|subtree
    → { "nodes": n, "levels": [n0, n1, …], "bytes": b }
```

- `depth=node` answers the node's own layers and its roll-up; `subtree` those of every node under it, so a preloaded
  subtree needs no further request. Roll-ups cover every declared namespace, preloaded or not. `ns` keeps only the
  named ones (all when absent).
- With `--root <dir>` the same door answers `GET /content`: the literal text a node stands for ([13-CONTENT](13-CONTENT.md)).
- `/load` says what a node, or its subtree, weighs before anything runs, so a caller can size batches and choose inline
  or async: `nodes` the count, `levels` the nodes per containment level (level 0 is the node), `bytes` the sum of
  `source.range.end - start` over those nodes. A whole-file node (a `uri`, no range) counts no bytes: the file's size is
  the content crate's business, and its functions' ranges already count the text. `egraph_core::lookup::Lookup::load`
  answers from tables built once with the index (O(n)), in O(levels · log n) per ask: it never walks the subtree.
  Gate: `crates/core/tests/load.rs` (against a naive walk, every node), `crates/cli/tests/serve.rs`.
- Refusals are the core's codes: `unknown-node` (404), `undeclared-namespace` and a malformed query (400).
- The graph is validated and indexed once (`egraph_core::lookup::Lookup`); a request walks only the subtree asked.
  Answers are open to any origin: the door is local, the viewer is served elsewhere.
- The renderer takes `door` (the door's URL: a selected container, unit or element is asked for once, then cached)
  and `under` (graph ids whose subtrees are asked as soon as the projection is drawn). What arrives lands on the
  projection's items, so panel and filter read it as their own; `data-egraph-lazy` reads `loading`, `ready` or
  `failed`. The demo: `?door=<url>&under=<id,…>`.

Gate: `crates/core/tests/lookup.rs`, `crates/cli/tests/serve.rs` (a live door over HTTP), `renderer/tests/lazy.test.js`,
`renderer/tests/intrinsics.test.js`, and `tests/integration/lazy.spec.mjs` (traits, a click, a preloaded parent, a
dead door) in `make acceptance`.
