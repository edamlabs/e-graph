//! The ids the core mints itself: an aggregated unit's and a cycle signal's. A graph may not use their shape.

/// Ids born in the core, never read from a graph.
pub(crate) struct Synthetic;

impl Synthetic {
    const UNITS_SUFFIX: &'static str = "#units";
    const CYCLE_PREFIX: &'static str = "cycle:";

    /// The id of the unit that stands for every unit of a container.
    pub fn units(owner: &str) -> String {
        format!("{owner}{}", Self::UNITS_SUFFIX)
    }

    /// The id of the signal naming a cycle group.
    pub fn cycle(group: usize) -> String {
        format!("{}{group}", Self::CYCLE_PREFIX)
    }

    /// True if a graph id has the shape of a minted one.
    pub fn reserves(id: &str) -> bool {
        id.ends_with(Self::UNITS_SUFFIX) || id.starts_with(Self::CYCLE_PREFIX)
    }
}
