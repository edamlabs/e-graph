//! The engines' native algorithms, one module per category and one file per engine: the same categories as
//! `kernel::algo`, so an algorithm reads the same way on both sides.

pub mod centrality;
pub mod clustering;
pub mod community;
pub mod components;
pub mod layers;
pub mod paths;
pub mod traversal;
