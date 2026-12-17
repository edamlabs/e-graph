//! The script adapter (JavaScript and TypeScript): Archify's function, measure, import and module rules, one case each.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use egraph_code::adapters::script::Script;
use egraph_code::adapters::{Language, Tree};
use egraph_code::facts::{Callable, Facts, Flags, Import, Kind, Run, Traits, Visibility};
use egraph_engine::Source;

fn source(path: &str, text: &str) -> Source {
    Source {
        path: path.to_owned(),
        text: text.to_owned(),
    }
}

fn parse(text: &str) -> Facts {
    Script.parse(&source("m.ts", text))
}

fn names(text: &str) -> Vec<(String, u32, u32)> {
    parse(text)
        .functions
        .into_iter()
        .map(|f| (f.name, f.line, f.end))
        .collect()
}

fn measure(text: &str) -> (u32, u32) {
    let facts = parse(text);
    (facts.functions[0].complexity, facts.functions[0].nesting)
}

fn named(found: &[(String, u32, u32)]) -> Vec<&str> {
    found.iter().map(|(name, ..)| name.as_str()).collect()
}

#[test]
fn a_function_is_named_by_itself_or_by_what_binds_it() {
    let found = names(
        "function a() {}\nconst b = () => 1\nconst c = function () {}\nconst d = function e() {}\nlet f\nf = () => 2\nx.g = () => 3\nexport default function () {}\n",
    );
    assert_eq!(named(&found), ["a", "b", "c", "e", "f", "x.g", "default"]);
}

#[test]
fn a_binding_is_seen_through_parentheses_and_type_assertions() {
    let found = names("const a = (() => 1) as Fn\nconst b = (function () {}) satisfies Fn\nconst c = <Fn>(() => 2)\n");
    assert_eq!(named(&found), ["a", "b", "c"]);
}

#[test]
fn a_class_prefixes_its_members_and_accessors_say_which() {
    let found = names(
        "class A {\n  constructor() {}\n  m() {}\n  get v() { return 1 }\n  set v(x) {}\n  static s() {}\n  f = () => 0\n  #p() {}\n  ['k']() {}\n  o(): void\n}\nconst B = class {\n  n() {}\n}\n",
    );
    assert_eq!(
        named(&found),
        [
            "A.constructor",
            "A.m",
            "A.get v",
            "A.set v",
            "A.s",
            "A.f",
            "A.#p",
            "A.['k']",
            "B.n"
        ]
    );
}

#[test]
fn a_bound_object_prefixes_its_methods_and_nested_names_say_where_they_live() {
    let found = names(
        "const o = {\n  m() {},\n  p: () => 1,\n  inner: { q() {} },\n}\nfunction outer() {\n  function inside() {}\n  const k = () => 0\n}\nexport default {\n  fetch: async () => 1,\n}\n",
    );
    assert_eq!(
        named(&found),
        [
            "o.m",
            "o.p",
            "o.inner.q",
            "outer",
            "outer.<locals>.inside",
            "outer.<locals>.k",
            "default.fetch"
        ]
    );
}

#[test]
fn lines_run_from_the_first_token_to_the_closing_one() {
    let found = names(
        "\n// c\nexport async function a() {\n  return 1\n}\n\nclass A {\n  @d()\n  m() {\n  }\n}\nconst f = () =>\n  2\n",
    );
    assert_eq!(
        found,
        [
            ("a".to_owned(), 3, 5),
            ("A.m".to_owned(), 8, 10),
            ("f".to_owned(), 12, 13)
        ]
    );
}

#[test]
fn an_anonymous_callback_at_module_scope_is_named_after_its_call() {
    let found = names(
        "app.get('/', () => 1)\napp.get('/', () => 2)\nserver.on(\"request\", function () {})\nrun(() => 3)\nfoo(1, () => 4)\nx.y(z).then(() => 5)\nnew Foo(() => 6)\n;(() => 7)()\n",
    );
    assert_eq!(
        named(&found),
        [
            "<callback of app.get(\"/\")>",
            "<callback of app.get(\"/\")>#2",
            "<callback of server.on(\"request\")>",
            "<callback of run>",
            "<callback of foo(1)>",
            "<callback of x.y(…).then>",
            "<anonymous>",
            "<anonymous>#2"
        ]
    );
}

#[test]
fn an_anonymous_callback_inside_a_function_is_folded_into_it() {
    let found = names("function f(a) {\n  a.map(() => a && 1)\n  const g = () => 2\n}\n");
    assert_eq!(named(&found), ["f", "f.<locals>.g"]);
    assert_eq!(
        measure("function f(a) {\n  a.map(() => a && 1)\n  const g = () => a || 2\n}\n"),
        (2, 0)
    );
}

#[test]
fn a_body_is_needed_and_a_class_is_not_the_functions_own() {
    let found = names(
        "function a(): void\nfunction a(x?: number) {}\ndeclare function b(): void\nabstract class C { abstract m(): void }\n",
    );
    assert_eq!(named(&found), ["a"]);
    assert_eq!(
        measure("function f(a) {\n  class K { m() { if (a) {} } }\n  if (a) {}\n}\n"),
        (2, 1)
    );
}

#[test]
fn branches_loops_handlers_cases_and_logical_operators_add_paths() {
    assert_eq!(measure("function f() {}\n"), (1, 0));
    assert_eq!(
        measure("function f(a) {\n  if (a) {} else if (a) {} else {}\n}\n"),
        (3, 1)
    );
    assert_eq!(
        measure("function f(a, b, c) {\n  return (a && b || c) ?? a\n}\n"),
        (4, 0)
    );
    assert_eq!(
        measure("function f(a) {\n  a ||= 1\n  a &&= 2\n  a ??= 3\n  return a?.b\n}\n"),
        (4, 0)
    );
    assert_eq!(
        measure(
            "function f(a) {\n  for (;;) { while (a) { do {} while (a) } }\n  for (const x in a) {}\n  for (const x of a) {}\n}\n"
        ),
        (6, 3)
    );
    assert_eq!(
        measure("function f(a) {\n  try {} catch (e) {} finally {}\n  return a ? 1 : 2\n}\n"),
        (3, 1)
    );
    assert_eq!(
        measure("function f(a) {\n  switch (a) {\n    case 1:\n    case 2: break\n    default: break\n  }\n}\n"),
        (3, 1)
    );
}

#[test]
fn an_else_if_keeps_the_depth_of_its_if_and_a_block_in_an_else_goes_deeper() {
    assert_eq!(
        measure("function f(a) {\n  if (a) {} else if (a) { if (a) {} }\n}\n"),
        (4, 2)
    );
    assert_eq!(measure("function f(a) {\n  if (a) {} else { if (a) {} }\n}\n"), (3, 2));
}

#[test]
fn lines_are_counted_by_their_terminators() {
    assert_eq!(parse("").loc, 0);
    assert_eq!(parse("a").loc, 1);
    assert_eq!(parse("a\r\nb\n").loc, 2);
    assert_eq!(parse("a\rb\r\rc").loc, 4);
    assert_eq!(parse("\n").loc, 1);
}

#[test]
fn every_way_to_depend_on_a_module_is_an_import() {
    let facts = parse(
        "import a from './a'\nimport type { T } from './t'\nimport './side'\nexport * from './all'\nexport { x } from './x'\nimport eq = require('./eq')\nconst r = require('./r')\nconst d = import('./d')\nconst o = require(name)\nimport(`./tpl`)\nimport(`./${n}`)\nfunction f() { require('./late') }\ntype Q = import('./type-only').Q\n",
    );
    let seen = facts.imports.iter().map(|i| i.module.as_str()).collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            "./a", "./t", "./side", "./all", "./x", "./eq", "./r", "./d", "./tpl", "./late"
        ]
    );
}

fn tree(files: &[&str], notes: &[(&str, &str)]) -> Tree {
    let notes = notes.iter().map(|(path, text)| source(path, text)).collect::<Vec<_>>();
    Tree::of(files.iter().copied(), &notes)
}

fn resolve(specifier: &str, from: &str, files: &[&str], notes: &[(&str, &str)]) -> Vec<String> {
    let import = Import {
        module: specifier.to_owned(),
        ..Import::default()
    };
    let facts = Facts {
        imports: vec![import],
        ..Facts::default()
    };
    Script
        .scope(&tree(files, notes), &[])
        .resolve(&facts, from)
        .into_iter()
        .map(|link| link.to)
        .collect()
}

#[test]
fn a_relative_specifier_finds_its_file_by_extension_substitution_and_probing() {
    let files = [
        "src/a.ts",
        "src/b.tsx",
        "src/c.js",
        "src/d.mts",
        "src/e.cts",
        "src/f.jsx",
        "x.ts",
    ];
    let go = |s: &str| resolve(s, "src/m.ts", &files, &[]);
    assert_eq!(go("./a"), ["src/a.ts"]);
    assert_eq!(go("./a.ts"), ["src/a.ts"]);
    assert_eq!(go("./a.js"), ["src/a.ts"]);
    assert_eq!(go("./b"), ["src/b.tsx"]);
    assert_eq!(go("./b.js"), ["src/b.tsx"]);
    assert_eq!(go("./c"), ["src/c.js"]);
    assert_eq!(go("./c.js"), ["src/c.js"]);
    assert_eq!(go("./d.mjs"), ["src/d.mts"]);
    assert_eq!(go("./e.cjs"), ["src/e.cts"]);
    assert_eq!(go("./f"), ["src/f.jsx"]);
    assert_eq!(go("../x"), ["x.ts"]);
    assert_eq!(go("./missing"), [] as [String; 0]);
}

#[test]
fn a_source_wins_over_a_script_and_a_file_over_a_directory() {
    let files = ["a.ts", "a.js", "d.ts", "d/index.ts"];
    assert_eq!(resolve("./a", "m.ts", &files, &[]), ["a.ts"]);
    assert_eq!(resolve("./d", "m.ts", &files, &[]), ["d.ts"]);
}

#[test]
fn a_directory_lands_on_its_manifest_entry_or_its_index() {
    let files = ["lib/index.ts", "pkg/src/main.ts", "pkg/index.js", "empty/readme.ts"];
    let notes = [("pkg/package.json", r#"{"main": "./src/main.js"}"#)];
    assert_eq!(resolve("./lib", "m.ts", &files, &[]), ["lib/index.ts"]);
    assert_eq!(resolve("./lib/", "m.ts", &files, &[]), ["lib/index.ts"]);
    assert_eq!(resolve("./pkg", "m.ts", &files, &notes), ["pkg/src/main.ts"]);
    assert_eq!(resolve("./pkg", "m.ts", &files, &[]), ["pkg/index.js"]);
    assert_eq!(resolve("./empty", "m.ts", &files, &[]), [] as [String; 0]);
}

#[test]
fn a_bare_specifier_resolves_only_through_the_nearest_configuration() {
    let files = ["src/app/x.ts", "src/lib/y.ts", "src/lib/z/index.ts", "other/w.ts"];
    let notes = [(
        "tsconfig.json",
        "{\n  // paths\n  \"compilerOptions\": {\n    \"baseUrl\": \"./src\",\n    \"paths\": { \"@lib/*\": [\"lib/*\"], \"~\": [\"app/x\"], },\n  }\n}\n",
    )];
    let go = |s: &str, from: &str| resolve(s, from, &files, &notes);
    assert_eq!(go("@lib/y", "other/w.ts"), ["src/lib/y.ts"]);
    assert_eq!(go("@lib/z", "other/w.ts"), ["src/lib/z/index.ts"]);
    assert_eq!(go("~", "other/w.ts"), ["src/app/x.ts"]);
    assert_eq!(go("lib/y", "other/w.ts"), ["src/lib/y.ts"]);
    assert_eq!(go("react", "other/w.ts"), [] as [String; 0]);
}

#[test]
fn a_nearer_configuration_extends_the_one_above_it() {
    let files = ["base/a.ts", "pkg/src/b.ts", "pkg/c.ts"];
    let notes = [
        (
            "base/tsconfig.json",
            r#"{"compilerOptions": {"baseUrl": ".", "paths": {"@a": ["a"]}}}"#,
        ),
        ("pkg/tsconfig.json", r#"{"extends": "../base/tsconfig.json"}"#),
        (
            "pkg/jsconfig.json",
            r##"{"compilerOptions": {"paths": {"#b": ["./src/b"]}}}"##,
        ),
    ];
    assert_eq!(resolve("@a", "pkg/c.ts", &files, &notes), ["base/a.ts"]);
    assert_eq!(resolve("#b", "pkg/c.ts", &files, &notes), [] as [String; 0]);
    assert_eq!(resolve("#b", "pkg/c.ts", &files, &notes[2..]), ["pkg/src/b.ts"]);
}

#[test]
fn a_file_is_its_own_module_only_under_a_source_root() {
    let files = [
        "adapters/ant/src/a.ts",
        "adapters/ant/src/deep/b.ts",
        "adapters/ant/src/deep/er/c.ts",
        "adapters/ant/index.ts",
        "src/helper/d.ts",
        "e.ts",
    ];
    let notes = [("adapters/ant/package.json", "{}")];
    let scope_tree = tree(&files, &notes);
    let scope = Script.scope(&scope_tree, &[]);
    let module = |path: &str| scope.module(path);
    let pair = |key: &str| Some((key.to_owned(), key.to_owned()));
    assert_eq!(module("adapters/ant/src/a.ts"), pair("adapters/ant/src"));
    assert_eq!(module("adapters/ant/src/deep/b.ts"), pair("adapters/ant/src/deep"));
    assert_eq!(module("adapters/ant/src/deep/er/c.ts"), pair("adapters/ant/src/deep"));
    assert_eq!(module("adapters/ant/index.ts"), None);
    assert_eq!(module("src/helper/d.ts"), None);
    assert_eq!(module("e.ts"), None);
}

const fn flags(kind: Kind, lazy: bool, conditional: bool, type_only: bool) -> Flags {
    Flags {
        kind,
        run: Run { lazy, conditional },
        type_only,
        implicit: false,
    }
}

fn written(path: &str, text: &str) -> Vec<(String, Flags)> {
    Script
        .parse(&source(path, text))
        .imports
        .into_iter()
        .map(|import| (import.module, import.flags))
        .collect()
}

#[test]
fn a_static_import_export_and_require_say_how_they_load() {
    assert_eq!(
        written(
            "m.ts",
            "import a from './a';\nexport * from './b';\nexport { c } from './c';\nimport d = require('./d');\nconst e = require('./e');\nimport('./f');\n"
        ),
        [
            ("./a".into(), flags(Kind::Static, false, false, false)),
            ("./b".into(), flags(Kind::Export, false, false, false)),
            ("./c".into(), flags(Kind::Export, false, false, false)),
            ("./d".into(), flags(Kind::Require, false, false, false)),
            ("./e".into(), flags(Kind::Require, false, false, false)),
            ("./f".into(), flags(Kind::Dynamic, false, false, false)),
        ]
    );
}

#[test]
fn an_import_of_types_only_loads_nothing() {
    assert_eq!(
        written(
            "m.ts",
            "import type { A } from './a';\nimport { type B, type C } from './b';\nimport { type D, E } from './c';\nimport F, { type G } from './d';\nexport type { H } from './e';\nexport type * from './f';\nexport { type I } from './g';\nimport type J = require('./h');\nimport {} from './i';\n"
        )
        .into_iter()
        .map(|(module, flags)| (module, flags.type_only))
        .collect::<Vec<_>>(),
        [
            ("./a".into(), true),
            ("./b".into(), true),
            ("./c".into(), false),
            ("./d".into(), false),
            ("./e".into(), true),
            ("./f".into(), true),
            ("./g".into(), true),
            ("./h".into(), true),
            ("./i".into(), false),
        ]
    );
}

#[test]
fn a_declaration_file_holds_only_types() {
    assert_eq!(
        written("m.d.ts", "import { a } from './a';\n"),
        [("./a".into(), flags(Kind::Static, false, false, true))]
    );
}

#[test]
fn a_call_inside_a_function_or_an_instance_field_runs_later() {
    let loaded = written(
        "m.ts",
        "function f() { require('./a'); }\nconst g = (x = require('./b')) => import('./c');\nclass K { m() { import('./d'); } x = import('./e'); static y = import('./f'); static { import('./g'); } constructor() { require('./h'); } }\nconst o = { m() { require('./i'); } };\nrequire('./j');\n",
    );
    assert_eq!(
        loaded
            .into_iter()
            .map(|(module, flags)| (module, flags.run.lazy))
            .collect::<Vec<_>>(),
        [
            ("./a".into(), true),
            ("./b".into(), true),
            ("./c".into(), true),
            ("./d".into(), true),
            ("./e".into(), true),
            ("./f".into(), false),
            ("./g".into(), false),
            ("./h".into(), true),
            ("./i".into(), true),
            ("./j".into(), false),
        ]
    );
}

#[test]
fn a_require_behind_a_branch_a_guard_a_loop_or_a_handler_may_not_run() {
    let loaded = written(
        "m.ts",
        "if (x) require('./a'); else require('./b');\nif (require('./c')) {}\nx ? require('./d') : require('./e');\nx && require('./f');\nrequire('./g') || x;\nwhile (x) require('./h');\ndo require('./i'); while (x);\nfor (;x;) require('./j');\nfor (;;) require('./k');\nfor (const y of require('./l')) require('./m');\ntry { require('./n'); } catch (e) { require('./o'); } finally { require('./p'); }\nswitch (require('./q')) { case require('./r'): require('./s'); case x: require('./t'); default: require('./u'); }\nswitch (x) { default: require('./v'); }\nimport('./w');\nif (x) import('./y');\n",
    );
    assert_eq!(
        loaded
            .into_iter()
            .map(|(module, flags)| (module, flags.run.conditional))
            .collect::<Vec<_>>(),
        [
            ("./a".into(), true),
            ("./b".into(), true),
            ("./c".into(), false),
            ("./d".into(), true),
            ("./e".into(), true),
            ("./f".into(), true),
            ("./g".into(), false),
            ("./h".into(), true),
            ("./i".into(), false),
            ("./j".into(), true),
            ("./k".into(), false),
            ("./l".into(), false),
            ("./m".into(), true),
            ("./n".into(), false),
            ("./o".into(), true),
            ("./p".into(), false),
            ("./q".into(), false),
            ("./r".into(), false),
            ("./s".into(), true),
            ("./t".into(), true),
            ("./u".into(), true),
            ("./v".into(), false),
            ("./w".into(), false),
            ("./y".into(), false),
        ]
    );
}

fn traits_of(path: &str, text: &str) -> Vec<(String, Traits)> {
    Script
        .parse(&source(path, text))
        .functions
        .into_iter()
        .map(|f| (f.name, f.traits))
        .collect()
}

fn expect(
    callable: Callable,
    owner: Option<&str>,
    visibility: Option<Visibility>,
    asynchronous: bool,
    decorators: &[&str],
) -> Traits {
    Traits {
        callable,
        owner: owner.map(str::to_owned),
        visibility,
        asynchronous,
        test: false,
        entry: false,
        decorators: decorators.iter().map(|d| (*d).to_owned()).collect(),
    }
}

#[test]
fn a_typescript_function_says_what_it_is_where_it_stands_and_who_may_call_it() {
    use Callable::{Function, Method, Nested};
    use Visibility::{Internal, Private, Public};
    let found = traits_of(
        "m.ts",
        "export function pub() {}\nfunction hidden() {}\nexport async function af() {}\nexport default function () {}\n\
         export const arrow = async () => 1\nconst local = () => 2\nconst viaClause = () => 3\nexport { viaClause as other }\n\
         function outer() { const inner = () => 1; function deep() {} }\n\
         class A {\n  constructor() {}\n  m() {}\n  private p() {}\n  protected q() {}\n  public r() {}\n  #h() {}\n  get v() { return 1 }\n  set v(x) {}\n  static async s() {}\n  f = () => 0\n  private g = async () => 1\n  @a.b @Component({ x: 1 }) @a.b @Component() d() {}\n}\n\
         const B = class { n() {} }\n\
         use(class { z() {} })\n\
         function holder() { class L { m() {} } }\n\
         const o = { om() {} }\n",
    );
    let public = Some(Public);
    let expected = vec![
        ("pub", expect(Function, None, public, false, &[])),
        ("hidden", expect(Function, None, Some(Private), false, &[])),
        ("af", expect(Function, None, public, true, &[])),
        ("default", expect(Function, None, public, false, &[])),
        ("arrow", expect(Function, None, public, true, &[])),
        ("local", expect(Function, None, Some(Private), false, &[])),
        ("viaClause", expect(Function, None, public, false, &[])),
        ("outer", expect(Function, None, Some(Private), false, &[])),
        ("outer.<locals>.inner", expect(Nested, None, None, false, &[])),
        ("outer.<locals>.deep", expect(Nested, None, None, false, &[])),
        ("A.constructor", expect(Method, Some("A"), public, false, &[])),
        ("A.m", expect(Method, Some("A"), public, false, &[])),
        ("A.p", expect(Method, Some("A"), Some(Private), false, &[])),
        ("A.q", expect(Method, Some("A"), Some(Internal), false, &[])),
        ("A.r", expect(Method, Some("A"), public, false, &[])),
        ("A.#h", expect(Method, Some("A"), Some(Private), false, &[])),
        ("A.get v", expect(Method, Some("A"), public, false, &[])),
        ("A.set v", expect(Method, Some("A"), public, false, &[])),
        ("A.s", expect(Method, Some("A"), public, true, &[])),
        ("A.f", expect(Method, Some("A"), public, false, &[])),
        ("A.g", expect(Method, Some("A"), Some(Private), true, &[])),
        ("A.d", expect(Method, Some("A"), public, false, &["Component", "a.b"])),
        ("B.n", expect(Method, Some("B"), public, false, &[])),
        ("z", expect(Method, None, public, false, &[])),
        ("holder", expect(Function, None, Some(Private), false, &[])),
        ("holder.<locals>.L.m", expect(Method, Some("L"), public, false, &[])),
        ("o.om", expect(Function, None, Some(Private), false, &[])),
    ];
    let expected: Vec<(String, Traits)> = expected.into_iter().map(|(n, t)| (n.to_owned(), t)).collect();
    assert_eq!(found, expected);
}

#[test]
fn a_javascript_function_reads_the_same_without_types() {
    use Callable::{Function, Method, Nested};
    use Visibility::{Private, Public};
    let found = traits_of(
        "m.js",
        "export default async function () { const k = function () {} }\nmodule.exports = { f() {} }\nexports.g = () => 1\n\
         class C { #x() {} static m() {} async *gen() {} }\nexport const h = function () {}\n",
    );
    let public = Some(Public);
    let expected = vec![
        ("default", expect(Function, None, public, true, &[])),
        ("default.<locals>.k", expect(Nested, None, None, false, &[])),
        ("exports.f", expect(Function, None, Some(Private), false, &[])),
        ("exports.g", expect(Function, None, Some(Private), false, &[])),
        ("C.#x", expect(Method, Some("C"), Some(Private), false, &[])),
        ("C.m", expect(Method, Some("C"), public, false, &[])),
        ("C.gen", expect(Method, Some("C"), public, true, &[])),
        ("h", expect(Function, None, public, false, &[])),
    ];
    let expected: Vec<(String, Traits)> = expected.into_iter().map(|(n, t)| (n.to_owned(), t)).collect();
    assert_eq!(found, expected);
}
