//! A typed annotator as the engine sees it: its manifest derived from its declaration, each call driven on a tokio
//! runtime, every input of a batch in flight at once.

use std::future::Future;
use std::io;

use engine::annotator::{API_VERSION, Annotator, Failure, Input, Manifest, Patch, Put, SOURCE, Scope};
use futures_util::future::join_all;
use kernel::model::annotation::Namespace;
use tokio::runtime::{Builder, Handle, Runtime};

use crate::annotator::{
    Declare, GraphAnnotator, NodeAnnotator, NodeView, PartitionAnnotator, PartitionView, SourceAnnotator, SourceView,
    Targets,
};
use crate::values::Values;

/// What a scope wrapper does: name its scope, hand back the annotator, answer an input of its scope as a patch.
pub trait Scoped: Send + Sync + 'static {
    type Inner: Declare;
    const SCOPE: Scope;

    fn inner(&self) -> &Self::Inner;

    fn answer<'a>(&'a self, input: &'a Input<'a>) -> impl Future<Output = Result<Patch, Failure>> + 'a;
}

/// A source annotator, scoped.
pub struct Source<A>(pub A);
/// A node annotator, scoped.
pub struct Node<A>(pub A);
/// A partition annotator, scoped.
pub struct Partition<A>(pub A);
/// A graph annotator, scoped.
pub struct Graph<A>(pub A);

fn mismatch(scope: Scope) -> Failure {
    Failure::error(format!("an input outside the {scope:?} scope"))
}

fn puts<V: Values>(target: &str, values: &V) -> Result<Patch, Failure> {
    Ok(values
        .values()
        .map_err(|e| Failure::error(e.to_string()))?
        .into_iter()
        .filter(|(_, value)| !value.is_null())
        .map(|(key, value)| Put {
            target: target.to_owned(),
            key: key.to_owned(),
            value,
        })
        .collect())
}

fn one<V: Values>(target: &str, values: Option<V>) -> Result<Patch, Failure> {
    values.map_or_else(|| Ok(Patch::new()), |values| puts(target, &values))
}

fn many<V: Values>(targets: &Targets<V>) -> Result<Patch, Failure> {
    targets.iter().try_fold(Patch::new(), |mut patch, (target, values)| {
        patch.extend(puts(target, values)?);
        Ok(patch)
    })
}

impl<A: SourceAnnotator> Scoped for Source<A> {
    type Inner = A;
    const SCOPE: Scope = Scope::Source;

    fn inner(&self) -> &A {
        &self.0
    }

    async fn answer<'a>(&'a self, input: &'a Input<'a>) -> Result<Patch, Failure> {
        let Input::Source { path, text } = input else {
            return Err(mismatch(Self::SCOPE));
        };
        one(&format!("{SOURCE}{path}"), self.0.run(SourceView { path, text }).await?)
    }
}

impl<A: NodeAnnotator> Scoped for Node<A> {
    type Inner = A;
    const SCOPE: Scope = Scope::Node;

    fn inner(&self) -> &A {
        &self.0
    }

    async fn answer<'a>(&'a self, input: &'a Input<'a>) -> Result<Patch, Failure> {
        let Input::Node {
            node,
            ancestors,
            incoming,
            outgoing,
            reads,
            content,
            below,
        } = input
        else {
            return Err(mismatch(Self::SCOPE));
        };
        let view = NodeView {
            node,
            ancestors,
            incoming,
            outgoing,
            reads,
            content: *content,
            below,
        };
        one(&node.id, self.0.run(view).await?)
    }
}

impl<A: PartitionAnnotator> Scoped for Partition<A> {
    type Inner = A;
    const SCOPE: Scope = Scope::Partition;

    fn inner(&self) -> &A {
        &self.0
    }

    async fn answer<'a>(&'a self, input: &'a Input<'a>) -> Result<Patch, Failure> {
        let Input::Partition {
            root,
            nodes,
            edges,
            reads,
        } = input
        else {
            return Err(mismatch(Self::SCOPE));
        };
        many(
            &self
                .0
                .run(PartitionView {
                    root,
                    nodes,
                    edges,
                    reads,
                })
                .await?,
        )
    }
}

impl<A: GraphAnnotator> Scoped for Graph<A> {
    type Inner = A;
    const SCOPE: Scope = Scope::Graph;

    fn inner(&self) -> &A {
        &self.0
    }

    async fn answer<'a>(&'a self, input: &'a Input<'a>) -> Result<Patch, Failure> {
        let Input::Graph { graph } = input else {
            return Err(mismatch(Self::SCOPE));
        };
        many(&self.0.run(graph).await?)
    }
}

/// Where the futures run: a runtime of its own, or a caller's.
enum Driver {
    Own(Runtime),
    Shared(Handle),
}

impl Driver {
    fn block_on<F: Future>(&self, future: F) -> F::Output {
        match self {
            Self::Own(runtime) => runtime.block_on(future),
            Self::Shared(handle) => handle.block_on(future),
        }
    }
}

/// A typed annotator the engine can register.
pub struct Typed<S> {
    scoped: S,
    manifest: Manifest,
    driver: Driver,
}

impl<S: Scoped> Typed<S> {
    fn build(scoped: S, driver: Driver) -> Self {
        let inner = scoped.inner();
        let identity = inner.identity();
        let manifest = Manifest {
            namespace: Namespace {
                name: identity.name,
                version: identity.version,
                provenance: identity.provenance,
                rollup: <S::Inner as Declare>::Values::rollup(),
                schema: None,
            },
            scope: S::SCOPE,
            mode: inner.mode(),
            stage: inner.stage(),
            reads: inner.reads(),
            languages: inner.languages(),
            content: inner.content(),
            cascade: inner.cascade(),
            api_version: API_VERSION,
        };
        Self {
            scoped,
            manifest,
            driver,
        }
    }

    /// On a runtime of its own: one worker, I/O and timers enabled.
    ///
    /// # Errors
    /// The runtime could not be built.
    pub fn new(scoped: S) -> io::Result<Self> {
        let runtime = Builder::new_multi_thread().worker_threads(1).enable_all().build()?;
        Ok(Self::build(scoped, Driver::Own(runtime)))
    }

    /// On a caller's runtime.
    #[must_use]
    pub fn on(handle: Handle, scoped: S) -> Self {
        Self::build(scoped, Driver::Shared(handle))
    }
}

impl<A: SourceAnnotator> Typed<Source<A>> {
    /// A source annotator on a runtime of its own.
    ///
    /// # Errors
    /// The runtime could not be built.
    pub fn source(annotator: A) -> io::Result<Self> {
        Self::new(Source(annotator))
    }
}

impl<A: NodeAnnotator> Typed<Node<A>> {
    /// A node annotator on a runtime of its own.
    ///
    /// # Errors
    /// The runtime could not be built.
    pub fn node(annotator: A) -> io::Result<Self> {
        Self::new(Node(annotator))
    }
}

impl<A: PartitionAnnotator> Typed<Partition<A>> {
    /// A partition annotator on a runtime of its own.
    ///
    /// # Errors
    /// The runtime could not be built.
    pub fn partition(annotator: A) -> io::Result<Self> {
        Self::new(Partition(annotator))
    }
}

impl<A: GraphAnnotator> Typed<Graph<A>> {
    /// A graph annotator on a runtime of its own.
    ///
    /// # Errors
    /// The runtime could not be built.
    pub fn graph(annotator: A) -> io::Result<Self> {
        Self::new(Graph(annotator))
    }
}

impl<S: Scoped> Annotator for Typed<S> {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure> {
        self.driver.block_on(self.scoped.answer(input))
    }

    /// Every input of the batch in flight at once; the first failure, in input order, fails the batch.
    fn run_batch(&self, inputs: &[Input<'_>]) -> Result<Patch, Failure> {
        let answers = self
            .driver
            .block_on(join_all(inputs.iter().map(|input| self.scoped.answer(input))));
        answers.into_iter().try_fold(Patch::new(), |mut patch, answer| {
            patch.extend(answer?);
            Ok(patch)
        })
    }
}

#[cfg(test)]
mod tests;
