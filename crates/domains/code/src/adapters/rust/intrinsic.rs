//! A function's traits, read from its attributes, visibility, signature and where it is declared.

use std::collections::BTreeSet;

use syn::{Attribute, Signature, Type, Visibility as Vis};

use crate::bank::rust as bank;
use crate::facts::{Callable, Traits, Visibility};

/// Where a function is declared.
pub(crate) enum Site<'a> {
    /// In a file or an inline module: `top` when no module encloses it.
    Free { top: bool },
    /// In an `impl` block of the type `owner`; `of_trait` for `impl Trait for T`.
    Impl { owner: Option<String>, of_trait: bool },
    /// In a `trait` block.
    Trait { owner: &'a str },
}

impl Site<'_> {
    /// The last path segment of an impl's self type, generics dropped; references see through.
    pub(crate) fn owner_of(ty: &Type) -> Option<String> {
        match ty {
            Type::Path(path) => path.path.segments.last().map(|segment| segment.ident.to_string()),
            Type::Reference(one) => Self::owner_of(&one.elem),
            Type::Paren(one) => Self::owner_of(&one.elem),
            Type::Group(one) => Self::owner_of(&one.elem),
            _ => None,
        }
    }
}

impl Traits {
    fn of_visibility(vis: &Vis) -> Visibility {
        match vis {
            Vis::Public(_) => Visibility::Public,
            Vis::Restricted(one) if one.in_token.is_none() && one.path.is_ident(bank::SELF) => Visibility::Private,
            Vis::Restricted(_) => Visibility::Internal,
            Vis::Inherited => Visibility::Private,
        }
    }

    fn of_attribute(attr: &Attribute) -> String {
        attr.path()
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect::<Vec<_>>()
            .join("::")
    }

    /// The traits of a function declared at `site`.
    pub(crate) fn of(site: &Site, attrs: &[Attribute], vis: &Vis, sig: &Signature) -> Self {
        let named = attrs.iter().map(Self::of_attribute).collect::<Vec<_>>();
        let (callable, owner, visibility) = match site {
            Site::Free { .. } => (Callable::Function, None, Self::of_visibility(vis)),
            Site::Impl { owner, of_trait } => (
                Callable::Method,
                owner.clone(),
                if *of_trait {
                    Visibility::Public
                } else {
                    Self::of_visibility(vis)
                },
            ),
            Site::Trait { owner } => (Callable::Method, Some((*owner).to_owned()), Visibility::Public),
        };
        Self {
            callable,
            owner,
            visibility: Some(visibility),
            asynchronous: sig.asyncness.is_some(),
            test: named.iter().any(|name| name.rsplit("::").next() == Some(bank::TEST)),
            entry: matches!(site, Site::Free { top: true }) && sig.ident == bank::ENTRY,
            decorators: named
                .into_iter()
                .filter(|name| name != bank::DOC)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        }
    }
}
