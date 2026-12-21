//! What a graph becomes before an engine takes it: flat rows, the counts an import is checked against, the CSV files
//! of the engines' own importers and the container the offline import runs in.

pub mod counts;
pub mod csv;
pub mod flat;
pub mod native;

#[cfg(test)]
mod tests;
