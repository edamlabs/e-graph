//! Jobs in process: ids, idempotence, states, the document a job leaves, cancel. Probes only.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use egraph_core::model::annotation::{Depth, ErrorKind, Namespace};
use egraph_core::model::graph::Graph;
use egraph_engine::annotator::{
    API_VERSION, Annotator, Cascade, Content, Failure, Input, Manifest, Mode, Patch, Put, Scope,
};
use egraph_engine::tuning::Tuning;
use egraph_jobs::local::Jobs;
use egraph_jobs::state::{Aim, JobId, Spec, State, Status};
use egraph_jobs::store::{Error, Store};
use serde_json::json;

struct Slow {
    manifest: Manifest,
    nap: Duration,
    boom: bool,
}

impl Annotator for Slow {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure> {
        std::thread::sleep(self.nap);
        assert!(!self.boom, "the probe went off");
        match input {
            Input::Graph { graph } => Ok(vec![Put {
                target: "graph".into(),
                key: "nodes".into(),
                value: json!(graph.nodes.len()),
            }]),
            _ => Err(Failure::error("not the graph")),
        }
    }
}

fn probe(name: &str, nap: u64, boom: bool) -> Arc<dyn Annotator> {
    Arc::new(Slow {
        manifest: Manifest {
            namespace: Namespace {
                name: name.into(),
                version: "1".into(),
                provenance: format!("probe:{name}@1"),
                rollup: BTreeMap::new(),
                schema: None,
            },
            scope: Scope::Graph,
            mode: Mode::Job,
            stage: 0,
            reads: vec![],
            languages: vec![],
            content: Content::None,
            cascade: Cascade::None,
            api_version: API_VERSION,
        },
        nap: Duration::from_millis(nap),
        boom,
    })
}

fn graph() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [{ "id": "a", "label": "C", "name": "a" }, { "id": "b", "label": "C", "name": "b" }],
        "edges": []
    }))
    .unwrap()
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("egraph-jobs-{name}-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    dir
}

async fn settle(jobs: &Jobs, id: &JobId) -> Status {
    for _ in 0..200 {
        let status = jobs.status(id).unwrap();
        if status.state.ended() {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the job never ended");
}

#[tokio::test]
async fn submit_answers_at_once_and_the_result_merges_into_the_graph() {
    let dir = dir("done");
    let jobs = Jobs::new(&dir, 2);
    let submitted = jobs.submit(graph(), probe("probe.slow", 150, false)).await.unwrap();
    assert!(!submitted.state.ended());
    let ended = settle(&jobs, &submitted.id).await;
    assert_eq!(ended.state, State::Done);
    assert!((ended.progress - 1.0).abs() < f64::EPSILON);
    let document = jobs.result(&submitted.id).unwrap();
    assert_eq!(document.digest.as_deref(), Some(egraph_core::digest(&graph()).as_str()));
    let merged = egraph_core::merge(graph(), &[document]).unwrap();
    assert_eq!(merged.annotations.graph["probe.slow"]["nodes"], json!(2));
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_job_over_a_slice_reads_only_the_slice_and_is_its_own_job() {
    let dir = dir("slice");
    let jobs = Jobs::new(&dir, 2);
    let tree: Graph = serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "a", "label": "C", "name": "a" },
            { "id": "b", "label": "C", "name": "b", "parent": "a" },
            { "id": "c", "label": "C", "name": "c" }
        ],
        "edges": []
    }))
    .unwrap();
    let aim = |depth| Aim {
        node: Some("a".into()),
        depth: Some(depth),
        root: None,
    };
    let alone = jobs
        .submit_over(tree.clone(), probe("probe.slow", 0, false), aim(Depth::Node))
        .await
        .unwrap();
    let below = jobs
        .submit_over(tree.clone(), probe("probe.slow", 0, false), aim(Depth::Subtree))
        .await
        .unwrap();
    let whole = jobs.submit(tree, probe("probe.slow", 0, false)).await.unwrap();
    let ids = [&alone.id, &below.id, &whole.id];
    assert_eq!(ids.iter().collect::<std::collections::BTreeSet<_>>().len(), 3);
    let counts: Vec<_> = futures_nodes(&jobs, &ids).await;
    assert_eq!(counts, [json!(1), json!(2), json!(3)]);
    fs::remove_dir_all(&dir).unwrap();
}

/// What each job counted: the nodes of the graph its annotator was handed.
async fn futures_nodes(jobs: &Jobs, ids: &[&JobId]) -> Vec<serde_json::Value> {
    let mut counts = Vec::new();
    for id in ids {
        assert_eq!(settle(jobs, id).await.state, State::Done);
        counts.push(jobs.result(id).unwrap().graph["nodes"].clone());
    }
    counts
}

#[tokio::test]
async fn the_same_job_twice_is_one_job() {
    let dir = dir("twice");
    let jobs = Jobs::new(&dir, 2);
    let first = jobs.submit(graph(), probe("probe.slow", 100, false)).await.unwrap();
    let second = jobs.submit(graph(), probe("probe.slow", 100, false)).await.unwrap();
    assert_eq!(first.id, second.id);
    assert_eq!(first.created_ms, second.created_ms);
    let other = jobs.submit(graph(), probe("probe.other", 100, false)).await.unwrap();
    assert_ne!(first.id, other.id);
    settle(&jobs, &first.id).await;
    settle(&jobs, &other.id).await;
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_cancelled_job_submitted_again_runs_again_to_done() {
    let dir = dir("again");
    let jobs = Jobs::new(&dir, 1);
    let first = jobs.submit(graph(), probe("probe.slow", 400, false)).await.unwrap();
    assert_eq!(jobs.cancel(&first.id).unwrap().state, State::Cancelled);
    let second = jobs.submit(graph(), probe("probe.slow", 0, false)).await.unwrap();
    assert_eq!(second.id, first.id, "the same ask is the same job");
    assert!(
        !second.state.ended(),
        "it starts again, it does not answer the ended job"
    );
    assert_eq!(settle(&jobs, &second.id).await.state, State::Done);
    assert_eq!(jobs.result(&second.id).unwrap().graph["nodes"], json!(2));
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_done_job_submitted_again_stays_done_and_a_failed_one_starts_again() {
    let dir = dir("idempotent");
    let store = Store::new(&dir);
    let spec = Spec::annotate(
        PathBuf::new(),
        "digest".into(),
        probe("probe.slow", 0, false).manifest().clone(),
        None,
        Aim::default(),
        Tuning::default(),
    );
    let (queued, created) = store.submit(&spec).unwrap();
    assert!(created);
    store.write(&queued.clone().ended(State::Done, None)).unwrap();
    let (kept, created) = store.submit(&spec).unwrap();
    assert_eq!((kept.state, created), (State::Done, false));
    store.write(&queued.ended(State::Failed, Some("boom".into()))).unwrap();
    let (again, created) = store.submit(&spec).unwrap();
    assert_eq!((again.state, created), (State::Queued, true));
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_failing_annotator_is_a_failed_job_with_its_record() {
    let dir = dir("failed");
    let jobs = Jobs::new(&dir, 1);
    let submitted = jobs.submit(graph(), probe("probe.boom", 0, true)).await.unwrap();
    let ended = settle(&jobs, &submitted.id).await;
    assert_eq!(ended.state, State::Failed);
    assert!(ended.message.unwrap().contains("the probe went off"));
    let document = jobs.result(&submitted.id).unwrap();
    assert_eq!(document.errors[0].kind, ErrorKind::Panic);
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_cancelled_job_stays_cancelled_and_has_no_result() {
    let dir = dir("cancel");
    let jobs = Jobs::new(&dir, 1);
    let submitted = jobs.submit(graph(), probe("probe.slow", 400, false)).await.unwrap();
    let cancelled = jobs.cancel(&submitted.id).unwrap();
    assert_eq!(cancelled.state, State::Cancelled);
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(jobs.status(&submitted.id).unwrap().state, State::Cancelled);
    assert!(matches!(jobs.result(&submitted.id), Err(Error::NotReady { .. })));
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn an_unknown_id_is_named() {
    let dir = dir("unknown");
    let store = Store::new(&dir);
    assert!(matches!(store.status(&JobId::named("nope")), Err(Error::Unknown(_))));
}
