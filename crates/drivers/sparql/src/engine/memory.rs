//! Oxigraph, embedded: the store lives in this process, so its memory is ours.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use oxigraph::io::RdfFormat;
use oxigraph::model::{GraphName, Term, Triple};
use oxigraph::sparql::{QueryResults, SparqlEvaluator};
use oxigraph::store::Store;

use crate::bank::{OXIGRAPH_VERSION, Update};
use crate::error::{Error, Result};
use crate::resource;
use crate::store::{Row, Triplestore};

/// Oxigraph in memory, no `RocksDB`.
pub struct MemoryStore {
    store: Store,
}

impl MemoryStore {
    /// An empty store.
    ///
    /// # Errors
    /// The store could not be created.
    pub fn open() -> Result<Self> {
        Ok(Self {
            store: Store::new().map_err(|e| Error::Rdf(e.to_string()))?,
        })
    }
}

fn lexical(term: &Term) -> String {
    match term {
        Term::NamedNode(n) => n.as_str().to_owned(),
        Term::BlankNode(b) => b.as_str().to_owned(),
        Term::Literal(l) => l.value().to_owned(),
    }
}

impl MemoryStore {
    fn drop_graph(&self, graph: &GraphName) -> Result<()> {
        let drop = match graph {
            GraphName::NamedNode(name) => Update::DropGraph.text().replace("{graph}", name.as_str()),
            _ => Update::DropDefault.text().to_owned(),
        };
        SparqlEvaluator::new()
            .parse_update(&drop)
            .map_err(|e| Error::Sparql(e.to_string()))?
            .on_store(&self.store)
            .execute()
            .map_err(|e| Error::Sparql(e.to_string()))
    }

    /// Replace one graph with the N-Quads file `path`, read by the bulk loader: what `oxigraph load` does, minus the
    /// disk (this build has no `RocksDB`). The file's quads name their graph; the graph dropped is `graph`.
    ///
    /// # Errors
    /// The file cannot be read or parsed.
    pub fn load_file(&mut self, graph: &GraphName, path: &Path) -> Result<()> {
        self.drop_graph(graph)?;
        let mut loader = self.store.bulk_loader();
        loader
            .load_from_reader(RdfFormat::NQuads, BufReader::new(File::open(path)?))
            .map_err(|e| Error::Rdf(e.to_string()))?;
        loader.commit().map_err(|e| Error::Rdf(e.to_string()))
    }

    /// Replace one graph with `triples`, inserted one transaction at a time (`Store::extend`), the path that is not the
    /// bulk loader: the figure the loader is measured against.
    ///
    /// # Errors
    /// The store refused a quad.
    pub fn insert(&mut self, graph: &GraphName, triples: Vec<Triple>) -> Result<()> {
        self.drop_graph(graph)?;
        self.store
            .extend(triples.into_iter().map(|triple| triple.in_graph(graph.clone())))
            .map_err(|e| Error::Rdf(e.to_string()))
    }
}

impl Triplestore for MemoryStore {
    fn version(&self) -> String {
        format!("oxigraph {OXIGRAPH_VERSION}")
    }

    fn load(&mut self, triples: Vec<Triple>) -> Result<()> {
        self.store.clear().map_err(|e| Error::Rdf(e.to_string()))?;
        let mut loader = self.store.bulk_loader();
        loader
            .load_quads(triples.into_iter().map(|t| t.in_graph(GraphName::DefaultGraph)))
            .map_err(|e| Error::Rdf(e.to_string()))?;
        // ### The bulk loader only publishes its batches on commit.
        loader.commit().map_err(|e| Error::Rdf(e.to_string()))
    }

    fn replace(&mut self, graph: GraphName, triples: Vec<Triple>) -> Result<()> {
        self.drop_graph(&graph)?;
        let mut loader = self.store.bulk_loader();
        loader
            .load_quads(triples.into_iter().map(|t| t.in_graph(graph.clone())))
            .map_err(|e| Error::Rdf(e.to_string()))?;
        loader.commit().map_err(|e| Error::Rdf(e.to_string()))
    }

    fn select(&self, statement: &str) -> Result<Vec<Row>> {
        let prepared = SparqlEvaluator::new()
            .parse_query(statement)
            .map_err(|e| Error::Sparql(e.to_string()))?;
        match prepared
            .on_store(&self.store)
            .execute()
            .map_err(|e| Error::Sparql(e.to_string()))?
        {
            QueryResults::Solutions(solutions) => solutions
                .map(|row| {
                    row.map(|row| {
                        row.iter()
                            .map(|(var, term)| (var.as_str().to_owned(), lexical(term)))
                            .collect()
                    })
                    .map_err(|e| Error::Sparql(e.to_string()))
                })
                .collect(),
            _ => Err(Error::Sparql("the statement is not a SELECT".into())),
        }
    }

    fn rss_kb(&self) -> u64 {
        resource::peak_rss_kb()
    }
}
