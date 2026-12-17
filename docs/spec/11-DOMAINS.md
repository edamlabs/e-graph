# The domain standard

Every domain crate follows this layout. It is normative: each rule below names the gate that enforces it, and a
domain that breaks one fails `make law` or `make deny` before it can merge. The engine contract a domain implements
is in [10-ENGINE](10-ENGINE.md); this document is where its pieces live and what may see what.

## Crate layers

```
crates/core            egraph-core     the graph algorithms; reads graph.json + view.json, writes projection.json
crates/engine          egraph-engine   trait Domain + the generic runner run(): walk, parallel parse, emit; the annotator door
crates/content         egraph-content  the literal content of a node: locators resolved by uri scheme, hash checked
crates/jobs            egraph-jobs     annotator jobs: ids, store, worker, async Jobs (tokio; a plain scan never links it)
crates/domains/<name>  egraph-<name>   one domain: its facts, adapters, model, rules, view, bank
crates/cli             egraph-cli      the only crate that names every domain
crates/wasm            egraph-wasm     the core for the viewer
```

| Crate | May depend on (egraph crates) |
| --- | --- |
| `egraph-core` | none |
| `egraph-engine` | `egraph-core` |
| `egraph-content` | `egraph-core` |
| `egraph-jobs` | `egraph-core`, `egraph-engine` |
| `crates/domains/*` | `egraph-core`, `egraph-engine` — never another domain |
| `egraph-wasm` | `egraph-core` |
| `egraph-cli` | any |

A parser or any other library that serves one domain is a dependency of that domain alone: `deny.toml` lists it
under `bans` with the domain crate as its only wrapper.

Gate: e-law `natures.crate-depends` over the `Cargo.toml` manifests (a glob, so a new `crates/domains/*` is covered without
editing it); cargo-deny `bans.wrappers` for domain-only libraries.

## Modules of a domain crate

Same names in every domain; the path is the name.

| Module | Required | Holds |
| --- | --- | --- |
| `lib` | yes | The module declarations and the domain's public surface. Nothing else. |
| `engine` | yes | The domain's `impl Domain`: the only module that composes the others. |
| `facts` | yes | Values: what parsing one source returns. The only thing the model reads from a parse. |
| `model` | yes | Facts grouped into containers, units and elements; relations resolved; node `traits` and the graph's `intrinsics` (`12-INTRINSICS.md`). |
| `view` | yes | The domain's `view.json`: roles, ordering relation, metrics, theme. |
| `bank` | yes | Every literal that means something: globs, markers, labels, metric keys, grammar node kinds. |
| `adapters` | when the domain has entity kinds | The entity trait(s) and their registry; one file per entity kind. |
| `rules` | when the domain emits findings | One file per rule family; each rule reads the model and returns signals. Opt-in rules read a configuration (`rules/config.rs`: Archify's shape, `egraph scan --config`). |

No `infra/`, `core/`, `common/`, `utils/` or `ops/` inside a domain: the generic mechanism is `egraph-engine`, the
algorithms are `egraph-core`.

Gate: e-law `ost.crate-required` (the required set present) and `ost.crate-modules` (nothing outside the set).

## Splitting a module

A module stays one file until it passes 500 lines or holds more than one entity. Then it becomes `name.rs` — the
contract: traits, shared values, the registry — beside `name/`, one file per entity (`adapters.rs` + `adapters/go.rs`,
`bank.rs` + `bank/go.rs`). An entity that itself outgrows the measure splits the same way (`adapters/rust.rs` +
`adapters/rust/{parse,scope,cfg}.rs`). Never `mod.rs`.

Gate: e-law `stratify.crate-module-lines` (500), `stratify.bank-parts` (no inline `mod` blocks in `bank.rs`) and the `mod.rs` ban.

## What each module may import

Inside a domain crate, besides the crate's own submodules of the same module:

| Module | May import |
| --- | --- |
| `facts` | nothing |
| `bank` | nothing |
| `adapters` | `facts`, `bank` |
| `model` | `adapters`, `facts`, `bank` |
| `rules` | `model`, `facts`, `bank` |
| `view` | `bank` |
| `engine` | everything |

An adapter never reads the model: what it needs from the walk (the file tree, the manifests, each file's kind)
arrives through the adapter contract's own values. Every module may import `egraph-core`'s and `egraph-engine`'s
public types.

Gate: e-law `natures.crate-imports`.

## Tests

`crates/domains/<name>/tests/`: one file per entity kind (its parser on fixtures), `engine.rs` (the model and the
emitted documents), `repos.rs` (`#[ignore]`d rows against the downloaded repositories, run by `make parity`). The
registry of repositories is `tests/integration/repos.json`; checkouts live under `tests/resources/repos/`
(git-ignored, `make fetch`).

## Adding a domain

1. `crates/domains/<name>/` with the required modules; `egraph-<name>` in the workspace `Cargo.toml`.
2. `facts` first, then `model` and `view`, test-first in `tests/engine.rs`.
3. `engine.rs`: `impl Domain`. Neither the core nor the renderer changes: the domain speaks `graph/0.1` and `view/0.1`.
4. One subcommand row in `egraph-cli`.
5. Its libraries in `deny.toml` with the domain as sole wrapper.

## Adding an entity kind

One file under `adapters/`, its `bank/` file when it has literals, one registry row in `adapters.rs`, its test file,
its repository row. Anything more is named in the change and justified.

## Adding a rule

One file under `rules/` for its family, its thresholds in `bank`, its test in `tests/`, its finding code listed in
the domain's section of [10-ENGINE](10-ENGINE.md).

## Where the gates live

`law.toml` declares the layout: one `[layout.<name>]` per crate glob (`crates`, `depends`, and for domains
`modules`, `required`, `[layout.domains.imports]`). The rules come from the catalog `rust/eager`, tracked at
`.law/catalog/rust/eager/` (e-law ≥ 0.14.0, pinned in CI). Changing the standard means changing that table and this
document in the same commit; a new edge is a decision of the table, written there first.
