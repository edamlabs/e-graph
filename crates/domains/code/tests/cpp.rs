//! The C++ adapter: scopes, member kinds, templates and the measures C does not have, one case each.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use egraph_code::adapters::cpp::Cpp;
use egraph_code::adapters::{Language, Tree};
use egraph_code::facts::cpp::{CppFacts, Include};
use egraph_code::facts::{Callable, Extra, Facts, Traits, Visibility};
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

fn traits_of(text: &str) -> Vec<(String, Traits)> {
    parse(text).functions.into_iter().map(|f| (f.name, f.traits)).collect()
}

fn member(owner: &str, visibility: Option<Visibility>) -> Traits {
    Traits {
        callable: Callable::Method,
        owner: Some(owner.to_owned()),
        visibility,
        ..Traits::default()
    }
}

fn free(visibility: Visibility) -> Traits {
    Traits {
        visibility: Some(visibility),
        ..Traits::default()
    }
}

#[test]
fn traits_of_in_class_definitions_follow_the_access_in_effect() {
    use Visibility::{Internal, Private, Public};
    let seen = traits_of(
        "class K { void a() {} public: void b() {} protected: void c() {} private: void d() {} public: K() {} ~K() {} };\n\
         struct S { void e() {} private: void f() {} protected: void g() {} };\n\
         namespace n { class Q { void h() {} }; }\n",
    );
    assert_eq!(
        seen,
        [
            ("K::a()".to_owned(), member("K", Some(Private))),
            ("K::b()".to_owned(), member("K", Some(Public))),
            ("K::c()".to_owned(), member("K", Some(Internal))),
            ("K::d()".to_owned(), member("K", Some(Private))),
            ("K::K()".to_owned(), member("K", Some(Public))),
            ("K::~K()".to_owned(), member("K", Some(Public))),
            ("S::e()".to_owned(), member("S", Some(Public))),
            ("S::f()".to_owned(), member("S", Some(Private))),
            ("S::g()".to_owned(), member("S", Some(Internal))),
            ("n::Q::h()".to_owned(), member("Q", Some(Private))),
        ]
    );
}

#[test]
fn traits_of_out_of_class_definitions_are_owned_by_the_last_qualifier_with_unknown_visibility() {
    let seen = traits_of("void A::f() {}\nint a::b::K::get(int x) { return x; }\nvoid g() {}\n");
    assert_eq!(
        seen,
        [
            ("A::f()".to_owned(), member("A", None)),
            ("a::b::K::get(int)".to_owned(), member("K", None)),
            ("g()".to_owned(), free(Visibility::Public)),
        ]
    );
}

#[test]
fn traits_of_free_functions_are_private_when_static_or_in_an_anonymous_namespace() {
    use Visibility::{Private, Public};
    let seen = traits_of(
        "void open() {}\nstatic void hidden() {}\nnamespace { void anon() {} namespace in { void deep() {} } }\nnamespace n { void named() {} }\nint main() { return 0; }\n",
    );
    assert_eq!(
        seen,
        [
            ("open()".to_owned(), free(Public)),
            ("hidden()".to_owned(), free(Private)),
            ("anon()".to_owned(), free(Private)),
            ("in::deep()".to_owned(), free(Private)),
            ("n::named()".to_owned(), free(Public)),
            (
                "main()".to_owned(),
                Traits {
                    entry: true,
                    ..free(Public)
                }
            ),
        ]
    );
}

#[test]
fn traits_main_is_an_entry_only_when_free() {
    let seen = traits_of("struct S { int main() { return 0; } };\nvoid A::main() {}\n");
    assert!(seen.iter().all(|(_, t)| !t.entry));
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
