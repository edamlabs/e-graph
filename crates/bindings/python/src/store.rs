//! What a [`crate::driver::Driver`] holds: a Cypher engine, a triple store, or the graph itself as the oracle every
//! driver is held equal to.

use cypher::provider::Provider as CypherProvider;
use kernel::model::graph::Graph;
use port::driver::Driver;
use port::retrieve::{Answer, Reference, Retrieve};
use sparql::provider::Provider as SparqlProvider;

/// One store behind the Python object.
pub enum Store {
    Cypher(CypherProvider),
    Sparql(SparqlProvider),
    /// The last graph ingested, answered in process by [`Reference`]: O(V + E) per question, an oracle, not a store.
    Reference(Option<Box<Graph>>),
}

impl Store {
    /// Ingests `graph` into the store's scope, replacing what the scope held.
    ///
    /// # Errors
    /// The store's refusal, in its words.
    pub async fn ingest(&mut self, graph: Graph) -> Result<(), String> {
        match self {
            Self::Cypher(provider) => Driver::ingest(provider, &graph).await.map_err(|e| e.to_string()),
            Self::Sparql(provider) => provider.ingest(&graph).await.map_err(|e| e.to_string()),
            Self::Reference(held) => {
                *held = Some(Box::new(graph));
                Ok(())
            }
        }
    }

    /// The answer to `request` inside the store's scope.
    ///
    /// # Errors
    /// The store's refusal, in its words; the oracle before any ingest.
    pub async fn retrieve(&self, request: &Retrieve) -> Result<Answer, String> {
        match self {
            Self::Cypher(provider) => Driver::retrieve(provider, request).await.map_err(|e| e.to_string()),
            Self::Sparql(provider) => provider.retrieve(request).await.map_err(|e| e.to_string()),
            Self::Reference(held) => held
                .as_ref()
                .map(|graph| Reference::of(graph).answer(request))
                .ok_or_else(|| "the reference holds no graph: ingest one first".to_owned()),
        }
    }
}
