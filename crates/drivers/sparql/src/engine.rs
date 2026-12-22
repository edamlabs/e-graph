//! The providers of the port ([`crate::store::Triplestore`]): one embedded store, one HTTP client over the two
//! containerised ones, and the memory they report.

pub mod docker;
pub mod fuseki;
pub mod http;
pub mod memory;
pub mod qlever;
pub mod remote;
pub mod resource;

use std::path::Path;

use crate::bank::Engine;
use crate::engine::fuseki::FusekiStore;
use crate::engine::memory::MemoryStore;
use crate::engine::qlever::QleverStore;
use crate::error::Result;
use crate::store::Triplestore;

/// Open the engine of `kind`; a container engine starts its container here, its files and `*.cid` records under `work`.
///
/// # Errors
/// The engine could not start.
pub fn open(kind: Engine, work: &Path) -> Result<Box<dyn Triplestore>> {
    let records = work.join("records");
    Ok(match kind {
        Engine::Oxigraph => Box::new(MemoryStore::open()?),
        Engine::Fuseki => Box::new(FusekiStore::open(&records)?),
        Engine::Qlever => Box::new(QleverStore::open(&work.join("qlever"), &records)?),
    })
}
