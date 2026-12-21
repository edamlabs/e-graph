//! The bench's arms: what each system computes when it names an algorithm, ours (`kernel::algo`) beside the engines'.
//! The drivers (`crates/drivers`) only ingest and retrieve; every native algorithm runs from here, so the mathematical
//! engine behind each system the bench measures is traced in one place, [`algo`].

pub mod algo;
pub mod arm;
pub mod cypher;
pub mod error;
pub mod graphalytics;
pub mod ingest;
pub mod model;
pub mod sparql;
