//! The code rules end to end, one finding family at a time on small trees: Archify's six findings as signals, with
//! its ids (the digest of the rule and what the finding is about), its titles and the nodes it names.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use std::fs;
use std::path::PathBuf;

use egraph_code::engine::Code;
use egraph_code::rules::config::Settings;
use egraph_core::model::graph::{Graph, Severity, Signal};

fn scan(name: &str, files: &[(&str, &str)]) -> Graph {
    let root: PathBuf = std::env::temp_dir().join(format!("egraph-rules-{name}-{}", std::process::id()));
    for (path, text) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    let emit = egraph_engine::run(&Code::of(&[]), &root).unwrap();
    fs::remove_dir_all(&root).unwrap();
    egraph_core::validate(&emit.graph, &emit.view).unwrap();
    emit.graph
}

fn of_kind(graph: &Graph, kind: &str) -> Vec<Signal> {
    graph.signals.iter().filter(|s| s.kind == kind).cloned().collect()
}

fn brief(signals: &[Signal]) -> Vec<(String, Severity, String, Vec<String>)> {
    signals
        .iter()
        .map(|s| (s.id.clone(), s.severity, s.message.clone().unwrap(), s.nodes.clone()))
        .collect()
}

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|&n| n.to_owned()).collect()
}

fn branches(name: &str, count: usize) -> String {
    format!("def {name}(x):\n{}", "    if x: pass\n".repeat(count))
}

const CYCLE: &str = "coupling/import-cycle";
const MODULES: &str = "coupling/cycle";

#[test]
fn files_importing_each_other_at_module_scope_are_an_error() {
    let graph = scan("cycle-eager", &[("a.py", "import b\n"), ("b.py", "import a\n")]);
    assert_eq!(
        brief(&of_kind(&graph, CYCLE)),
        [(
            "COUP-f9e7ae3d3bf9".to_owned(),
            Severity::Error,
            "Import cycle · 2 files".to_owned(),
            ids(&["file:a.py", "file:b.py"])
        )]
    );
}

#[test]
fn a_cycle_closed_only_through_a_function_is_a_warning() {
    let graph = scan(
        "cycle-lazy",
        &[("a.py", "import b\n"), ("b.py", "def f():\n    import a\n")],
    );
    let found = brief(&of_kind(&graph, CYCLE));
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].0.as_str(), found[0].1),
        ("COUP-f9e7ae3d3bf9", Severity::Warning)
    );
}

#[test]
fn an_import_of_types_alone_closes_no_file_cycle() {
    let graph = scan(
        "cycle-types",
        &[
            ("a.ts", "import type { B } from './b';\n"),
            ("b.ts", "import { a } from './a';\n"),
        ],
    );
    assert_eq!(of_kind(&graph, CYCLE), []);
    assert_eq!(
        brief(&of_kind(&graph, MODULES)),
        [(
            "COUP-cf6f88a359a6".to_owned(),
            Severity::Warning,
            "Module cycle · 2 modules".to_owned(),
            ids(&["module:a", "module:b"])
        )]
    );
}

#[test]
fn an_eager_cycle_inside_a_deferred_one_is_reported_beside_it() {
    let graph = scan(
        "cycle-nested",
        &[
            ("a.py", "import b\n"),
            ("b.py", "import a\nimport c\n"),
            ("c.py", "def f():\n    import b\n"),
        ],
    );
    let found = brief(&of_kind(&graph, CYCLE));
    assert_eq!(
        found
            .iter()
            .map(|f| (f.0.as_str(), f.1, f.2.as_str()))
            .collect::<Vec<_>>(),
        [
            ("COUP-f855f1c78228", Severity::Warning, "Import cycle · 3 files"),
            ("COUP-f9e7ae3d3bf9", Severity::Error, "Import cycle · 2 files"),
        ]
    );
}

#[test]
fn a_java_cycle_is_structural_and_a_warning() {
    let graph = scan(
        "cycle-java",
        &[
            ("p/A.java", "package p;\nclass A { B b; }\n"),
            ("p/B.java", "package p;\nclass B { A a; }\n"),
        ],
    );
    let found = brief(&of_kind(&graph, CYCLE));
    assert_eq!(
        found.iter().map(|f| (f.1, f.2.as_str())).collect::<Vec<_>>(),
        [(Severity::Warning, "Import cycle · 2 files")]
    );
}

#[test]
fn modules_importing_each_other_at_module_scope_are_an_error() {
    let graph = scan(
        "modules-eager",
        &[("a/x/f.py", "import b.y.g\n"), ("b/y/g.py", "import a.x.f\n")],
    );
    assert_eq!(
        brief(&of_kind(&graph, MODULES)),
        [(
            "COUP-6c63ea5f7782".to_owned(),
            Severity::Error,
            "Module cycle · 2 modules".to_owned(),
            ids(&["module:a-x", "module:b-y"])
        )]
    );
}

#[test]
fn modules_closed_only_by_a_function_import_are_a_warning() {
    let graph = scan(
        "modules-lazy",
        &[
            ("a/x/f.py", "import b.y.g\n"),
            ("b/y/g.py", "def f():\n    import a.x.f\n"),
        ],
    );
    let found = brief(&of_kind(&graph, MODULES));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, Severity::Warning);
}

fn hub_tree(dependents: usize, dependencies: usize) -> Vec<(String, String)> {
    let uses = (0..dependencies)
        .map(|i| format!("import e{i}.m.f\n"))
        .collect::<Vec<_>>()
        .concat();
    [("hub/core/f.py".to_owned(), uses)]
        .into_iter()
        .chain((0..dependents).map(|i| (format!("d{i}/m/f.py"), "import hub.core.f\n".to_owned())))
        .chain((0..dependencies).map(|i| (format!("e{i}/m/f.py"), String::new())))
        .collect()
}

fn scan_owned(name: &str, files: &[(String, String)]) -> Graph {
    let borrowed = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>();
    scan(name, &borrowed)
}

#[test]
fn a_module_that_five_depend_on_and_that_depends_on_five_is_a_hub() {
    let graph = scan_owned("hub", &hub_tree(5, 5));
    assert_eq!(
        brief(&of_kind(&graph, "coupling/hub")),
        [(
            "COUP-2a0792320eec".to_owned(),
            Severity::Warning,
            "Hub · core".to_owned(),
            ids(&["module:hub-core"])
        )]
    );
}

#[test]
fn four_on_either_side_is_not_a_hub() {
    assert_eq!(of_kind(&scan_owned("hub-in", &hub_tree(4, 5)), "coupling/hub"), []);
    assert_eq!(of_kind(&scan_owned("hub-out", &hub_tree(5, 4)), "coupling/hub"), []);
}

#[test]
fn a_module_most_others_reach_is_a_kernel_when_it_depends_on_nothing() {
    let mut files = vec![("lib/core/f.py".to_owned(), String::new())];
    files.extend((0..6).map(|i| (format!("u{i}/s/f.py"), "import lib.core.f\n".to_owned())));
    let graph = scan_owned("kernel", &files);
    assert_eq!(
        brief(&of_kind(&graph, "coupling/concentration")),
        [(
            "COUP-326419436795".to_owned(),
            Severity::Info,
            "Concentration · core".to_owned(),
            ids(&["module:lib-core"])
        )]
    );
}

#[test]
fn fewer_than_six_modules_have_no_reach_to_speak_of() {
    let mut files = vec![("lib/core/f.py".to_owned(), String::new())];
    files.extend((0..4).map(|i| (format!("u{i}/s/f.py"), "import lib.core.f\n".to_owned())));
    assert_eq!(of_kind(&scan_owned("few", &files), "coupling/concentration"), []);
}

#[test]
fn a_module_holding_two_fifths_of_the_lines_is_concentrated_and_a_warning() {
    let mut files = vec![("big/core/f.py".to_owned(), "x = 1\n".repeat(80))];
    files.extend((0..6).map(|i| (format!("u{i}/s/f.py"), "x = 1\n".repeat(20))));
    let found = of_kind(&scan_owned("size", &files), "coupling/concentration");
    assert_eq!(
        found
            .iter()
            .map(|s| (s.severity, s.message.clone().unwrap(), s.nodes.clone()))
            .collect::<Vec<_>>(),
        [(
            Severity::Warning,
            "Concentration · core".to_owned(),
            ids(&["module:big-core"])
        )]
    );
}

#[test]
fn a_file_of_fifteen_hundred_lines_is_a_large_file() {
    let graph = scan(
        "large",
        &[
            ("big.py", &"x = 1\n".repeat(1500)),
            ("small.py", &"x = 1\n".repeat(1499)),
        ],
    );
    assert_eq!(
        brief(&of_kind(&graph, "coupling/concentration")),
        [(
            "COUP-5f191bcb1385".to_owned(),
            Severity::Warning,
            "Large file · big.py".to_owned(),
            ids(&["file:big.py"])
        )]
    );
}

fn leak_tree(internals: usize, entry: bool) -> Vec<(String, String)> {
    let reads = (0..internals)
        .map(|i| format!("import lib.core.m{i}\n"))
        .collect::<Vec<_>>()
        .concat();
    let mut files = vec![("u/s/f.py".to_owned(), reads)];
    files.extend((0..internals).map(|i| (format!("lib/core/m{i}.py"), String::new())));
    files.extend(entry.then(|| ("lib/core/__init__.py".to_owned(), String::new())));
    files
}

#[test]
fn three_files_of_a_module_without_an_entry_imported_from_outside_are_a_leak() {
    let graph = scan_owned("leak", &leak_tree(3, false));
    let found = of_kind(&graph, "coupling/internal-leak");
    assert_eq!(
        brief(&found),
        [(
            "COUP-94e365160381".to_owned(),
            Severity::Info,
            "Internal imports · core".to_owned(),
            ids(&["module:lib-core"])
        )]
    );
    assert_eq!(
        found[0].edges,
        [
            ["file:u/s/f.py".to_owned(), "file:lib/core/m0.py".to_owned()],
            ["file:u/s/f.py".to_owned(), "file:lib/core/m1.py".to_owned()],
            ["file:u/s/f.py".to_owned(), "file:lib/core/m2.py".to_owned()],
        ]
    );
}

#[test]
fn two_files_without_an_entry_are_not_enough() {
    assert_eq!(
        of_kind(&scan_owned("leak-two", &leak_tree(2, false)), "coupling/internal-leak"),
        []
    );
}

#[test]
fn a_module_with_an_entry_is_a_leak_at_the_first_deep_import() {
    let graph = scan_owned("leak-entry", &leak_tree(1, true));
    assert_eq!(of_kind(&graph, "coupling/internal-leak").len(), 1);
}

#[test]
fn imports_through_the_entry_alone_leak_nothing() {
    let files = [
        ("u/s/f.py", "import lib.core\n"),
        ("lib/core/__init__.py", ""),
        ("lib/core/m0.py", ""),
    ];
    assert_eq!(of_kind(&scan("leak-via", &files), "coupling/internal-leak"), []);
}

#[test]
fn vendored_code_is_imported_the_way_its_bundler_laid_it_out() {
    let files = [
        (
            "u/s/f.py",
            "import lib.vendor.m0\nimport lib.vendor.m1\nimport lib.vendor.m2\n",
        ),
        ("lib/vendor/m0.py", ""),
        ("lib/vendor/m1.py", ""),
        ("lib/vendor/m2.py", ""),
        ("lib/third_party/x/m.py", ""),
    ];
    assert_eq!(of_kind(&scan("leak-vendor", &files), "coupling/internal-leak"), []);
}

const FUNCTION: &str = "complexity/function";

#[test]
fn a_function_of_complexity_fifteen_is_info_and_of_twenty_five_a_warning() {
    let graph = scan(
        "complexity",
        &[("m.py", &branches("f", 14)), ("n.py", &branches("g", 24))],
    );
    assert_eq!(
        brief(&of_kind(&graph, FUNCTION)),
        [
            (
                "COMP-d8086200deae".to_owned(),
                Severity::Info,
                "f()".to_owned(),
                ids(&["function:000000"])
            ),
            (
                "COMP-6e123c7974c4".to_owned(),
                Severity::Warning,
                "g()".to_owned(),
                ids(&["function:000001"])
            )
        ]
    );
}

#[test]
fn nesting_alone_reaches_a_level() {
    let nested = |depth: usize| {
        (0..depth)
            .map(|d| format!("{}if x:\n", "    ".repeat(d + 1)))
            .chain([format!("{}pass\n", "    ".repeat(depth + 1))])
            .fold("def f(x):\n".to_owned(), |text, line| text + &line)
    };
    let level = |depth: usize| {
        of_kind(&scan("nesting", &[("m.py", &nested(depth))]), FUNCTION)
            .into_iter()
            .map(|s| s.severity)
            .collect::<Vec<_>>()
    };
    assert_eq!(level(4), []);
    assert_eq!(level(5), [Severity::Info]);
    assert_eq!(level(6), [Severity::Warning]);
}

#[test]
fn a_function_of_ordinary_size_is_no_finding() {
    assert_eq!(of_kind(&scan("plain", &[("m.py", &branches("f", 13))]), FUNCTION), []);
}

#[test]
fn a_second_finding_about_the_same_thing_takes_the_next_repeat_in_its_id() {
    let text = format!("{}{}", branches("f", 14), branches("f", 14));
    let graph = scan("twice", &[("m.py", &text)]);
    assert_eq!(
        of_kind(&graph, FUNCTION)
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        ["COMP-d8086200deae", "COMP-9d8be43ff97a"]
    );
}

#[test]
fn signals_come_in_the_order_of_their_code_then_their_subject() {
    let graph = scan(
        "order",
        &[
            ("a.py", &format!("import b\n{}", branches("f", 14))),
            ("b.py", "import a\n"),
        ],
    );
    assert_eq!(
        graph.signals.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(),
        [FUNCTION, MODULES, CYCLE]
    );
}

///// BOUNDARY /////

const BOUNDARY: &str = "architecture/boundary";

fn scan_configured(name: &str, files: &[(&str, &str)], config: &str) -> Graph {
    let root: PathBuf = std::env::temp_dir().join(format!("egraph-rules-{name}-{}", std::process::id()));
    for (path, text) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    let code = Code::of(&[]).with_settings(Settings::parse(config).unwrap());
    let emit = egraph_engine::run(&code, &root).unwrap();
    fs::remove_dir_all(&root).unwrap();
    egraph_core::validate(&emit.graph, &emit.view).unwrap();
    emit.graph
}

const LAYERED: &[(&str, &str)] = &[
    (
        "src/domain/order.ts",
        "import { view } from '../ui/view';\nimport type { T } from '../ui/types';\n",
    ),
    ("src/domain/price.ts", "export const p = 1;\n"),
    (
        "src/ui/view.ts",
        "import { p } from '../domain/price';\nexport const view = 1;\n",
    ),
    ("src/ui/types.ts", "export type T = number;\n"),
    ("src/lib/util.ts", "import { view } from '../ui/view';\n"),
];

const DOMAIN_UI: &str = r#"{ "boundaries": {
    "layers": { "domain": ["src/domain/**"], "ui": "src/ui/**" },
    "rules": [{ "from": "domain", "disallow": ["ui"], "reason": "domain stays UI-free" }] },
  "include": ["left to other readers"] }"#;

#[test]
fn an_import_a_layer_rule_disallows_is_a_warning_with_archifys_id() {
    let graph = scan_configured("boundary-disallow", LAYERED, DOMAIN_UI);
    let found = of_kind(&graph, BOUNDARY);
    assert_eq!(
        brief(&found),
        [(
            "ARCH-e60012440cac".to_owned(),
            Severity::Warning,
            "domain → ui".to_owned(),
            ids(&["file:src/domain/order.ts"])
        )]
    );
    assert_eq!(
        found[0].edges,
        [
            ["file:src/domain/order.ts".to_owned(), "file:src/ui/types.ts".to_owned()],
            ["file:src/domain/order.ts".to_owned(), "file:src/ui/view.ts".to_owned()],
        ],
        "a type-only import still crosses the boundary"
    );
}

#[test]
fn the_other_direction_and_files_in_no_layer_are_not_checked() {
    let graph = scan_configured("boundary-free", LAYERED, DOMAIN_UI);
    let crossings = of_kind(&graph, BOUNDARY)
        .into_iter()
        .flat_map(|s| s.edges)
        .collect::<Vec<_>>();
    assert!(crossings.iter().all(|[from, _]| from.starts_with("file:src/domain/")));
}

#[test]
fn an_allow_list_forbids_every_other_layer() {
    let config = r#"{ "boundaries": {
        "layers": { "core": ["src/domain/**"], "web": ["src/ui/**"] },
        "rules": [{ "from": "core", "allow": [] }] } }"#;
    let found = of_kind(&scan_configured("boundary-allow", LAYERED, config), BOUNDARY);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "ARCH-e51172cc0146");
}

#[test]
fn the_first_declared_layer_claims_a_file() {
    let config = r#"{ "boundaries": {
        "layers": { "ui": ["src/**/view.ts"], "domain": ["src/domain/**", "src/ui/**"] },
        "rules": [{ "from": "domain", "disallow": ["ui"] }] } }"#;
    let found = of_kind(&scan_configured("boundary-first", LAYERED, config), BOUNDARY);
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].edges,
        [["file:src/domain/order.ts".to_owned(), "file:src/ui/view.ts".to_owned()]]
    );
}

#[test]
fn without_boundaries_the_rule_does_not_run() {
    assert_eq!(of_kind(&scan("boundary-none", LAYERED), BOUNDARY).len(), 0);
}

#[test]
fn a_malformed_configuration_is_refused_with_archifys_reason() {
    let refused = |config: &str| Settings::parse(config).unwrap_err().0;
    assert!(refused(r#"{ "boundaries": [] }"#).starts_with("\"boundaries\" must be an object"));
    assert!(refused(r#"{ "boundaries": { "layers": {}, "rules": [] } }"#).contains("at least one layer"));
    assert!(refused(r#"{ "boundaries": { "layers": { "a": [] }, "rules": [] } }"#).contains("Layer \"a\""));
    assert!(refused(r#"{ "boundaries": { "layers": { "a": "x/**" }, "rules": [] } }"#).contains("at least one rule"));
    let both =
        r#"{ "boundaries": { "layers": { "a": "x/**" }, "rules": [{ "from": "a", "allow": [], "disallow": [] }] } }"#;
    assert!(refused(both).contains("exactly one of"));
    let ghost = r#"{ "boundaries": { "layers": { "a": "x/**" }, "rules": [{ "from": "a", "disallow": ["b"] }] } }"#;
    assert!(refused(ghost).contains("unknown layer"));
    let stranger = r#"{ "boundaries": { "layers": { "a": "x/**" }, "rules": [{ "from": "z", "disallow": [] }] } }"#;
    assert!(refused(stranger).contains("unknown layer"));
    assert!(Settings::parse(r#"{ "ignore": [] }"#).unwrap().boundaries.is_none());
}
