//! The Rust adapter: Archify's function, measure, cfg, target and `use` rules, one case each.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use egraph_code::adapters::rust::Rust;
use egraph_code::adapters::{Entry, Language, Tree};
use egraph_code::facts::rust::Origin;
use egraph_code::facts::{Callable, Extra, Facts, Traits, Visibility};
use egraph_engine::Source;

fn source(path: &str, text: &str) -> Source {
    Source {
        path: path.to_owned(),
        text: text.to_owned(),
    }
}

fn parse_at(path: &str, text: &str) -> Facts {
    Rust.parse(&source(path, text))
}

fn parse(text: &str) -> Facts {
    parse_at("src/lib.rs", text)
}

fn functions(text: &str) -> Vec<(String, u32, u32)> {
    parse(text)
        .functions
        .iter()
        .map(|f| (f.name.clone(), f.line, f.end))
        .collect()
}

fn measure(text: &str) -> (u32, u32) {
    let facts = parse(text);
    (facts.functions[0].complexity, facts.functions[0].nesting)
}

#[test]
fn names_follow_the_module_the_file_has_and_the_type_the_impl_names() {
    let text = "pub fn a() {}\nmod m {\n    fn b() {}\n}\nimpl<'a> W<'a> {\n    fn c(&self) {}\n}\ntrait T {\n    fn d() {}\n    fn e();\n}\n";
    let names = parse(text).functions.into_iter().map(|f| f.name).collect::<Vec<_>>();
    assert_eq!(names, ["a", "m::b", "::W < 'a >::c", "T::d"]);
    let names = parse_at("src/net/http.rs", "fn f() {}\nimpl S { fn g() {} }\n")
        .functions
        .into_iter()
        .map(|f| f.name)
        .collect::<Vec<_>>();
    assert_eq!(names, ["net::http::f", "net::http::S::g"]);
    assert_eq!(parse_at("src/net/mod.rs", "fn f() {}").functions[0].name, "net::f");
    assert_eq!(parse_at("src/bin/tool.rs", "fn f() {}").functions[0].name, "f");
    assert_eq!(parse_at("src/bin/tool/main.rs", "fn f() {}").functions[0].name, "f");
    assert_eq!(
        parse_at("src/bin/tool/util.rs", "fn f() {}").functions[0].name,
        "util::f"
    );
}

#[test]
fn a_function_spans_from_its_visibility_or_signature_to_the_end_of_its_block() {
    let text = "#[inline]\npub(crate)\nfn a() {\n}\n\nasync\nfn b() -> u8 {\n    1\n}\n";
    assert_eq!(functions(text), [("a".to_owned(), 2, 4), ("b".to_owned(), 6, 9)]);
}

#[test]
fn closures_nested_functions_and_bodiless_trait_methods_are_not_functions() {
    let facts = parse(
        "fn f() {\n    let g = |x| x;\n    fn inner() {}\n}\ntrait T { fn m(&self); }\nextern \"C\" { fn x(); }\n",
    );
    assert_eq!(facts.functions.len(), 1);
}

#[test]
fn branches_loops_arms_and_boolean_operators_add_paths() {
    assert_eq!(measure("fn f() {}"), (1, 0));
    assert_eq!(measure("fn f(a: bool) { if a { } else if a { } else { } }"), (3, 2));
    assert_eq!(
        measure("fn f(a: u8) { for x in 0..a { while x > 1 { loop { break; } } } }"),
        (4, 3)
    );
    assert_eq!(measure("fn f(a: bool, b: bool) -> bool { a && b || a }"), (3, 0));
    assert_eq!(
        measure("fn f(a: u8) -> u8 { match a { 1 => 1, 2 | 3 => 2, _ => 0 } }"),
        (3, 1)
    );
}

#[test]
fn a_guarded_wildcard_arm_adds_no_path_but_its_guard_does() {
    assert_eq!(
        measure("fn f(a: u8, b: bool) -> u8 { match a { _ if b && b => 1, x if b => x, _ => 0 } }"),
        (3, 1)
    );
}

#[test]
fn the_question_mark_and_closures_and_nested_functions_add_nothing() {
    assert_eq!(
        measure(
            "fn f() -> Option<u8> { let g = |a: bool| if a { 1 } else { 2 }; fn h(a: bool) { if a {} } Some(1)? ; None }"
        ),
        (1, 0)
    );
}

#[test]
fn an_item_the_profile_excludes_is_not_read_and_an_unknown_one_is_kept() {
    let text = "#[cfg(test)]\nmod tests { fn t() {} }\n#[test]\nfn unit() {}\n#[cfg(windows)]\nfn w() {}\n#[cfg(unix)]\nfn u() {}\n#[cfg(feature = \"x\")]\nfn x() {}\n#[tokio::main]\nfn k() {}\n#[cfg(all(unix, not(windows), target_os = \"linux\"))]\nfn l() {}\n#[cfg(target_os = \"macos\")]\nfn m() {}\n#[cfg_attr(test, derive(Debug))]\nfn n() {}\n";
    let names = parse(text).functions.into_iter().map(|f| f.name).collect::<Vec<_>>();
    assert_eq!(names, ["u", "x", "k", "l", "n"]);
}

#[test]
fn lines_are_split_on_any_terminator_and_the_last_adds_none() {
    assert_eq!(parse("").loc, 0);
    assert_eq!(parse("fn f() {}").loc, 1);
    assert_eq!(parse("a\r\nb\n").loc, 2);
    assert_eq!(parse("a\rb\rc").loc, 3);
}

#[test]
fn a_file_with_a_shebang_and_a_byte_order_mark_keeps_its_lines() {
    assert_eq!(
        functions("\u{feff}#!/usr/bin/env run\nfn f() {}\n"),
        [("f".to_owned(), 2, 2)]
    );
}

#[test]
fn imports_keep_their_origin_path_and_module_chain() {
    let facts =
        parse("use a::{b, c as d, self};\nuse ::e::*;\nmod x;\nmod y { use super::z; }\nfn f() { use g::h; }\n");
    let Extra::Rust(rust) = &facts.extra else {
        panic!("a Rust file carries Rust facts");
    };
    let seen = rust
        .uses
        .iter()
        .map(|i| (i.origin, i.module.as_str(), i.chain.join("::")))
        .collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            (Origin::Use, "a::b", String::new()),
            (Origin::Use, "a::c", String::new()),
            (Origin::Use, "a", String::new()),
            (Origin::Mod, "x", String::new()),
            (Origin::Use, "super::z", "y".to_owned()),
            (Origin::Body, "g::h", String::new()),
        ]
    );
}

type Files<'a> = &'a [(&'a str, &'a str)];

const WORKSPACE: &str =
    "[workspace]\nmembers = [\"crates/*\"]\n[workspace.dependencies]\nbase = { path = \"crates/base\" }\n";
const BASE: &str = "[package]\nname = \"base\"\n";
const APP: &str = "[package]\nname = \"app\"\n[dependencies]\nbase.workspace = true\n";

fn scoped<R>(files: Files, notes: Files, then: impl FnOnce(&dyn egraph_code::adapters::Scope, &[Entry]) -> R) -> R {
    let entries = files
        .iter()
        .map(|&(path, text)| (source(path, text), parse_at(path, text)))
        .collect::<Vec<Entry>>();
    let notes = notes.iter().map(|&(path, text)| source(path, text)).collect::<Vec<_>>();
    let tree = Tree::of(files.iter().map(|&(path, _)| path), &notes);
    let refs = entries.iter().collect::<Vec<_>>();
    let scope = Rust.scope(&tree, &refs);
    then(scope.as_ref(), &entries)
}

fn lands(files: Files, notes: Files, from: &str) -> Vec<String> {
    scoped(files, notes, |scope, entries| {
        let facts = &entries.iter().find(|(s, _)| s.path == from).unwrap().1;
        let mut found = scope
            .resolve(facts, from)
            .into_iter()
            .map(|link| link.to)
            .collect::<Vec<_>>();
        found.sort();
        found.dedup();
        found
    })
}

fn module(files: Files, notes: Files, path: &str) -> Option<(String, String)> {
    scoped(files, notes, |scope, _| scope.module(path))
}

const CRATE: &[(&str, &str)] = &[("Cargo.toml", "[package]\nname = \"k\"\n")];

#[test]
fn a_target_is_a_module_and_a_file_two_targets_reach_is_shared() {
    let notes = [(
        "Cargo.toml",
        "[package]\nname = \"k\"\n[[bin]]\nname = \"k2\"\npath = \"src/other.rs\"\n",
    )];
    let files = [
        ("src/lib.rs", "mod a;\n"),
        ("src/a.rs", ""),
        ("src/main.rs", "mod a;\n"),
        ("src/other.rs", "mod a;\n"),
        ("build.rs", "fn main() {}\n"),
    ];
    let key = |path| module(&files, &notes, path).map(|(name, _)| name);
    assert_eq!(key("src/lib.rs").as_deref(), Some("rust:Cargo.toml#lib:k"));
    assert_eq!(key("src/main.rs").as_deref(), Some("rust:Cargo.toml#bin:k"));
    assert_eq!(key("src/other.rs").as_deref(), Some("rust:Cargo.toml#bin:k2"));
    assert_eq!(key("src/a.rs").as_deref(), Some("rust-shared-source:src/a.rs"));
    assert_eq!(key("build.rs"), None);
    assert_eq!(
        module(&files, &notes, "src/lib.rs").map(|(_, label)| label).as_deref(),
        Some("Cargo.toml#lib:k")
    );
}

#[test]
fn a_binary_found_by_its_place_is_a_target_and_a_proc_macro_library_is_not() {
    let notes = [("x/Cargo.toml", "[package]\nname = \"p-q\"\n[lib]\nproc-macro = true\n")];
    let files = [
        ("x/src/lib.rs", ""),
        ("x/src/main.rs", ""),
        ("x/src/bin/t.rs", ""),
        ("x/src/bin/u/main.rs", ""),
    ];
    let key = |path| module(&files, &notes, path).map(|(name, _)| name);
    assert_eq!(key("x/src/lib.rs"), None);
    assert_eq!(key("x/src/main.rs").as_deref(), Some("rust:x/Cargo.toml#bin:p-q"));
    assert_eq!(key("x/src/bin/t.rs").as_deref(), Some("rust:x/Cargo.toml#bin:t"));
    assert_eq!(key("x/src/bin/u/main.rs").as_deref(), Some("rust:x/Cargo.toml#bin:u"));
}

#[test]
fn without_a_manifest_every_file_stays_and_the_directory_rule_groups_it() {
    assert_eq!(module(&[("a/b.rs", "")], &[], "a/b.rs"), None);
    assert!(scoped(&[("a/b.rs", "")], &[], |scope, _| scope.keeps("a/b.rs")));
    assert!(!scoped(&[("src/lib.rs", ""), ("z.rs", "")], CRATE, |scope, _| scope
        .keeps("z.rs")));
}

#[test]
fn mod_declarations_land_on_the_file_or_the_directory_module() {
    let files = [
        (
            "src/lib.rs",
            "mod a;\nmod b;\nmod c { mod d; }\n#[path = \"odd.rs\"] mod e;\nmod gone;\n",
        ),
        ("src/a.rs", "mod inner;\n"),
        ("src/a/inner.rs", ""),
        ("src/b/mod.rs", ""),
        ("src/c/d.rs", ""),
        ("src/odd.rs", ""),
    ];
    assert_eq!(
        lands(&files, CRATE, "src/lib.rs"),
        ["src/a.rs", "src/b/mod.rs", "src/c/d.rs", "src/odd.rs"]
    );
    assert_eq!(lands(&files, CRATE, "src/a.rs"), ["src/a/inner.rs"]);
}

#[test]
fn a_use_lands_on_the_file_that_defines_the_item_through_re_exports() {
    let files = [
        (
            "src/lib.rs",
            "mod model;\nmod door;\nmod user;\npub use model::Thing;\n",
        ),
        (
            "src/model.rs",
            "pub struct Thing;\npub fn make() {}\npub trait Rule {}\npub const N: u8 = 1;\n",
        ),
        ("src/door.rs", "pub use crate::model::make as built;\n"),
        (
            "src/user.rs",
            "use crate::Thing;\nuse crate::door::built;\nuse super::model::Rule;\nuse super::model::N;\nuse crate::model::{self};\nuse std::fmt;\n",
        ),
    ];
    assert_eq!(lands(&files, CRATE, "src/user.rs"), ["src/model.rs"]);
    assert_eq!(lands(&files, CRATE, "src/door.rs"), ["src/model.rs"]);
    assert_eq!(
        lands(&files, CRATE, "src/lib.rs"),
        ["src/door.rs", "src/model.rs", "src/user.rs"]
    );
}

#[test]
fn a_glob_names_nothing_but_lets_a_name_through_it() {
    let files = [
        ("src/lib.rs", "mod a;\nmod b;\nmod c;\n"),
        ("src/a.rs", "pub fn f() {}\n"),
        ("src/b.rs", "use crate::a::*;\nuse f as g;\n"),
        ("src/c.rs", "use crate::a::*;\n"),
    ];
    assert_eq!(lands(&files, CRATE, "src/c.rs"), [] as [String; 0]);
    assert_eq!(lands(&files, CRATE, "src/b.rs"), ["src/a.rs"]);
}

#[test]
fn a_use_in_a_function_body_lands_on_functions_and_modules_only() {
    let files = [
        ("src/lib.rs", "mod a;\nmod b;\nmod c;\nmod d;\n"),
        ("src/a.rs", "pub fn g() {}\npub struct T;\n"),
        ("src/b.rs", "fn f() { use crate::a::g; }\n"),
        ("src/c.rs", "fn f() { use crate::a::T; }\n"),
        ("src/d.rs", "fn f() { use crate::a; }\n"),
    ];
    assert_eq!(lands(&files, CRATE, "src/b.rs"), ["src/a.rs"]);
    assert_eq!(lands(&files, CRATE, "src/c.rs"), [] as [String; 0]);
    assert_eq!(lands(&files, CRATE, "src/d.rs"), ["src/a.rs"]);
}

#[test]
fn a_use_under_an_unknown_attribute_binds_nothing_and_a_cfg_excluded_one_is_gone() {
    let files = [
        ("src/lib.rs", "mod a;\nmod b;\nmod c;\n"),
        ("src/a.rs", "pub fn f() {}\n"),
        (
            "src/b.rs",
            "#[macro_x] use crate::a::f;\n#[cfg(windows)] use crate::a::f as w;\n",
        ),
        ("src/c.rs", "#[allow(unused)] use crate::a::f;\n"),
    ];
    assert_eq!(lands(&files, CRATE, "src/b.rs"), [] as [String; 0]);
    assert_eq!(lands(&files, CRATE, "src/c.rs"), ["src/a.rs"]);
}

#[test]
fn a_trait_a_constant_and_a_name_that_is_not_there_land_nowhere() {
    let files = [
        ("src/lib.rs", "mod m;\nmod u;\n"),
        (
            "src/m.rs",
            "pub trait Rule {}\npub const N: u8 = 1;\npub enum E { A }\n",
        ),
        (
            "src/u.rs",
            "use crate::m::Rule;\nuse crate::m::N;\nuse crate::m::Missing;\nuse crate::m::E::A;\n",
        ),
    ];
    assert_eq!(lands(&files, CRATE, "src/u.rs"), [] as [String; 0]);
}

#[test]
fn a_workspace_dependency_is_named_by_its_library_and_a_rename_by_its_alias() {
    let notes = [
        ("Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        ("crates/app/Cargo.toml", APP),
    ];
    let files = [
        ("crates/base/src/lib.rs", "pub mod deep;\npub fn root() {}\n"),
        ("crates/base/src/deep.rs", "pub fn d() {}\n"),
        (
            "crates/app/src/main.rs",
            "use base::root;\nuse base::deep::d;\nuse other::x;\n",
        ),
    ];
    assert_eq!(
        lands(&files, &notes, "crates/app/src/main.rs"),
        ["crates/base/src/deep.rs", "crates/base/src/lib.rs"]
    );
    let renamed = [
        ("Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        (
            "crates/app/Cargo.toml",
            "[package]\nname = \"app\"\n[dependencies]\nalias = { path = \"../base\", package = \"base\" }\n",
        ),
    ];
    let files = [
        ("crates/base/src/lib.rs", "pub fn root() {}\n"),
        ("crates/app/src/main.rs", "use alias::root;\nuse base::root as r;\n"),
    ];
    assert_eq!(
        lands(&files, &renamed, "crates/app/src/main.rs"),
        ["crates/base/src/lib.rs"]
    );
}

#[test]
fn a_binary_names_its_own_library_and_an_optional_dependency_needs_its_feature() {
    let notes = [
        ("Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        (
            "crates/app/Cargo.toml",
            "[package]\nname = \"app\"\n[features]\ndefault = [\"on\"]\non = [\"dep:base\"]\n[dependencies]\nbase = { path = \"../base\", optional = true }\n",
        ),
    ];
    let files = [
        ("crates/base/src/lib.rs", "pub fn root() {}\n"),
        ("crates/app/src/lib.rs", "pub fn mine() {}\n"),
        ("crates/app/src/main.rs", "use app::mine;\nuse base::root;\n"),
    ];
    assert_eq!(
        lands(&files, &notes, "crates/app/src/main.rs"),
        ["crates/app/src/lib.rs", "crates/base/src/lib.rs"]
    );
    let off = [
        ("Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        (
            "crates/app/Cargo.toml",
            "[package]\nname = \"app\"\n[dependencies]\nbase = { path = \"../base\", optional = true }\n",
        ),
    ];
    assert_eq!(lands(&files, &off, "crates/app/src/main.rs"), ["crates/app/src/lib.rs"]);
}

fn traits_of(text: &str) -> Vec<(String, Traits)> {
    parse(text).functions.into_iter().map(|f| (f.name, f.traits)).collect()
}

fn expect(callable: Callable, owner: Option<&str>, visibility: Visibility, decorators: &[&str]) -> Traits {
    Traits {
        callable,
        owner: owner.map(str::to_owned),
        visibility: Some(visibility),
        decorators: decorators.iter().map(|&d| d.to_owned()).collect(),
        ..Traits::default()
    }
}

#[test]
fn traits_read_the_kind_owner_visibility_and_attributes_of_every_function() {
    let text = "\
pub fn open() {}
fn shut() {}
pub(crate) fn crate_wide() {}
pub(super) fn parent_wide() {}
pub(in crate::a) fn path_wide() {}
pub(self) fn own() {}
pub async fn later() {}
/// Docs.
#[inline]
#[must_use]
#[inline]
#[cfg(unix)]
pub fn marked() {}
#[tokio::test]
async fn unit_async() {}
#[tokio::main]
async fn main() {}
mod m {
    fn main() {}
    pub fn inner() {}
}
struct S;
impl S {
    pub fn new() {}
    fn hidden(&self) {}
}
impl<'a, T: Clone> Wrap<'a, T> {
    pub(crate) fn get(&self) {}
}
impl std::fmt::Display for S {
    fn fmt(&self) {}
}
impl Tr for &mut a::B<u8> {
    async fn run(&self) {}
}
trait Tr {
    fn default_one(&self) {}
    fn required(&self);
}
";
    let found = traits_of(text);
    let by = |name: &str| found.iter().find(|(n, _)| n.ends_with(name)).unwrap().1.clone();
    let method =
        |owner: &str, visibility, decorators: &[&str]| expect(Callable::Method, Some(owner), visibility, decorators);
    let free = |visibility, decorators: &[&str]| expect(Callable::Function, None, visibility, decorators);
    assert_eq!(found.len(), 18);
    assert_eq!(by("open"), free(Visibility::Public, &[]));
    assert_eq!(by("shut"), free(Visibility::Private, &[]));
    assert_eq!(by("crate_wide"), free(Visibility::Internal, &[]));
    assert_eq!(by("parent_wide"), free(Visibility::Internal, &[]));
    assert_eq!(by("path_wide"), free(Visibility::Internal, &[]));
    assert_eq!(by("own"), free(Visibility::Private, &[]));
    assert_eq!(
        by("later"),
        Traits {
            asynchronous: true,
            ..free(Visibility::Public, &[])
        }
    );
    assert_eq!(by("marked"), free(Visibility::Public, &["cfg", "inline", "must_use"]));
    assert_eq!(
        by("unit_async"),
        Traits {
            test: true,
            asynchronous: true,
            ..free(Visibility::Private, &["tokio::test"])
        }
    );
    assert_eq!(
        found.iter().find(|(n, _)| n == "main").unwrap().1,
        Traits {
            entry: true,
            asynchronous: true,
            ..free(Visibility::Private, &["tokio::main"])
        }
    );
    assert_eq!(by("m::main"), free(Visibility::Private, &[]));
    assert_eq!(by("m::inner"), free(Visibility::Public, &[]));
    assert_eq!(by("S::new"), method("S", Visibility::Public, &[]));
    assert_eq!(by("S::hidden"), method("S", Visibility::Private, &[]));
    assert_eq!(by("get"), method("Wrap", Visibility::Internal, &[]));
    assert_eq!(by("fmt"), method("S", Visibility::Public, &[]));
    assert_eq!(
        by("run"),
        Traits {
            asynchronous: true,
            ..method("B", Visibility::Public, &[])
        }
    );
    assert_eq!(by("Tr::default_one"), method("Tr", Visibility::Public, &[]));
}

#[test]
fn traits_leave_out_tests_the_profile_excludes_and_nested_functions() {
    let found = traits_of(
        "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n#[test]\nfn u() {}\nfn f() { fn inner() {} }\n",
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, expect(Callable::Function, None, Visibility::Private, &[]));
}
