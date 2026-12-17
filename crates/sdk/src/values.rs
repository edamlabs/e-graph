//! What an annotator writes: a typed record whose fields are the keys of its namespace, each with the roll-up it
//! declares. [`values!`](crate::values!) writes the type and its declaration from one definition.

use std::collections::BTreeMap;

use egraph_core::model::annotation::Aggregation;
use serde_json::Value;

/// A namespace's values for one target: each field a key, each key's roll-up declared once, on the type.
pub trait Values: Send + 'static {
    /// The roll-up of each key that has one; a key without is written and not aggregated.
    fn rollup() -> BTreeMap<String, Aggregation>;

    /// The values as key and JSON, in declaration order; a `null` is not written.
    ///
    /// # Errors
    /// A field that does not serialize to JSON.
    fn values(&self) -> Result<Vec<(&'static str, Value)>, serde_json::Error>;
}

/// Declare a [`Values`] type: a struct whose every field is a key, `=> Aggregation` naming its roll-up when it has one.
/// An `Option` field left `None` writes nothing.
///
/// ```ignore
/// egraph_sdk::values! {
///     pub struct Risk { score: f64 => Sum, flagged: bool => Any, note: Option<String> }
/// }
/// ```
#[macro_export]
macro_rules! values {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $($field:ident : $ty:ty $(=> $how:ident)?),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        $vis struct $name {
            $(pub $field: $ty),*
        }

        impl $crate::Values for $name {
            fn rollup() -> ::std::collections::BTreeMap<::std::string::String, $crate::Aggregation> {
                let mut rollup = ::std::collections::BTreeMap::new();
                $($(rollup.insert(::std::string::String::from(stringify!($field)), $crate::Aggregation::$how);)?)*
                rollup
            }

            fn values(&self) -> ::std::result::Result<
                ::std::vec::Vec<(&'static str, $crate::serde_json::Value)>,
                $crate::serde_json::Error,
            > {
                ::std::result::Result::Ok(::std::vec![
                    $((stringify!($field), $crate::serde_json::to_value(&self.$field)?)),*
                ])
            }
        }
    };
}
