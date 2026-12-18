//! egraph SDK: an annotator is a type that declares its namespace and the values it writes, and answers one scope with
//! an `async` run. [`Typed`] turns it into the engine's [`egraph_engine::annotator::Annotator`]: the manifest is derived,
//! never written, and every batch the engine hands in runs its calls concurrently.
//!
//! ```ignore
//! egraph_sdk::values! {
//!     pub struct Chars { chars: u64 => Sum, long: bool => Any }
//! }
//!
//! struct Length;
//! impl Declare for Length {
//!     type Values = Chars;
//!     fn identity(&self) -> Identity { Identity::new("acme.chars", "1", "acme:chars@1") }
//! }
//! impl NodeAnnotator for Length {
//!     async fn run(&self, view: NodeView<'_>) -> Result<Option<Chars>, Failure> {
//!         let chars = view.node.name.chars().count() as u64;
//!         Ok(Some(Chars { chars, long: chars > 40 }))
//!     }
//! }
//!
//! registry.add(Arc::new(Typed::node(Length)?))?;
//! ```

pub mod annotator;
pub mod typed;
pub mod values;

pub use annotator::{
    Declare, GraphAnnotator, Identity, NodeAnnotator, NodeView, PartitionAnnotator, PartitionView, SourceAnnotator,
    SourceView, Targets,
};
pub use egraph_core::model::annotation::Aggregation;
pub use egraph_engine::annotator::{Cascade, Content, Failure, Mode};
pub use serde_json;
pub use typed::Typed;
pub use values::Values;
