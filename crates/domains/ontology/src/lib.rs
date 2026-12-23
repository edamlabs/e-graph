//! The ontology domain: OWL, RDFS and SKOS files read as ontologies (containers) of classes nested by their primary
//! superclass, each holding its term (a unit) whose relations are every superclass and restriction.

pub mod adapters;
pub mod bank;
pub mod engine;
pub mod facts;
pub mod model;
pub mod rules;
pub mod view;
