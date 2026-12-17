//! The Go adapter: Archify's function, measure, selection, module and import rules, one case each.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use egraph_code::adapters::go::Go;
use egraph_code::adapters::{Entry, Language, Tree};
use egraph_code::facts::{Callable, Facts, Import, Traits, Visibility};
use egraph_engine::Source;

fn source(path: &str, text: &str) -> Source {
    Source {
        path: path.to_owned(),
        text: text.to_owned(),
    }
}

fn parse(text: &str) -> Facts {
    Go.parse(&source("m.go", text))
}

fn measure(body: &str) -> (u32, u32) {
    let facts = parse(&format!("package m\nfunc f(a, b int) {{\n{body}\n}}\n"));
    (facts.functions[0].complexity, facts.functions[0].nesting)
}

fn traits_of(path: &str, text: &str) -> Vec<(String, Traits)> {
    Go.parse(&source(path, text))
        .functions
        .into_iter()
        .map(|f| (f.name, f.traits))
        .collect()
}

fn method(owner: &str, visibility: Visibility) -> Traits {
    Traits {
        callable: Callable::Method,
        owner: Some(owner.to_owned()),
        visibility: Some(visibility),
        ..Traits::default()
    }
}

fn function(visibility: Visibility) -> Traits {
    Traits {
        visibility: Some(visibility),
        ..Traits::default()
    }
}

#[test]
fn traits_of_receivers_and_visibility() {
    let seen = traits_of(
        "m.go",
        "package m\n\nfunc Pub() {}\nfunc priv() {}\nfunc (s Server) Run() {}\nfunc (s *Server) stop() {}\nfunc (b *Box[T]) Get() {}\nfunc (Pair[K, V]) Key() {}\nfunc (*Plain) Any() {}\n",
    );
    assert_eq!(
        seen,
        [
            ("Pub".to_owned(), function(Visibility::Public)),
            ("priv".to_owned(), function(Visibility::Internal)),
            ("Server.Run".to_owned(), method("Server", Visibility::Public)),
            ("*Server.stop".to_owned(), method("Server", Visibility::Internal)),
            ("*Box[T].Get".to_owned(), method("Box", Visibility::Public)),
            ("Pair[K, V].Key".to_owned(), method("Pair", Visibility::Public)),
            ("*Plain.Any".to_owned(), method("Plain", Visibility::Public)),
        ]
    );
}

#[test]
fn traits_of_interface_methods_follow_their_name_only() {
    let seen = traits_of("m.go", "package m\n\ntype Doer interface {\n\tDo()\n\tundo()\n}\n");
    assert_eq!(
        seen,
        [
            ("Doer.Do".to_owned(), function(Visibility::Public)),
            ("Doer.undo".to_owned(), function(Visibility::Internal)),
        ]
    );
}

#[test]
fn traits_mark_tests_only_in_test_files_and_only_on_the_prefixes() {
    let text = "package m\n\nfunc TestA() {}\nfunc Test() {}\nfunc Testing() {}\nfunc Test_x() {}\nfunc BenchmarkB() {}\nfunc FuzzF() {}\nfunc ExampleE() {}\nfunc Examples() {}\nfunc (s S) TestM() {}\n";
    let flags = |path| {
        traits_of(path, text)
            .into_iter()
            .map(|(name, t)| (name, t.test))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        flags("m_test.go"),
        [
            ("TestA".to_owned(), true),
            ("Test".to_owned(), true),
            ("Testing".to_owned(), false),
            ("Test_x".to_owned(), true),
            ("BenchmarkB".to_owned(), true),
            ("FuzzF".to_owned(), true),
            ("ExampleE".to_owned(), true),
            ("Examples".to_owned(), false),
            ("S.TestM".to_owned(), false),
        ]
    );
    assert!(flags("m.go").iter().all(|(_, test)| !test));
}

#[test]
fn traits_mark_the_entry_only_for_main_in_package_main() {
    let main = traits_of("cmd/m.go", "package main\n\nfunc main() {}\nfunc (s S) main() {}\n");
    assert_eq!(
        main,
        [
            (
                "main".to_owned(),
                Traits {
                    entry: true,
                    ..function(Visibility::Internal)
                }
            ),
            ("S.main".to_owned(), method("S", Visibility::Internal)),
        ]
    );
    let other = traits_of("m.go", "package lib\n\nfunc main() {}\n");
    assert_eq!(other, [("main".to_owned(), function(Visibility::Internal))]);
}

#[test]
fn names_follow_receivers_and_lines_follow_func_and_body_end() {
    let facts = parse(
        "package m\n\ntype T[K any] struct{}\n\nfunc (t *T[K]) Get() {\n}\nfunc (T) Len() int { return 0 }\nfunc free() {\n\tg := func() {}\n}\nfunc decl()\n",
    );
    let seen = facts
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.line, f.end))
        .collect::<Vec<_>>();
    assert_eq!(seen, [("*T[K].Get", 5, 6), ("T.Len", 7, 7), ("free", 8, 10)]);
}

#[test]
fn interface_methods_are_functions_of_complexity_one_named_by_their_type() {
    let facts = parse(
        "package m\n\ntype Doer interface {\n\tfmt.Stringer\n\tDo(a int,\n\t\tb int) (\n\t\terr error)\n\tUndo()\n}\n\nfunc f() {\n\tvar x interface{ M() }\n\t_ = x\n}\n",
    );
    let mut seen = facts
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.line, f.end, f.complexity, f.nesting))
        .collect::<Vec<_>>();
    seen.sort_by_key(|f| f.1);
    assert_eq!(
        seen,
        [
            ("Doer.Do", 5, 7, 1, 0),
            ("Doer.Undo", 8, 8, 1, 0),
            ("f", 11, 14, 1, 0),
            ("M", 12, 12, 1, 0)
        ]
    );
}

#[test]
fn branches_loops_cases_and_boolean_operands_add_paths() {
    assert_eq!(measure(""), (1, 0));
    assert_eq!(measure("if a > 0 {\n} else if b > 0 {\n} else {\n}"), (3, 2));
    assert_eq!(measure("for a < b {\n for range a {\n }\n}"), (3, 2));
    assert_eq!(measure("for _, x := range []int{a} {\n _ = x\n}"), (2, 1));
    assert_eq!(measure("_ = a > 0 && b > 0 || a < 0"), (3, 0));
    assert_eq!(measure("switch a {\ncase 1, 2:\ncase 3:\ndefault:\n}"), (3, 1));
    assert_eq!(
        measure("switch x := any(a).(type) {\ncase int:\n _ = x\ndefault:\n}"),
        (2, 1)
    );
    assert_eq!(
        measure("var c chan int\nselect {\ncase <-c:\ncase c <- 1:\ndefault:\n}"),
        (3, 1)
    );
}

#[test]
fn a_function_literal_is_not_measured_with_its_function() {
    assert_eq!(measure("g := func() {\n if a > 0 {\n }\n}\ng()"), (1, 0));
}

#[test]
fn lines_are_counted_by_any_terminator() {
    assert_eq!(parse("").loc, 0);
    assert_eq!(parse("package m").loc, 1);
    assert_eq!(parse("package m\r\nvar a int\n").loc, 2);
    assert_eq!(parse("package m\rvar a int\r").loc, 2);
}

#[test]
fn imports_are_the_unquoted_paths() {
    let facts = parse("package m\n\nimport (\n\t\"fmt\"\n\tx \"github.com/a/b\"\n\t_ \"c\"\n\t`raw/path`\n)\n");
    let seen = facts.imports.iter().map(|i| i.module.as_str()).collect::<Vec<_>>();
    assert_eq!(seen, ["fmt", "github.com/a/b", "c", "raw/path"]);
}

#[test]
fn a_file_that_does_not_parse_keeps_its_lines_and_nothing_else() {
    let facts = parse("package m\nfunc (\n");
    assert_eq!((facts.loc, facts.functions.len(), facts.imports.len()), (2, 0, 0));
}

fn entries(files: &[(&str, &str)]) -> Vec<Entry> {
    files
        .iter()
        .map(|(path, text)| {
            let source = source(path, text);
            let facts = Go.parse(&source);
            (source, facts)
        })
        .collect()
}

fn kept(files: &[(&str, &str)], manifests: &[(&str, &str)]) -> Vec<String> {
    let parsed = entries(files);
    let refs = parsed.iter().collect::<Vec<_>>();
    let notes = manifests.iter().map(|(p, t)| source(p, t)).collect::<Vec<_>>();
    let tree = Tree::of(files.iter().map(|(p, _)| *p), &notes);
    let scope = Go.scope(&tree, &refs);
    files
        .iter()
        .map(|(p, _)| *p)
        .filter(|p| scope.keeps(p))
        .map(str::to_owned)
        .collect()
}

#[test]
fn hidden_underscore_testdata_vendor_and_nested_module_trees_are_not_selected() {
    let files = [
        ("a.go", "package a"),
        (".x/a.go", "package a"),
        ("_x/a.go", "package a"),
        ("testdata/a.go", "package a"),
        ("p/vendor/a.go", "package a"),
        ("sub/a.go", "package a"),
        ("sub/deep/a.go", "package a"),
        ("ok/a.go", "package a"),
    ];
    let manifests = [("go.mod", "module m\n"), ("sub/go.mod", "module m/sub\n")];
    assert_eq!(kept(&files, &manifests), ["a.go", "ok/a.go"]);
}

#[test]
fn build_constraints_filename_suffixes_and_cgo_decide_the_selection() {
    let files = [
        ("plain.go", "package a"),
        ("on.go", "//go:build linux && !nomsgpack\n\npackage a"),
        ("off.go", "//go:build !linux\n\npackage a"),
        (
            "tag.go",
            "// Copyright\n\n/* x */\n//go:build (sonic || go_json) && amd64\n\npackage a",
        ),
        ("late.go", "package a\n//go:build never\n"),
        ("x_windows.go", "package a"),
        ("x_linux.go", "package a"),
        ("x_linux_arm64.go", "package a"),
        ("x_linux_amd64.go", "package a"),
        ("x_arm64_test.go", "package a"),
        ("linux.go", "package a"),
        ("unix.go", "//go:build unix && gc && go1.18\n\npackage a"),
        ("cgo.go", "package a\nimport \"C\"\n"),
    ];
    assert_eq!(
        kept(&files, &[("go.mod", "module m\n")]),
        [
            "plain.go",
            "on.go",
            "late.go",
            "x_linux.go",
            "x_linux_amd64.go",
            "linux.go",
            "unix.go"
        ]
    );
}

fn resolve(path: &str, from: &str, files: &[&str]) -> Vec<String> {
    let notes = [source("go.mod", "module example.com/m // c\n")];
    let tree = Tree::of(files.iter().copied(), &notes);
    let parsed = files
        .iter()
        .map(|p| (source(p, "package a"), Facts::default()))
        .collect::<Vec<_>>();
    let refs = parsed.iter().collect::<Vec<_>>();
    let facts = Facts {
        imports: vec![Import {
            level: 0,
            module: path.to_owned(),
            names: vec!["*".to_owned()],
            ..Import::default()
        }],
        ..Facts::default()
    };
    Go.scope(&tree, &refs)
        .resolve(&facts, from)
        .into_iter()
        .map(|link| link.to)
        .collect()
}

#[test]
fn an_import_of_this_module_lands_on_every_production_file_of_the_package() {
    let files = ["a.go", "p/x.go", "p/y.go", "p/y_test.go", "p/q/z.go"];
    assert_eq!(resolve("example.com/m/p", "a.go", &files), ["p/x.go", "p/y.go"]);
    assert_eq!(resolve("example.com/m", "p/x.go", &files), ["a.go"]);
    assert_eq!(resolve("example.com/m/missing", "a.go", &files), [] as [String; 0]);
    assert_eq!(resolve("fmt", "a.go", &files), [] as [String; 0]);
    assert_eq!(resolve("example.com/mx/p", "a.go", &files), [] as [String; 0]);
}

#[test]
fn a_package_is_a_module_named_by_its_import_path() {
    let notes = [source("go.mod", "module \"example.com/m\"\n")];
    let tree = Tree::of(["a.go", "p/x.go", "p/q/z.go"].into_iter(), &notes);
    let scope = Go.scope(&tree, &[]);
    let seen = ["a.go", "p/x.go", "p/q/z.go"]
        .map(|p| scope.module(p).unwrap())
        .to_vec();
    assert_eq!(
        seen,
        [
            ("example.com/m".to_owned(), "m".to_owned()),
            ("example.com/m/p".to_owned(), "p".to_owned()),
            ("example.com/m/p/q".to_owned(), "q".to_owned())
        ]
    );
}
