//! The Python adapter: Archify's function, measure and import rules, one case each.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use egraph_code::adapters::python::Python;
use egraph_code::adapters::{Language, Link, Tree};
use egraph_code::facts::{Callable, Facts, Flags, Import, Kind, Run, Traits, Visibility};
use egraph_engine::Source;

fn parse(text: &str) -> Facts {
    Python.parse(&Source {
        path: "m.py".to_owned(),
        text: text.to_owned(),
    })
}

fn measure(text: &str) -> (u32, u32) {
    let facts = parse(text);
    (facts.functions[0].complexity, facts.functions[0].nesting)
}

#[test]
fn names_follow_classes_and_enclosing_functions() {
    let facts =
        parse("class A:\n    def m(self):\n        def inner(): pass\n\n@d\nasync def f(): pass\nx = lambda: 0\n");
    let names = facts
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.line, f.end))
        .collect::<Vec<_>>();
    assert_eq!(names, [("A.m", 2, 3), ("A.m.<locals>.inner", 3, 3), ("f", 6, 6)]);
}

#[test]
fn branches_loops_handlers_and_boolean_operands_add_paths() {
    assert_eq!(measure("def f(a, b):\n    pass\n"), (1, 0));
    assert_eq!(
        measure("def f(a):\n    if a:\n        pass\n    elif a:\n        pass\n    else:\n        pass\n"),
        (3, 1)
    );
    assert_eq!(measure("def f(a, b, c):\n    return a and b or c\n"), (3, 0));
    assert_eq!(
        measure("def f(a):\n    for x in a:\n        while x:\n            pass\n"),
        (3, 2)
    );
    assert_eq!(
        measure("def f(a):\n    try:\n        pass\n    except E:\n        pass\n    except F:\n        pass\n"),
        (3, 1)
    );
    assert_eq!(
        measure("def f(a):\n    return [x for x in a if x if x > 1] if a else 0\n"),
        (5, 0)
    );
}

#[test]
fn with_and_try_nest_without_adding_paths() {
    assert_eq!(
        measure("def f(a):\n    with a:\n        try:\n            pass\n        finally:\n            pass\n"),
        (1, 2)
    );
}

#[test]
fn a_case_counts_unless_it_matches_anything() {
    assert_eq!(
        measure(
            "def f(a):\n    match a:\n        case 1:\n            pass\n        case x if x:\n            pass\n        case _:\n            pass\n"
        ),
        (3, 1)
    );
}

#[test]
fn a_lambda_belongs_to_its_function_and_a_nested_function_does_not() {
    assert_eq!(
        measure("def f(a):\n    g = lambda x: x if x else 0\n    def h():\n        if a: pass\n"),
        (2, 0)
    );
}

#[test]
fn lines_are_counted_as_python_splits_them() {
    assert_eq!(parse("").loc, 0);
    assert_eq!(parse("a = 1").loc, 1);
    assert_eq!(parse("a = 1\r\nb = 2\n").loc, 2);
    assert_eq!(parse("a = '\x0c'\n").loc, 2);
}

#[test]
fn imports_keep_their_level_module_and_sorted_names() {
    let facts = parse("import a.b as c, d\nfrom ..p import z, y\nfrom . import *\ndef f():\n    import late\n");
    let seen = facts
        .imports
        .iter()
        .map(|i| (i.level, i.module.as_str(), i.names.join(",")))
        .collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            (0, "a.b", "*".into()),
            (0, "d", "*".into()),
            (2, "p", "y,z".into()),
            (1, "", "*".into()),
            (0, "late", "*".into())
        ]
    );
}

fn resolve(level: u32, module: &str, names: &[&str], from: &str, files: &[&str]) -> Vec<String> {
    link(level, module, names, from, files)
        .into_iter()
        .map(|link| link.to)
        .collect()
}

fn link(level: u32, module: &str, names: &[&str], from: &str, files: &[&str]) -> Vec<Link> {
    let import = Import {
        level,
        module: module.to_owned(),
        names: names.iter().map(|&n| n.to_owned()).collect(),
        ..Import::default()
    };
    let facts = Facts {
        imports: vec![import],
        ..Facts::default()
    };
    Python
        .scope(&Tree::of(files.iter().copied(), &[]), &[])
        .resolve(&facts, from)
}

const TREE: &[&str] = &[
    "pkg/__init__.py",
    "pkg/a.py",
    "pkg/sub/__init__.py",
    "pkg/sub/b.py",
    "src/lib/c.py",
    "ns/d.py",
    "main.py",
];

#[test]
fn an_absolute_import_finds_its_module_and_the_packages_above_it() {
    assert_eq!(
        resolve(0, "pkg.sub.b", &["*"], "main.py", TREE),
        ["pkg/sub/b.py", "pkg/__init__.py", "pkg/sub/__init__.py"]
    );
    assert_eq!(resolve(0, "lib.c", &["*"], "main.py", TREE), ["src/lib/c.py"]);
    assert_eq!(resolve(0, "requests", &["*"], "main.py", TREE), [] as [String; 0]);
}

#[test]
fn a_name_imported_from_a_package_is_a_submodule_before_it_is_an_attribute() {
    assert_eq!(
        resolve(0, "pkg", &["a"], "main.py", TREE),
        ["pkg/a.py", "pkg/__init__.py"]
    );
    assert_eq!(
        resolve(0, "pkg", &["a", "thing"], "main.py", TREE),
        ["pkg/__init__.py", "pkg/a.py"]
    );
    assert_eq!(resolve(0, "ns", &["d", "missing"], "main.py", TREE), ["ns/d.py"]);
}

#[test]
fn a_relative_import_starts_at_its_package_and_never_reenters_its_own() {
    assert_eq!(resolve(1, "", &["a"], "pkg/sub/b.py", TREE), ["pkg/sub/__init__.py"]);
    assert_eq!(resolve(2, "a", &["*"], "pkg/sub/b.py", TREE), ["pkg/a.py"]);
    assert_eq!(resolve(3, "a", &["*"], "pkg/a.py", TREE), [] as [String; 0]);
}

const LAZY: Flags = Flags {
    kind: Kind::Static,
    run: Run {
        lazy: true,
        conditional: false,
    },
    type_only: false,
    implicit: false,
};
const BRANCH: Flags = Flags {
    run: Run {
        lazy: false,
        conditional: true,
    },
    ..LAZY
};
const TYPING: Flags = Flags {
    run: Run {
        lazy: false,
        conditional: false,
    },
    type_only: true,
    ..LAZY
};
const PLAIN: Flags = Flags {
    run: Run {
        lazy: false,
        conditional: false,
    },
    ..LAZY
};

fn flags(text: &str) -> Vec<(String, Flags)> {
    parse(text)
        .imports
        .into_iter()
        .map(|import| (import.module, import.flags))
        .collect()
}

#[test]
fn an_import_at_module_level_carries_no_flag() {
    assert_eq!(
        flags("import a\nfrom b import c\nclass K:\n    import d\n"),
        [("a".into(), PLAIN), ("b".into(), PLAIN), ("d".into(), PLAIN),]
    );
}

#[test]
fn a_function_body_runs_later_and_a_branch_may_not_run() {
    assert_eq!(
        flags(
            "def f():\n    import a\n    class K:\n        import b\nif x:\n    import c\nelif y:\n    import d\nelse:\n    import e\n"
        ),
        [
            ("a".into(), LAZY),
            ("b".into(), LAZY),
            ("c".into(), BRANCH),
            ("d".into(), BRANCH),
            ("e".into(), BRANCH)
        ]
    );
}

#[test]
fn a_handler_a_loop_and_a_case_are_conditional_and_a_finally_is_not() {
    assert_eq!(
        flags(
            "try:\n    import a\nexcept E:\n    import b\nelse:\n    import c\nfinally:\n    import d\nfor i in x:\n    import e\nwhile y:\n    import f\nmatch z:\n    case 1:\n        import g\nwith h:\n    import i\n"
        ),
        [
            ("a".into(), BRANCH),
            ("b".into(), BRANCH),
            ("c".into(), BRANCH),
            ("d".into(), PLAIN),
            ("e".into(), BRANCH),
            ("f".into(), BRANCH),
            ("g".into(), BRANCH),
            ("i".into(), PLAIN)
        ]
    );
}

#[test]
fn a_type_checking_branch_loads_nothing_and_its_else_runs_as_written() {
    assert_eq!(
        flags(
            "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import a\nelse:\n    import b\nif not TYPE_CHECKING:\n    import c\nelse:\n    import d\n"
        ),
        [
            ("typing".into(), PLAIN),
            ("a".into(), TYPING),
            ("b".into(), PLAIN),
            ("c".into(), PLAIN),
            ("d".into(), TYPING)
        ]
    );
    assert_eq!(
        flags("import typing as t\nif t.TYPE_CHECKING:\n    import a\n"),
        [("typing".into(), PLAIN), ("a".into(), TYPING)]
    );
    assert_eq!(flags("if TYPE_CHECKING:\n    import a\n"), [("a".into(), BRANCH)]);
}

#[test]
fn a_literal_dynamic_import_is_an_import_of_kind_dynamic() {
    let facts = parse(
        "import importlib\nfrom importlib import import_module\nimportlib.import_module('a.b')\nimport_module('c')\n__import__('d')\nimport_module(name)\ndef f():\n    return importlib.import_module('e')\nx = lambda: import_module('g')\ny = [import_module('h') for _ in z]\n",
    );
    let seen = facts
        .imports
        .iter()
        .skip(2)
        .map(|i| {
            (
                i.module.as_str(),
                i.flags.kind,
                i.flags.run.lazy,
                i.flags.run.conditional,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            ("a.b", Kind::Dynamic, false, false),
            ("c", Kind::Dynamic, false, false),
            ("d", Kind::Dynamic, false, false),
            ("e", Kind::Dynamic, true, false),
            ("g", Kind::Dynamic, true, false),
            ("h", Kind::Dynamic, false, true)
        ]
    );
}

#[test]
fn an_implicit_package_initializer_carries_the_flags_of_the_import_that_passes_through() {
    let tree = ["pkg/__init__.py", "pkg/sub/__init__.py", "pkg/sub/b.py", "main.py"];
    let facts = Facts {
        imports: vec![Import {
            module: "pkg.sub.b".to_owned(),
            names: vec!["*".to_owned()],
            flags: BRANCH,
            ..Import::default()
        }],
        ..Facts::default()
    };
    let links = Python
        .scope(&Tree::of(tree.iter().copied(), &[]), &[])
        .resolve(&facts, "main.py");
    assert_eq!(
        links
            .iter()
            .map(|l| (l.to.as_str(), l.flags.implicit, l.flags.run.conditional))
            .collect::<Vec<_>>(),
        [
            ("pkg/sub/b.py", false, true),
            ("pkg/__init__.py", true, true),
            ("pkg/sub/__init__.py", true, true)
        ]
    );
}

const TRAITS: &str = "\
import functools

def run(): pass
def _hidden(): pass
def __dunder__(): pass
def test_it(): pass
async def fetch(): pass
@functools.wraps(run)
@app.route(\"/\")
@property
@cache[int]
@app.route
def decorated(): pass
def outer():
    def inner(): pass
    def _quiet():
        def deep(): pass
class Box:
    def put(self): pass
    def _take(self): pass
    def __init__(self): pass
    async def test_x(self): pass
    def test_y(self):
        def helper(): pass
class TestBox:
    def test_z(self): pass
";

#[test]
fn traits_read_kind_owner_visibility_async_test_and_decorators() {
    let facts = parse(TRAITS);
    let got = facts
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.traits.clone()))
        .collect::<Vec<_>>();
    let t = |callable, owner: Option<&str>, visibility, asynchronous, test, decorators: &[&str]| Traits {
        callable,
        owner: owner.map(str::to_owned),
        visibility,
        asynchronous,
        test,
        entry: false,
        decorators: decorators.iter().map(|d| (*d).to_owned()).collect(),
    };
    let (f, m, n) = (Callable::Function, Callable::Method, Callable::Nested);
    let (public, private) = (Some(Visibility::Public), Some(Visibility::Private));
    let want = [
        ("run", t(f, None, public, false, false, &[])),
        ("_hidden", t(f, None, private, false, false, &[])),
        ("__dunder__", t(f, None, public, false, false, &[])),
        ("test_it", t(f, None, public, false, true, &[])),
        ("fetch", t(f, None, public, true, false, &[])),
        (
            "decorated",
            t(
                f,
                None,
                public,
                false,
                false,
                &["app.route", "functools.wraps", "property"],
            ),
        ),
        ("outer", t(f, None, public, false, false, &[])),
        ("outer.<locals>.inner", t(n, None, None, false, false, &[])),
        ("outer.<locals>._quiet", t(n, None, None, false, false, &[])),
        (
            "outer.<locals>._quiet.<locals>.deep",
            t(n, None, None, false, false, &[]),
        ),
        ("Box.put", t(m, Some("Box"), public, false, false, &[])),
        ("Box._take", t(m, Some("Box"), private, false, false, &[])),
        ("Box.__init__", t(m, Some("Box"), public, false, false, &[])),
        ("Box.test_x", t(m, Some("Box"), public, true, false, &[])),
        ("Box.test_y", t(m, Some("Box"), public, false, false, &[])),
        ("Box.test_y.<locals>.helper", t(n, None, None, false, false, &[])),
        ("TestBox.test_z", t(m, Some("TestBox"), public, false, true, &[])),
    ]
    .map(|(name, traits)| (name, traits));
    assert_eq!(got, want);
}

#[test]
fn the_main_guard_marks_the_file_in_either_order_and_only_at_top_level() {
    let entry = |text: &str| parse(text).entry;
    assert!(entry("if __name__ == \"__main__\":\n    pass\n"));
    assert!(entry("if \"__main__\" == __name__:\n    pass\n"));
    assert!(!entry("def f(): pass\n"));
    assert!(!entry("if __name__ != \"__main__\":\n    pass\n"));
    assert!(!entry("if __name__ == \"other\":\n    pass\n"));
    assert!(!entry("def f():\n    if __name__ == \"__main__\":\n        pass\n"));
}
