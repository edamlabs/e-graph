//! The C adapter: function, measure, include and resolution rules, one case each.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use egraph_code::adapters::c::C;
use egraph_code::adapters::{Language, Tree};
use egraph_code::facts::cpp::{CppFacts, Include};
use egraph_code::facts::{Extra, Facts, Traits, Visibility};
use egraph_engine::Source;

fn parse(text: &str) -> Facts {
    C.parse(&Source {
        path: "m.c".to_owned(),
        text: text.to_owned(),
    })
}

fn measure(body: &str) -> (u32, u32) {
    let facts = parse(&format!("int f(int a, int b) {{\n{body}\n}}\n"));
    (facts.functions[0].complexity, facts.functions[0].nesting)
}

fn with(visibility: Visibility, entry: bool) -> Traits {
    Traits {
        visibility: Some(visibility),
        entry,
        ..Traits::default()
    }
}

#[test]
fn traits_are_functions_private_when_static_and_main_is_the_entry() {
    let seen = parse(
        "int open(void) { return 0; }\nstatic int hidden(void) { return 0; }\nstatic inline void both(void) {}\nint main(int argc, char **argv) { return 0; }\nstatic int main2(void) { return 0; }\n",
    )
    .functions
    .into_iter()
    .map(|f| (f.name, f.traits))
    .collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            ("open()".to_owned(), with(Visibility::Public, false)),
            ("hidden()".to_owned(), with(Visibility::Private, false)),
            ("both()".to_owned(), with(Visibility::Private, false)),
            ("main(int, char **)".to_owned(), with(Visibility::Public, true)),
            ("main2()".to_owned(), with(Visibility::Private, false)),
        ]
    );
}

fn resolve(module: &str, quoted: bool, from: &str, files: &[&str]) -> Vec<String> {
    let facts = Facts {
        extra: Extra::Cpp(CppFacts {
            includes: vec![Include {
                module: module.to_owned(),
                quoted,
            }],
        }),
        ..Facts::default()
    };
    C.scope(&Tree::of(files.iter().copied(), &[]), &[])
        .resolve(&facts, from)
        .into_iter()
        .map(|link| link.to)
        .collect()
}

#[test]
fn names_carry_parameter_types_as_written_and_lines_run_from_header_to_body_end() {
    let facts = parse(
        "static int *\nfind(const char  *s,\n     int tab[3], void (*cb)(int), ...)\n{\n  return 0;\n}\nint main(void) { return 0; }\nint proto(int);\n",
    );
    let seen = facts
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.line, f.end))
        .collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            ("find(const char *, int [3], void (*)(int), ...)", 1, 6),
            ("main()", 7, 7)
        ]
    );
}

#[test]
fn branches_loops_cases_and_ternaries_add_paths_but_not_boolean_operands_goto_or_default() {
    assert_eq!(measure("if (a) {} else if (b) {} else {}"), (3, 2));
    assert_eq!(measure("for (;;) {} while (a) {} do {} while (b);"), (4, 1));
    assert_eq!(
        measure("switch (a) { case 1: break; case 2: break; default: break; }"),
        (3, 1)
    );
    assert_eq!(measure("int x = a ? 1 : 2;"), (2, 1));
    assert_eq!(measure("int x = a && b || a; goto end; end: return 0;"), (1, 0));
}

#[test]
fn an_else_if_chain_deepens_per_link_and_cases_add_no_depth() {
    assert_eq!(measure("if (a) {} else if (b) {} else if (a + b) {}"), (4, 3));
    assert_eq!(measure("if (a) { if (b) {} }"), (3, 2));
    assert_eq!(measure("for (;;) { while (a) { do {} while (b); } }"), (4, 3));
    assert_eq!(measure("int x = a ? (b ? 1 : 2) : 3;"), (3, 2));
    assert_eq!(
        measure("switch (a) { case 1: if (b) {} break; case 2: break; }"),
        (4, 2)
    );
}

#[test]
fn includes_are_the_paths_quoted_or_angled_and_a_macro_include_is_ignored() {
    let facts =
        parse("#include \"a/b.h\"\n#include <stdio.h>\n#define H \"x.h\"\n#include H\nint f(void) { return 0; }\n");
    let Extra::Cpp(cpp) = &facts.extra else {
        panic!("a C file carries C facts");
    };
    let seen = cpp
        .includes
        .iter()
        .map(|i| (i.quoted, i.module.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(seen, [(true, "a/b.h"), (false, "stdio.h")]);
}

#[test]
fn lines_are_counted_by_any_terminator() {
    assert_eq!(parse("").loc, 0);
    assert_eq!(parse("a\r\nb\rc\n").loc, 3);
    assert_eq!(parse("a\n\n").loc, 2);
}

#[test]
fn a_definition_the_grammar_cannot_read_is_not_found_and_nothing_panics() {
    let facts = parse("int ok(void) { return 1; }\nMACRO_HEAVY(((\nstatic int broken( {\n");
    assert_eq!(facts.loc, 3);
    assert!(facts.functions.iter().all(|f| f.name != "broken()"));
    assert!(facts.functions.iter().any(|f| f.name == "ok()"));
}

#[test]
fn a_quoted_include_resolves_beside_the_includer_then_from_the_root_then_by_unique_suffix() {
    let files = [
        "a/x.h",
        "a/y.h",
        "y.h",
        "inc/deep/z.h",
        "inc/other/z.h",
        "k/inc/deep/z.h",
        "main.c",
        "a/m.c",
    ];
    assert_eq!(resolve("x.h", true, "a/m.c", &files), ["a/x.h"]);
    assert_eq!(resolve("y.h", true, "a/m.c", &files), ["a/y.h"]);
    assert_eq!(resolve("a/x.h", true, "main.c", &files), ["a/x.h"]);
    assert_eq!(resolve("../y.h", true, "a/m.c", &files), ["y.h"]);
    assert_eq!(resolve("deep/z.h", true, "main.c", &files), [] as [String; 0]);
    assert_eq!(resolve("other/z.h", true, "main.c", &files), ["inc/other/z.h"]);
    assert_eq!(resolve("missing.h", true, "main.c", &files), [] as [String; 0]);
}

#[test]
fn an_angled_include_resolves_from_the_root_or_by_unique_suffix_never_beside_the_includer() {
    let files = ["a/x.h", "y.h", "inc/z.h", "main.c", "a/m.c", "b/y.h"];
    assert_eq!(resolve("y.h", false, "a/m.c", &files), ["y.h"]);
    assert_eq!(resolve("x.h", false, "main.c", &files), ["a/x.h"]);
    assert_eq!(resolve("z.h", false, "a/m.c", &files), ["inc/z.h"]);
    assert_eq!(resolve("stdio.h", false, "main.c", &files), [] as [String; 0]);
}

#[test]
fn a_file_has_no_module_of_its_own() {
    let tree = Tree::of(["a/b.c"].into_iter(), &[]);
    assert_eq!(C.scope(&tree, &[]).module("a/b.c"), None);
}

#[test]
fn the_extensions_are_c_and_h() {
    assert_eq!(C.extensions(), ["c", "h"]);
}
