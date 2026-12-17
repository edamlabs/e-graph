//! The Java adapter: Archify's function, measure, module and type-reference rules, one case each.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use egraph_code::adapters::java::Java;
use egraph_code::adapters::{Entry, Language, Tree};
use egraph_code::facts::{Callable, Facts, Traits, Visibility};
use egraph_engine::Source;

fn source(path: &str, text: &str) -> Source {
    Source {
        path: path.to_owned(),
        text: text.to_owned(),
    }
}

fn parse(text: &str) -> Facts {
    Java.parse(&source("M.java", text))
}

fn names(text: &str) -> Vec<(String, u32, u32)> {
    parse(text)
        .functions
        .into_iter()
        .map(|f| (f.name, f.line, f.end))
        .collect()
}

fn measure(body: &str) -> (u32, u32) {
    let facts = parse(&format!("class M {{\nvoid f(int a, int b) {{\n{body}\n}}\n}}\n"));
    (facts.functions[0].complexity, facts.functions[0].nesting)
}

#[test]
fn names_carry_owner_path_and_parameter_types_without_spaces() {
    let seen = names(
        "class Service {\n  @Deprecated\n  public void save(String a, int... b) {}\n  Service(Map<String, List<Integer>> m, int[] k, int z[]) {}\n  abstract void gone();\n  interface I { default void d() {} void e(); }\n}\n",
    );
    assert_eq!(
        seen,
        [
            ("Service.save(String,int...)".to_owned(), 2, 3),
            (
                "Service.Service(Map<String,List<Integer>>,int[],int[])".to_owned(),
                4,
                4
            ),
            ("Service.I.d()".to_owned(), 6, 6),
        ]
    );
}

#[test]
fn records_enums_and_compact_constructors_are_owners_and_take_the_header_types() {
    let seen = names(
        "record R(int x, String... ys) {\n  R {\n  }\n  int f() { return x; }\n}\nenum E { A { void q() {} }, B; void m() {} }\n",
    );
    let seen = seen.iter().map(|(n, _, _)| n.as_str()).collect::<Vec<_>>();
    assert_eq!(seen, ["R.R(int,String...)", "R.f()", "E.A.q()", "E.m()"]);
}

#[test]
fn initializers_anonymous_classes_locals_and_lambda_fields_are_their_own_functions() {
    let seen = names(
        "class C {\n  static { a(); }\n  static { b(); }\n  { c(); }\n  Runnable r = () -> {};\n  Object o = new Object() { void z() {} };\n  void m() {\n    new Object() { void y() {} };\n    class L { void w() {} }\n    Runnable q = () -> {};\n  }\n}\n",
    );
    let seen = seen.iter().map(|(n, _, _)| n.as_str()).collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            "C.<static initializer>",
            "C.<static initializer>#2",
            "C.<instance initializer>",
            "C.r",
            "C.<anonymous#1>.z()",
            "C.m()",
            "C.m().<locals>.<anonymous#1>.y()",
            "C.m().<locals>.L.w()",
        ]
    );
}

#[test]
fn a_lambda_adds_to_its_method_and_a_nested_class_does_not() {
    assert_eq!(measure("Runnable r = () -> { if (a > 0) {} };"), (2, 1));
    assert_eq!(
        measure("Object o = new Object() { void z() { if (a > 0) {} } };"),
        (1, 0)
    );
}

#[test]
fn branches_loops_handlers_labels_ternaries_and_boolean_operands_add_paths() {
    assert_eq!(measure(""), (1, 0));
    assert_eq!(measure("if (a > 0) {\n} else if (b > 0) {\n} else {\n}"), (3, 1));
    assert_eq!(
        measure("for (int i = 0; i < a; i++) { while (b > 0) { do { } while (a > 0); } }"),
        (4, 3)
    );
    assert_eq!(measure("for (int x : new int[] {a}) {}"), (2, 1));
    assert_eq!(measure("boolean t = a > 0 && b > 0 || a < 0 ? true : false;"), (4, 0));
    assert_eq!(
        measure("switch (a) {\n case 1, 2: break;\n case 3: break;\n default: break;\n}"),
        (3, 1)
    );
    assert_eq!(
        measure("try { a(); } catch (RuntimeException | Error e) { } finally { }"),
        (2, 1)
    );
    assert_eq!(measure("synchronized (this) { if (a > 0) {} }"), (2, 2));
}

#[test]
fn lines_are_counted_by_any_terminator() {
    assert_eq!(parse("").loc, 0);
    assert_eq!(parse("class M {}").loc, 1);
    assert_eq!(parse("class M {}\r\n\r\n").loc, 2);
    assert_eq!(parse("class M {}\r\r").loc, 2);
}

#[test]
fn a_file_that_does_not_parse_keeps_its_lines_and_nothing_else() {
    let facts = parse("class M {\n  void (\n");
    assert_eq!((facts.loc, facts.functions.len(), facts.imports.len()), (2, 0, 0));
}

fn entries(files: &[(&str, &str)]) -> Vec<Entry> {
    files
        .iter()
        .map(|(path, text)| {
            let source = source(path, text);
            let facts = Java.parse(&source);
            (source, facts)
        })
        .collect()
}

/// For each file, the files its references land on, through one scope over all of them.
fn edges(files: &[(&str, &str)]) -> Vec<(String, Vec<String>)> {
    let parsed = entries(files);
    let refs = parsed.iter().collect::<Vec<_>>();
    let tree = Tree::of(files.iter().map(|(p, _)| *p), &[]);
    let scope = Java.scope(&tree, &refs);
    parsed
        .iter()
        .map(|(source, facts)| {
            let mut landed = scope
                .resolve(facts, &source.path)
                .into_iter()
                .map(|link| link.to)
                .collect::<Vec<_>>();
            landed.sort();
            landed.dedup();
            (source.path.clone(), landed)
        })
        .collect()
}

fn lands(files: &[(&str, &str)], from: &str) -> Vec<String> {
    edges(files).into_iter().find(|(p, _)| p == from).unwrap().1
}

#[test]
fn an_import_a_same_package_type_and_a_qualified_name_each_land_on_the_declaring_file() {
    let files = [
        (
            "a/A.java",
            "package p.a;\nimport p.b.B;\nclass A { B b; Same s; p.c.C c; }\n",
        ),
        ("a/Same.java", "package p.a;\nclass Same {}\n"),
        ("b/B.java", "package p.b;\npublic class B {}\n"),
        ("c/C.java", "package p.c;\npublic class C {}\n"),
    ];
    assert_eq!(lands(&files, "a/A.java"), ["a/Same.java", "b/B.java", "c/C.java"]);
}

#[test]
fn creation_class_literal_constructor_reference_and_annotation_are_references() {
    let files = [
        (
            "A.java",
            "package p;\n@Mark class A { Object a = new N(); Class<?> c = L.class; Object r = (java.util.function.Supplier<Object>) K::new; }\n",
        ),
        ("N.java", "package p;\nclass N {}\n"),
        ("L.java", "package p;\nclass L {}\n"),
        ("K.java", "package p;\nclass K {}\n"),
        ("Mark.java", "package p;\n@interface Mark {}\n"),
    ];
    assert_eq!(lands(&files, "A.java"), ["K.java", "L.java", "Mark.java", "N.java"]);
}

#[test]
fn a_type_parameter_a_local_type_and_a_wildcard_import_land_nowhere() {
    let files = [
        (
            "A.java",
            "package p;\nimport q.*;\nclass A<B> { B b; void m() { class N {} N n; } W w; }\n",
        ),
        ("B.java", "package p;\nclass B {}\n"),
        ("N.java", "package p;\nclass N {}\n"),
        ("q/W.java", "package q;\npublic class W {}\n"),
    ];
    assert_eq!(lands(&files, "A.java"), [] as [String; 0]);
}

#[test]
fn a_name_declared_twice_or_inside_an_anonymous_class_is_not_certain() {
    let files = [
        (
            "A.java",
            "package p;\nclass A { D d; void m() { new Object() { E e; }; } }\n",
        ),
        ("D.java", "package p;\nclass D {}\n"),
        ("D2.java", "package p;\nclass D {}\n"),
        ("E.java", "package p;\nclass E {}\n"),
    ];
    assert_eq!(lands(&files, "A.java"), [] as [String; 0]);
}

#[test]
fn a_static_import_lands_on_the_owner_that_declares_the_member() {
    let files = [
        (
            "A.java",
            "package p;\nimport static q.U.go;\nimport static q.U.missing;\nclass A {}\n",
        ),
        (
            "q/U.java",
            "package q;\npublic class U { public static void go() {} }\n",
        ),
    ];
    assert_eq!(lands(&files, "A.java"), ["q/U.java"]);
}

#[test]
fn an_unknown_supertype_hides_member_types_while_a_listed_jdk_one_does_not() {
    let files = [
        ("A.java", "package p;\nclass A extends Unknown { class X {} Y y; }\n"),
        (
            "B.java",
            "package p;\nimport java.io.Serializable;\nclass B implements Serializable { Y y; }\n",
        ),
        ("Y.java", "package p;\nclass Y {}\n"),
    ];
    assert_eq!(lands(&files, "A.java"), [] as [String; 0]);
    assert_eq!(lands(&files, "B.java"), ["Y.java"]);
}

#[test]
fn a_member_type_is_found_through_the_analysed_superclass() {
    let files = [
        ("A.java", "package p;\nclass A extends Base { Inner i; }\n"),
        (
            "Base.java",
            "package p;\npublic class Base { public static class Inner {} }\n",
        ),
    ];
    assert_eq!(lands(&files, "A.java"), ["Base.java"]);
}

fn modules(files: &[&str], manifests: &[&str]) -> Vec<Option<(String, String)>> {
    let notes = manifests.iter().map(|p| source(p, "")).collect::<Vec<_>>();
    let tree = Tree::of(files.iter().copied(), &notes);
    let parsed = files
        .iter()
        .map(|p| (source(p, ""), Facts::default()))
        .collect::<Vec<_>>();
    let refs = parsed.iter().collect::<Vec<_>>();
    let scope = Java.scope(&tree, &refs);
    files.iter().map(|p| scope.module(p)).collect()
}

fn pair(key: &str) -> (String, String) {
    (key.to_owned(), key.to_owned())
}

#[test]
fn several_build_modules_own_their_files_and_the_root_one_is_labelled() {
    let files = [
        "a/src/main/java/x/A.java",
        "b/c/src/main/java/y/B.java",
        "Top.java",
        "r/R.java",
    ];
    let seen = modules(&files, &["a/pom.xml", "b/c/build.gradle", "pom.xml"]);
    assert_eq!(
        seen,
        [
            Some(pair("a")),
            Some(pair("b/c")),
            None,
            Some((String::new(), "(root)".to_owned()))
        ]
    );
}

#[test]
fn one_build_module_splits_by_package_below_the_shared_prefix() {
    let files = [
        "src/main/java/org/x/a/A.java",
        "src/main/java/org/x/b/B.java",
        "src/main/java/org/x/b/deep/C.java",
        "src/main/java/module-info.java",
    ];
    let seen = modules(&files, &["pom.xml"]);
    assert_eq!(
        seen,
        [
            Some(pair("src/main/java/org/x/a")),
            Some(pair("src/main/java/org/x/b")),
            Some(pair("src/main/java/org/x/b")),
            Some(pair("src/main/java"))
        ]
    );
}

fn traits(text: &str) -> Vec<(String, Traits)> {
    parse(text).functions.into_iter().map(|f| (f.name, f.traits)).collect()
}

fn method(owner: &str, visibility: Visibility) -> Traits {
    Traits {
        callable: Callable::Method,
        owner: Some(owner.to_owned()),
        visibility: Some(visibility),
        ..Traits::default()
    }
}

fn found(seen: &[(String, Traits)], name: &str) -> Traits {
    seen.iter().find(|(n, _)| n == name).unwrap().1.clone()
}

#[test]
fn modifiers_set_visibility_and_the_owner_is_the_innermost_type() {
    let seen = traits(
        "class A {\n public void a() {}\n protected void b() {}\n void c() {}\n private void d() {}\n A() {}\n class B { public void e() {} }\n interface I { void f(); default void g() {} private void h() {} public default void i() {} }\n enum E { X { void q() {} }; void m() {} }\n record R(int x) { R {} int n() { return x; } }\n}\n",
    );
    let expect = [
        ("A.a()", "A", Visibility::Public),
        ("A.b()", "A", Visibility::Internal),
        ("A.c()", "A", Visibility::Internal),
        ("A.d()", "A", Visibility::Private),
        ("A.A()", "A", Visibility::Internal),
        ("A.B.e()", "B", Visibility::Public),
        ("A.I.g()", "I", Visibility::Public),
        ("A.I.h()", "I", Visibility::Private),
        ("A.I.i()", "I", Visibility::Public),
        ("A.E.X.q()", "E", Visibility::Internal),
        ("A.E.m()", "E", Visibility::Internal),
        ("A.R.R(int)", "R", Visibility::Internal),
        ("A.R.n()", "R", Visibility::Internal),
    ];
    for (name, owner, visibility) in expect {
        assert_eq!(found(&seen, name), method(owner, visibility), "{name}");
    }
}

#[test]
fn annotations_are_decorators_as_written_and_tests_by_last_segment() {
    let seen = traits(
        "class T {\n @Test @Override public void a() {}\n @org.junit.Test(expected = X.class) void b() {}\n @ParameterizedTest @ValueSource(strings = {\"x\"}) void c() {}\n @RepeatedTest(3) void d() {}\n @TestFactory void e() {}\n @Test @Test void f() {}\n @Testing void g() {}\n void h() {}\n}\n",
    );
    let decorated = |name: &str| {
        let t = found(&seen, name);
        (t.test, t.decorators)
    };
    let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    assert_eq!(decorated("T.a()"), (true, words(&["Override", "Test"])));
    assert_eq!(decorated("T.b()"), (true, words(&["org.junit.Test"])));
    assert_eq!(decorated("T.c()"), (true, words(&["ParameterizedTest", "ValueSource"])));
    assert_eq!(decorated("T.d()"), (true, words(&["RepeatedTest"])));
    assert_eq!(decorated("T.e()"), (true, words(&["TestFactory"])));
    assert_eq!(decorated("T.f()"), (true, words(&["Test"])));
    assert_eq!(decorated("T.g()"), (false, words(&["Testing"])));
    assert_eq!(decorated("T.h()"), (false, Vec::new()));
}

#[test]
fn main_is_an_entry_only_public_static_with_one_string_array() {
    let seen = traits(
        "class M {\n public static void main(String[] a) {}\n public static void main(String... a) {}\n public static void main(String a[]) {}\n static void main(String[] a) {}\n public void main(String[] a) {}\n public static void main(int[] a) {}\n public static void main(String[] a, int b) {}\n public static void main() {}\n public static void other(String[] a) {}\n}\n",
    );
    let flags = seen.iter().map(|(_, t)| t.entry).collect::<Vec<_>>();
    assert_eq!(flags, [true, true, true, false, false, false, false, false, false]);
}

#[test]
fn the_functions_inside_lambdas_and_anonymous_classes_are_methods_of_the_nearest_named_type() {
    let seen = traits(
        "class A {\n Runnable r = new Runnable() { public void run() {} };\n void f() { Object o = new Object() { private int g() { return 1; } }; }\n}\n",
    );
    assert_eq!(found(&seen, "A.<anonymous#1>.run()"), method("A", Visibility::Public));
    assert_eq!(
        found(&seen, "A.f().<locals>.<anonymous#1>.g()"),
        method("A", Visibility::Private)
    );
}
