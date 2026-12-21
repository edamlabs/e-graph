//! The arms of the SPARQL family over their stores: the arm through its binary, the client-driven BFS, the ingest race.
//! Oxigraph runs by default; `QLever` and Fuseki need Docker and their images (`make sparql-test`).

mod arm;
mod engines;
mod native;
mod typed;
