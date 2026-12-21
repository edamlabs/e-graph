//! The graph algorithms every domain calls, over nodes numbered `0..n`, by category as in the bench arms: the
//! directed graph itself, `traversal` (depths, reach), `components` (strongly connected components, cycles) and
//! `layers` (longest-path heights). A domain numbers its nodes in the order it wants results sorted by.

mod components;
mod digraph;
mod layers;
mod traversal;

pub use components::Components;
pub use digraph::Digraph;

#[cfg(test)]
mod tests;
