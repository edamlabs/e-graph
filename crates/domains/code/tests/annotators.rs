//! What the annotator door costs on a real repository: the plain scan, an empty registry, and registries of no-op probes.
//!
//! Ignored by default (the checkout is downloaded: `make fetch`, or `EGRAPH_REPOS`); `make acceptance` runs it and the
//! numbers go to stderr. The bar: an empty registry costs under 2 % of the plain scan.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_precision_loss,
    reason = "a failed read is the test failing; millisecond counts are far below 2^52"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egraph_code::engine::Code;
use egraph_core::model::annotation::Namespace;
use egraph_engine::annotator::{
    API_VERSION, Annotator, Cascade, Content, Failure, Input, Manifest, Mode, Patch, Registry, Scope,
};

/// The scans timed per arm, interleaved so a slow minute of the machine hits every arm alike.
const ROUNDS: usize = 41;

/// The bar for an empty registry, in percent of the plain scan.
const BAR: f64 = 2.0;

struct Nothing(Manifest);

impl Annotator for Nothing {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run(&self, _input: &Input<'_>) -> Result<Patch, Failure> {
        Ok(Vec::new())
    }
}

fn nothing(name: &str, scope: Scope) -> Arc<dyn Annotator> {
    Arc::new(Nothing(Manifest {
        namespace: Namespace {
            name: name.to_owned(),
            version: "1".into(),
            provenance: format!("probe:{name}@1"),
            rollup: BTreeMap::new(),
            schema: None,
        },
        scope,
        mode: Mode::Direct,
        stage: 0,
        reads: vec![],
        languages: vec![],
        content: Content::None,
        cascade: Cascade::None,
        api_version: API_VERSION,
    }))
}

fn registry(count: usize) -> Registry {
    let scopes = [Scope::Source, Scope::Node, Scope::Partition, Scope::Graph];
    let mut registry = Registry::new();
    (0..count).for_each(|n| {
        registry
            .add(nothing(&format!("probe.nothing{n:02}"), scopes[n % scopes.len()]))
            .unwrap();
    });
    registry
}

fn root() -> PathBuf {
    let repos = std::env::var_os("EGRAPH_REPOS").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/repos"),
        PathBuf::from,
    );
    let at = repos.join("django");
    assert!(at.is_dir(), "{} is missing: run `make fetch`", at.display());
    at
}

fn median(mut times: Vec<Duration>) -> f64 {
    times.sort();
    times[times.len() / 2].as_secs_f64() * 1e3
}

#[test]
#[ignore = "needs the downloaded django checkout; run by make acceptance"]
fn overhead_on_django() {
    let (root, code) = (root(), Code::of(&["py".to_owned()]));
    let (empty, four, sixteen) = (registry(0), registry(4), registry(16));
    let arms: [&dyn Fn(); 4] = [
        &|| drop(egraph_engine::run(&code, &root).unwrap()),
        &|| drop(egraph_engine::run_with(&code, &root, &empty).unwrap()),
        &|| drop(egraph_engine::run_with(&code, &root, &four).unwrap()),
        &|| drop(egraph_engine::run_with(&code, &root, &sixteen).unwrap()),
    ];
    let mut times: [Vec<Duration>; 4] = Default::default();
    (0..=ROUNDS).for_each(|round| {
        (0..arms.len()).for_each(|turn| {
            let arm = (turn + round) % arms.len();
            let started = Instant::now();
            arms[arm]();
            let elapsed = started.elapsed();
            (round > 0).then(|| times[arm].push(elapsed));
        });
    });
    let [plain, none, few, many] = times.each_ref().map(|t| median(t.clone()));
    let paired = |arm: usize| {
        let mut ratios: Vec<f64> = (0..ROUNDS)
            .map(|round| times[arm][round].as_secs_f64() / times[0][round].as_secs_f64())
            .collect();
        ratios.sort_by(f64::total_cmp);
        (ratios[ROUNDS / 2] - 1.0) * 100.0
    };
    eprintln!(
        "django scan: {ROUNDS} rounds, arms interleaved and rotated; median time, median per-round ratio to plain"
    );
    eprintln!("  plain run            {plain:8.1} ms");
    eprintln!("  empty registry       {none:8.1} ms  {:+.2} %", paired(1));
    eprintln!("  4 no-op probes       {few:8.1} ms  {:+.2} %", paired(2));
    eprintln!("  16 no-op probes      {many:8.1} ms  {:+.2} %", paired(3));
    assert!(
        paired(1) < BAR,
        "an empty registry costs {:.2} %, the bar is {BAR} %",
        paired(1)
    );
}

#[test]
#[ignore = "needs the downloaded django checkout; run by make acceptance"]
fn probes_that_say_nothing_change_nothing_but_their_namespaces() {
    let (root, code) = (root(), Code::of(&["py".to_owned()]));
    let plain = egraph_engine::run(&code, &root).unwrap().graph;
    let annotated = egraph_engine::run_with(&code, &root, &registry(16)).unwrap().graph;
    let strip = |graph: &egraph_core::model::graph::Graph| {
        let mut value = serde_json::to_value(graph).unwrap();
        for key in ["namespaces", "annotations", "annotationErrors"] {
            value.as_object_mut().unwrap().remove(key);
        }
        value
    };
    assert_eq!(strip(&plain), strip(&annotated));
    assert_eq!(annotated.namespaces.len(), 16);
}
