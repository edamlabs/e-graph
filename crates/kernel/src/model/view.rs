//! `view/0.1`: how to read a graph — roles, strategy, metrics, limits, theme.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The schema tag this core reads.
pub const SCHEMA: &str = "view/0.1";

/// The only document that changes when the domain changes.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub schema: String,
    pub roles: BTreeMap<String, Role>,
    pub strategy: Strategy,
    #[serde(default)]
    pub metrics: Metrics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<Limits>,
    /// Which extrinsic annotations the projection carries; none when absent: they load on demand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotations: Option<Preload>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Value>,
}

/// The namespaces whose annotations ride the projection from the first draw: their names, or `*` for all.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preload {
    #[serde(default)]
    pub preload: Vec<String>,
}

impl Preload {
    /// The wildcard that preloads every namespace.
    pub const ALL: &'static str = "*";

    /// Whether the projection carries namespace `name`.
    #[must_use]
    pub fn wants(&self, name: &str) -> bool {
        self.preload.iter().any(|n| n == Self::ALL || n == name)
    }
}

impl View {
    /// Whether the projection carries the annotations of namespace `name`.
    #[must_use]
    pub fn preloads(&self, name: &str) -> bool {
        self.annotations.as_ref().is_some_and(|p| p.wants(name))
    }
}

/// The visual part a label plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Container,
    Unit,
    Element,
}

/// How the graph becomes a tree, with each strategy's own parameters.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Strategy {
    #[serde(rename_all = "camelCase")]
    DependencyLayers {
        relations: Vec<String>,
        #[serde(default)]
        emit_cycle_signals: bool,
        /// The prop whose text breaks growth ties by alphabet; the node's name when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tiebreak: Option<String>,
    },
    Containment,
    /// A process: `A → B` means B follows A.
    Flow {
        relations: Vec<String>,
    },
    /// Associations: `A → B` means A and B go together, either way.
    Communities {
        relations: Vec<String>,
    },
}

impl Strategy {
    /// The name the projection carries.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::DependencyLayers { .. } => "dependency-layers",
            Self::Containment => "containment",
            Self::Flow { .. } => "flow",
            Self::Communities { .. } => "communities",
        }
    }
}

/// Which node metric gives each size and the element order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_order: Option<String>,
}

/// Bounds the cut applies; none means everything is visible.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Limits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_budget: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_budget: Option<u32>,
}

/// Explicit containers to open or close; takes precedence over depth.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Cut {
    #[serde(default)]
    pub expanded: Vec<String>,
    #[serde(default)]
    pub collapsed: Vec<String>,
}
