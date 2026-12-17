//! The C++ adapter: scopes, member kinds, templates and the measures C does not have, one case each.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use egraph_code::adapters::cpp::Cpp;
use egraph_code::adapters::{Language, Tree};
use egraph_code::facts::cpp::{CppFacts, Include};
use egraph_code::facts::{Extra, Facts};
use egraph_engine::Source;

fn parse(text: &str) -> Facts {
    Cpp.parse(&Source {
        path: "m.cpp".to_owned(),
        text: text.to_owned(),
    })
}

fn measure(body: &str) -> (u32, u32) {
    let facts = parse(&format!("int f(int a, int b) {{\n{body}\n}}\n"));
    (facts.functions[0].complexity, facts.functions[0].nesting)
}

fn names(text: &str) -> Vec<String> {
    parse(text).functions.into_iter().map(|f| f.name).collect()
}

#[test]
fn names_are_qualified_by_namespaces_and_classes_and_anonymous_scopes_are_skipped() {
    let seen = names(
        "namespace a::b { namespace { void hidden() {} } class K { public: K(int x) : n(x) {} ~K() {} int get() const { return n; }\n bool operator==(const K &o) const { return true; } operator bool() const { return true; } int n; }; struct S { void m() {} }; }\nvoid a::b::K::out(int x, const char *s) {}\nextern \"C\" { int cfn(void) { return 0; } }\n",
    );
    assert_eq!(
        seen,
        [
            "a::b::hidden()",
            "a::b::K::K(int)",
            "a::b::K::~K()",
            "a::b::K::get()",
            "a::b::K::operator==(const K &)",
            "a::b::K::operator bool()",
            "a::b::S::m()",
            "a::b::K::out(int, const char *)",
            "cfn()"
        ]
    );
}

#[test]
fn a_function_template_is_one_definition_starting_after_its_template_prefix() {
    let facts = parse(
        "template <typename T>\nT maxof(T a, T b) {\n  return a;\n}\ntemplate <class T> struct W { void m() {} };\ntemplate <> struct W<int> { void n() {} };\n",
    );
    let seen = facts
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.line, f.end))
        .collect::<Vec<_>>();
    assert_eq!(seen, [("maxof(T, T)", 2, 4), ("W::m()", 5, 5), ("W::n()", 6, 6)]);
}

#[test]
fn defaulted_deleted_and_pure_members_and_declarations_are_not_definitions() {
    let seen = names(
        "struct S { S() = default; S(int) = delete; virtual void p() = 0; void d(); void b() {} };\nvoid free(int);\n",
    );
    assert_eq!(seen, ["S::b()"]);
}

#[test]
fn a_catch_adds_a_path_and_a_level_and_a_range_for_adds_neither() {
    assert_eq!(measure("try { } catch (int) { } catch (...) { }"), (3, 1));
    assert_eq!(measure("int v[2] = {a, b}; for (auto x : v) { if (x) {} }"), (2, 1));
}

#[test]
fn a_lambda_and_a_local_class_method_are_not_measured_with_their_function_nor_found() {
    assert_eq!(measure("auto g = [&] { if (a) {} };"), (1, 0));
    let facts = parse("void f() { struct L { int m() { if (1) {} return 0; } }; }\n");
    assert_eq!(
        facts
            .functions
            .iter()
            .map(|f| (f.name.as_str(), f.complexity))
            .collect::<Vec<_>>(),
        [("f()", 1)]
    );
}

#[test]
fn a_macro_that_opens_a_namespace_does_not_hide_the_functions_inside_it() {
    assert_eq!(
        names("NS_BEGIN\nnamespace d\n{\nint g(int x) { return x; }\n}\nNS_END\n"),
        ["g(int)"]
    );
}

#[test]
fn includes_and_an_else_if_chain_follow_the_c_rules() {
    let facts =
        parse("#include \"a.hpp\"\n#include <vector>\nint f(int a) { if (a) {} else if (a + 1) {} return 0; }\n");
    let Extra::Cpp(cpp) = &facts.extra else {
        panic!("a C++ file carries C++ facts");
    };
    assert_eq!(
        cpp.includes
            .iter()
            .map(|i| (i.quoted, i.module.as_str()))
            .collect::<Vec<_>>(),
        [(true, "a.hpp"), (false, "vector")]
    );
    assert_eq!((facts.functions[0].complexity, facts.functions[0].nesting), (3, 2));
}

#[test]
fn an_include_resolves_to_a_header_of_any_c_or_c_plus_plus_extension() {
    let facts = Facts {
        extra: Extra::Cpp(CppFacts {
            includes: vec![Include {
                module: "x.hpp".to_owned(),
                quoted: true,
            }],
        }),
        ..Facts::default()
    };
    let tree = Tree::of(["a/x.hpp", "a/m.cpp"].into_iter(), &[]);
    let landed = Cpp.scope(&tree, &[]).resolve(&facts, "a/m.cpp");
    assert_eq!(
        landed.iter().map(|link| link.to.as_str()).collect::<Vec<_>>(),
        ["a/x.hpp"]
    );
    assert_eq!(Cpp.scope(&tree, &[]).module("a/m.cpp"), None);
}

#[test]
fn the_extensions_leave_h_to_c() {
    let extensions = Cpp.extensions();
    assert!(extensions.contains(&"hpp") && extensions.contains(&"tpp") && !extensions.contains(&"h"));
}
