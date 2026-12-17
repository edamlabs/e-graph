//! The code domain's intrinsics as the graph carries them: the declaration, and each file's and function's traits.
//! A flag is written only when true and a word only when known, so absence always means "not" or "cannot say".

use egraph_core::model::annotation::{Namespace, Values};
use serde_json::{Value, json};

use crate::adapters;
use crate::bank::traits as bank;
use crate::facts::{Callable, Facts, Function, Visibility};

/// The intrinsics of code.
pub struct Intrinsics;

impl Intrinsics {
    fn callable(callable: Callable) -> &'static str {
        match callable {
            Callable::Function => bank::FUNCTION,
            Callable::Method => bank::METHOD,
            Callable::Nested => bank::NESTED,
        }
    }

    fn visibility(visibility: Visibility) -> &'static str {
        match visibility {
            Visibility::Public => bank::PUBLIC,
            Visibility::Internal => bank::INTERNAL,
            Visibility::Private => bank::PRIVATE,
        }
    }

    /// The flags that are set, as `true`.
    fn flags<'a>(flags: impl IntoIterator<Item = (&'a str, bool)>) -> impl Iterator<Item = (String, Value)> {
        flags
            .into_iter()
            .filter(|&(_, on)| on)
            .map(|(key, _)| (key.to_owned(), Value::Bool(true)))
    }

    /// What the graph declares: the domain's name, version, provenance and roll-ups.
    #[must_use]
    pub fn declaration() -> Namespace {
        Namespace {
            name: bank::NAME.to_owned(),
            version: bank::VERSION.to_owned(),
            provenance: bank::PROVENANCE.to_owned(),
            rollup: bank::ROLLUP.iter().map(|&(key, how)| (key.to_owned(), how)).collect(),
            schema: None,
        }
    }

    /// A function's traits.
    #[must_use]
    pub fn function(function: &Function) -> Values {
        let traits = &function.traits;
        let words = [
            Some((bank::KIND, json!(Self::callable(traits.callable)))),
            traits.owner.as_ref().map(|owner| (bank::OWNER, json!(owner))),
            traits
                .visibility
                .map(|v| (bank::VISIBILITY, json!(Self::visibility(v)))),
            (!traits.decorators.is_empty()).then(|| (bank::DECORATORS, json!(traits.decorators))),
        ];
        words
            .into_iter()
            .flatten()
            .map(|(key, value)| (key.to_owned(), value))
            .chain(Self::flags([
                (bank::ASYNC, traits.asynchronous),
                (bank::TEST, traits.test),
                (bank::ENTRY, traits.entry),
            ]))
            .collect()
    }

    /// A file's traits: its language, and whether it is an entry, by its own guard or by a function it holds.
    #[must_use]
    pub fn file(path: &str, facts: &Facts) -> Values {
        let entry = facts.entry || facts.functions.iter().any(|f| f.traits.entry);
        adapters::of(path)
            .map(|language| (bank::LANGUAGE.to_owned(), json!(language.name(path))))
            .into_iter()
            .chain(Self::flags([(bank::ENTRY, entry)]))
            .collect()
    }
}
