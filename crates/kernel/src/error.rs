//! Typed failures with a stable code: the core never panics on bad input.

use std::fmt;

/// Stable identifier of a failure, the part a caller may match on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Code {
    UnsupportedSchema,
    DuplicateId,
    UnknownParent,
    ContainmentCycle,
    UnknownRole,
    RoleViolation,
    UnknownEdgeNode,
    UnknownSignalNode,
    UnknownCutNode,
    InvalidWeight,
    InvalidMetric,
    DuplicateNamespace,
    UndeclaredNamespace,
    UnknownAnnotationNode,
    InvalidRollup,
    DigestMismatch,
    UndeclaredIntrinsics,
    ReservedNamespace,
    UnknownNode,
    EmptyLabel,
    ReservedId,
}

impl Code {
    /// The code as written on the wire and on stderr.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnsupportedSchema => "unsupported-schema",
            Self::DuplicateId => "duplicate-id",
            Self::UnknownParent => "unknown-parent",
            Self::ContainmentCycle => "containment-cycle",
            Self::UnknownRole => "unknown-role",
            Self::RoleViolation => "role-violation",
            Self::UnknownEdgeNode => "unknown-edge-node",
            Self::UnknownSignalNode => "unknown-signal-node",
            Self::UnknownCutNode => "unknown-cut-node",
            Self::InvalidWeight => "invalid-weight",
            Self::InvalidMetric => "invalid-metric",
            Self::DuplicateNamespace => "duplicate-namespace",
            Self::UndeclaredNamespace => "undeclared-namespace",
            Self::UnknownAnnotationNode => "unknown-annotation-node",
            Self::InvalidRollup => "invalid-rollup",
            Self::DigestMismatch => "digest-mismatch",
            Self::UndeclaredIntrinsics => "undeclared-intrinsics",
            Self::ReservedNamespace => "reserved-namespace",
            Self::UnknownNode => "unknown-node",
            Self::EmptyLabel => "empty-label",
            Self::ReservedId => "reserved-id",
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A failure: its code and a message naming the offending item.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct Error {
    pub code: Code,
    pub message: String,
}

impl Error {
    pub(crate) fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
