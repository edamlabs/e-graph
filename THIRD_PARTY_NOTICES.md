# Third-party notices

## Archify — Atlas 3D view (MIT)

Source: <https://github.com/tt-a1i/archify> at commit `694919b8b402137380e97b4f65f0f9ae244cf622`,
module `archify/modules/code-analysis/` (its own `LICENSE`, MIT).

Used by:
- `tests/acceptance/oracle/vendor/atlas3d.js` — `overlay/client/atlas3d.js`, vendored verbatim, never shipped; it runs the oracle.
- Every renderer file that derives from `atlas3d.js` or `atlas3d.css` carries a header saying so.
- `crates/kernel` reimplements the `dependency-layers` method from its description; no code is translated.

```
MIT License

Copyright (c) 2026 theshyfan

Portions of this software were first developed as a proposed subsystem of
Archify (https://github.com/tt-a1i/archify, MIT) in pull request #352 and
include contributions by tt-a1i. See NOTICE.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Django (BSD-3-Clause)

`tests/resources/domains/code/archify/django/` is Archify's analysis (`code-analysis prepare --language py`, Archify @ 694919b, its
`build-data.mjs`) of [django/django](https://github.com/django/django) at `7045038d1c888baf7efa694770e04b04fbfbce6b`:
module, file and function names, sizes, imports and findings, no source text. Django is BSD-3-Clause, Copyright (c)
Django Software Foundation and individual contributors. Test data only.

## gin, gson, hono

`tests/resources/domains/code/archify/{gin,gson,hono}/` are Archify's analyses, made the same way, of
[gin-gonic/gin](https://github.com/gin-gonic/gin) at `c46982bef4e631cd6e8af239a581325625c73dcc` (MIT),
[google/gson](https://github.com/google/gson) at `e44a74aa314719656369f5f6773fe0d358f8a8cd` (Apache-2.0) and
[honojs/hono](https://github.com/honojs/hono) at `aa9467bcdbb4fc82e2b94c12d6d7cf2692c432d6` (MIT): names, sizes,
imports and findings, no source text. Test data only. The source checkouts of every registry repository, including
redis and nlohmann/json, are downloaded by `make fetch` into a git-ignored directory and never committed.

## Archify repository notice (Apache-2.0)

The datasets under `tests/resources/domains/code/archify/archify/` and `tests/resources/domains/code/archify/langchain-core/` come from
`experiments/atlas-3d/` of the same commit, which carries the repository licence, Apache-2.0
(<https://www.apache.org/licenses/LICENSE-2.0>). They are test data only. `langchain-core` is Archify's analysis of a
third-party project: [langchain-ai/langchain](https://github.com/langchain-ai/langchain) `libs/core` at `2775506` (MIT).
The repository's `NOTICE`, verbatim:

```
Archify
Copyright (c) 2026 tt-a1i (Archify)
Copyright (c) 2025 Cocoon AI

Archify is distributed under the Apache License, Version 2.0 (LICENSE),
except where a file, package manifest, or third-party notice specifies otherwise.
The separately versioned DeepSeek Harness adapter remains MIT; its bundled
Skill retains the license of the immutable source selected in release.json.

Code and contributions received under the MIT License through pre-transition
commit 82c7e0f089a02a4d514714adf37dc2061682da5f remain available under their
original terms. Previously published releases keep their existing licenses. The complete historical MIT
copyright and permission notice is preserved in LICENSE-MIT. This transition
does not revoke existing MIT grants or assert a new patent grant on behalf
of historical contributors.

Archify originated from Cocoon-AI/architecture-diagram-generator:
https://github.com/Cocoon-AI/architecture-diagram-generator

Third-party components retain their own licenses; see THIRD_PARTY_NOTICES.md
and the license files beside those components. Names and logos do not imply
official endorsement, and the software license grants no general trademark
permission.

These software licenses cover Archify's embedded runtime and templates, not
ownership of a user's authored content, business data, or source repository.
```

## three.js (MIT)

`tests/acceptance/oracle/three.mjs` reproduces the r128 formulas of `Vector3`, `Color` and `CubicBezierCurve3`.
Copyright © 2010-2026 three.js authors, <https://github.com/mrdoob/three.js>, MIT.

## jscpd — copy/paste detection (MIT)

Source: <https://github.com/kucherenko/jscpd>, crates `cpd-tokenizer` 0.1.22 and `cpd-core` 0.1.23 (the versions the
`Cargo.lock` of `jscpd` 5.4.3 resolves), MIT, Copyright (c) 2013-2024 Andrey Kucherenko.

Used by:
- `crates/domains/code` links both: the rule `redundancy/duplicate-block` tokenizes with `cpd-tokenizer` and detects
  with `cpd-core::detect`, so its tokens and clones are jscpd's own.
- `crates/domains/code/src/rules/duplicate.rs` ports the glue of `cpd-finder` 0.1.23 (`orchestrate.rs`: the file
  filters, the single-format preparation, the pool per format); no code of `cpd-finder` is linked.

## horned-owl, horned-catalog, horned-pretty-rdf (LGPL-3.0)

[phillord/horned-owl](https://github.com/phillord/horned-owl), by Phillip Lord: horned-owl 7.1.0, horned-catalog 2.0.0,
horned-pretty-rdf 2.0.4, LGPL-3.0. They reach the build through [rustdl](https://github.com/MaastrichtU-IDS/rustdl)
0.8.0 (Apache-2.0 OR MIT) under the `reason` feature, on by default, and are linked statically into the `egraph`
binary and the `egraph` wheel. They are used unmodified. Every other line of e-graph is public under MIT in this
repository, so a recipient can rebuild either artifact against a modified horned-owl: a `[patch.crates-io]` entry
naming it, then `cargo build --release -p cli` or `maturin build --release` in `crates/bindings/python`. A build with
`--no-default-features` contains none of them. The licence texts are those of the GNU LGPL 3.0 and GPL 3.0, shipped
with horned-owl's sources.

## purrdf-hash, purrdf-lex (CC-BY-4.0, ICU)

[Blackcat-Informatics/purrdf](https://github.com/Blackcat-Informatics/purrdf) 5.1.2, through purrdf-shapes (the SHACL
validator). Their code is `MIT OR Apache-2.0 OR MulanPSL-2.0`. purrdf-hash and purrdf-lex carry the EFF word list
under CC-BY-4.0 (Electronic Frontier Foundation); purrdf-lex also carries the GB18030 table under the ICU and
Unicode-DFS-2016 licences (Unicode, Inc.). Their notices are in each crate's `licenses/` directory.
