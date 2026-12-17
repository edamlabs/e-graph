//! The traits of a Java function, read from its modifiers and the type that holds it (`docs/spec/12-INTRINSICS.md`).

use tree_sitter::Node;

use crate::adapters::java::functions::Collect;
use crate::adapters::java::parse::Declare;
use crate::bank::java::{self as bank, field, kind};
use crate::facts::{Callable, Traits, Visibility};

impl Collect<'_> {
    fn traits_has(modifiers: Option<Node>, word: &str) -> bool {
        modifiers.is_some_and(|modifiers| {
            let mut cursor = modifiers.walk();
            modifiers.children(&mut cursor).any(|child| child.kind() == word)
        })
    }

    /// Annotations as written, `@` and arguments dropped, sorted and distinct.
    fn traits_decorators(&self, modifiers: Option<Node>) -> Vec<String> {
        let mut found = modifiers.map_or_default(|modifiers| {
            let mut cursor = modifiers.walk();
            modifiers
                .children(&mut cursor)
                .filter(|child| matches!(child.kind(), kind::MARKER | kind::ANNOTATION))
                .filter_map(|annotation| annotation.child_by_field_name(field::NAME))
                .map(|name| self.text(name).to_owned())
                .collect::<Vec<_>>()
        });
        found.sort();
        found.dedup();
        found
    }

    /// A function the adapter emits that is no declared method (initializer, field lambda): a method of its type.
    pub(crate) fn traits_member(&self, owner: Option<Node>) -> Traits {
        Traits {
            callable: Callable::Method,
            owner: owner
                .and_then(|owner| owner.child_by_field_name(field::NAME))
                .map(|name| self.text(name).to_owned()),
            ..Traits::default()
        }
    }

    /// Traits of a method or constructor; `signature` is its parameter types as the name writes them. An
    /// anonymous class's functions take the nearest named type, which is `owner` as the walk carries it.
    pub(crate) fn traits_function(&self, node: Node, owner: Option<Node>, signature: &str) -> Traits {
        let modifiers = Declare::child_of(node, kind::MODIFIERS);
        let has = |word: &str| Self::traits_has(modifiers, word);
        let in_interface = owner.is_some_and(|owner| matches!(owner.kind(), kind::INTERFACE | kind::ANNOTATION_TYPE));
        let visibility = match (has(kind::PUBLIC), has(kind::PRIVATE), in_interface) {
            (true, _, _) | (false, false, true) => Visibility::Public,
            (false, true, _) => Visibility::Private,
            _ => Visibility::Internal,
        };
        let decorators = self.traits_decorators(modifiers);
        let test = decorators
            .iter()
            .any(|name| bank::TEST_ANNOTATIONS.contains(&name.rsplit(bank::SEGMENT).next().unwrap_or(name)));
        let name = node
            .child_by_field_name(field::NAME)
            .map_or_default(|name| self.text(name));
        Traits {
            visibility: Some(visibility),
            test,
            entry: node.kind() == kind::METHOD
                && name == bank::MAIN
                && has(kind::PUBLIC)
                && has(kind::STATIC)
                && bank::MAIN_SIGNATURES.contains(&signature),
            decorators,
            ..self.traits_member(owner)
        }
    }
}
