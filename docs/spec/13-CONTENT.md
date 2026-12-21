# Content: a node reaches the literal text it stands for, lazily

The graph says what things are and how they relate; it does not carry what they say. A node that stands for text
carries a **locator** instead, and the text is read when someone asks. Embedding it would multiply the graph by two to
four and the projection never needs it.

## The locator

`source` of a node (graph/0.1, additive; the core keeps it opaque and copies it as is):

```json
{ "uri": "src/lib.rs", "range": { "line": 42, "start": 1043, "end": 1190 } }          // a function
{ "uri": "src/lib.rs", "hash": "e3b0c442…" }                                           // the file it lies in
```

| Field | Meaning |
| --- | --- |
| `uri` | Where the bytes are. A path is a file under the root the door is given; `scheme://rest` names another port. |
| `range.start`, `range.end` | Half-open byte offsets into the file's bytes. Absent for a node that is the whole file, and for a file whose bytes are not UTF-8 (the text the parser saw replaced some, so its offsets would lie). |
| `range.line` | 1-based line of the node's header, for people. Never read back. |
| `hash` | Hex SHA-256 of the file's bytes when the scan read them: one per file, on the file's node (the one with that `uri` and no `range`). A function carries none: it is checked against its file's. Absent everywhere means no check. |

The code domain writes it for every file (`uri`, `hash`: the whole file, no range) and function (`uri`, `range`) of
the seven adapters. A function spans from its header (visibility, `async`, decorators where the parser
counts them) to the end of its body; the range of a Rust function is converted from the parser's line and char
column to bytes. `make parity` holds it against every pinned repository: each function's slice is UTF-8 bytes of the
file and each file's digest is its bytes'.

## The resolver

`content` (depends on `kernel` only). A **port** per uri scheme (`Port::read(path) -> Option<bytes>`); the
file port is rooted at a directory and refuses what lies outside it (`..`, absolute paths, symlinks out).

```text
Resolver::new().with("file", FilePort::rooted(dir)?).resolve(&lookup, &[ids], Depth::Node | Depth::Subtree)
    -> { id: Text { uri, start, end, text } | Refusal { uri, state: "stale" | "missing" } }
```

- Nodes are grouped by uri: each file is opened once per request, whatever number of nodes of it are asked for.
- `stale`: the file's digest is not the one its node names, or the range no longer cuts valid UTF-8. A function's
  digest is found by its uri, in one pass over the graph's nodes, only when a requested node has none of its own.
  The text of a stale node is never returned. `missing`: no port serves the scheme, or the file cannot be read or lies
  outside the root.
- A node without a locator is absent from the answer. A file node answers the whole text (lossy where not UTF-8).
- Gate: `tests/integration/tests/content/resolver.rs`.

## The door

`egraph serve ... --root <dir>` adds:

```text
GET /content?node=<id>&depth=node|subtree
    → { "node": id, "content": { id: { "uri", "start", "end", "text" } | { "uri", "state": "stale" | "missing" } } }
```

- `unknown-node` (404) like `/annotations`; `no-root` (404) when the door was started without `--root`; a malformed
  query is a 400. Reads run in `spawn_blocking`. Answers are open to any origin.
- `depth=subtree` of a container answers every file and function below it: a file's text and its functions' repeat
  each other, so ask a subtree where it is small.
- Gate: `tests/integration/tests/cli/serve.rs` (a live process over HTTP: text equals the file's bytes at the range; an edited
  file answers `stale`, a removed one `missing`).

## The viewer

`createRenderer(host, projection, { door })`: selecting a node whose item carries `source.uri` asks `/content` once
(cached on the item as `content`), and the panel shows the text in a `<pre>` block under the source, as text (never
markup), cut at `config.content.maxChars` (12 000) with the cut said in the heading. `stale` and `missing` are said in
words. `data-egraph-content` on the root reads `loading`, `ready` or `failed`.

Work over a subtree is the same door's (`12-INTRINSICS.md`, Work on demand): when `/annotators` lists annotators, a
selected node's panel shows each one with "run on subtree". The viewer sizes the subtree (`/load`, the node count is
shown), submits `POST /annotate?…&async=true`, polls `/jobs/<id>` into a progress bar, offers cancel (`DELETE`), and on
`done` lands the `/jobs/<id>/result` document on the drawn nodes as one more namespace, through the path the lazy layers
take (panel, filter). A failure is said in the door's own words. `data-egraph-job` on the root reads `running`, `done`,
`failed` or `cancelled`.

Gate: `renderer/tests/lazy.test.js`, `renderer/tests/content.test.js`, `renderer/tests/work.test.js`,
`tests/acceptance/lazy.spec.mjs`, `tests/acceptance/work.spec.mjs`.

## Annotators

An annotator asks in its manifest, `content: "node"`, and the scan hands each node its text in the input, sliced from
the sources the parse already holds — no second read, no port (`10-ENGINE.md`, Annotators). A job reads a finished
graph, so it resolves through this crate: `Resolver::resolve_files` reads each file of its slice once from the job's
`root` (`FilePort`), checks it against the digest of its file node and fills the engine's `Texts`; a stale or missing
file gives its nodes none and a `refused` record in the job's document (`10-ENGINE.md`, Jobs).
Both SDKs carry it: `Declare::content` and `NodeView.content` in Rust, `content = Content.NODE` and `NodeInput.content`
in Python.

Gate: `tests/integration/tests/engine/annotate.rs`, `tests/integration/tests/code/locator.rs` (every language),
`tests/integration/tests/sdk/typed.rs`, `sdk/python/tests/integration/sdk/test_stdio.py`.
