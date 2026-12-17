//! The source profile of the reference host: which items a `cfg`, `cfg_attr` or `#[path]` keeps.

use syn::parse::Parser;
use syn::{Attribute, Expr, ExprLit, Lit, Meta, MetaList, MetaNameValue, Token};

use crate::bank::rust as bank;

/// Whether an item is part of the source profile: the order is Archify's `and`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum State {
    Out,
    Open,
    Known,
}

/// A `#[path]` the profile cannot read.
pub(crate) struct Opaque;

impl State {
    fn list(list: &MetaList) -> Vec<Meta> {
        syn::punctuated::Punctuated::<Meta, Token![,]>::parse_terminated
            .parse2(list.tokens.clone())
            .map_or_else(|_| Vec::new(), |metas| metas.into_iter().collect())
    }

    pub(crate) fn name(path: &syn::Path) -> Option<String> {
        path.get_ident().map(ToString::to_string)
    }

    pub(crate) fn not(self) -> Self {
        match self {
            Self::Out => Self::Known,
            Self::Open => Self::Open,
            Self::Known => Self::Out,
        }
    }

    fn cfg_name(name: &str) -> Self {
        match name {
            "test" => Self::Out,
            name if bank::CFG.contains(&name) => Self::Known,
            name if bank::CFG_OFF.contains(&name) => Self::Out,
            _ => Self::Open,
        }
    }

    fn cfg_pair(pair: &MetaNameValue) -> Self {
        let (
            Some(key),
            Expr::Lit(ExprLit {
                lit: Lit::Str(value), ..
            }),
        ) = (Self::name(&pair.path), &pair.value)
        else {
            return Self::Open;
        };
        let fixed = |key: &str| {
            bank::CFG_KEYS.contains(&key) || bank::CFG.iter().any(|set| set.starts_with(&format!("{key}=")))
        };
        match key.as_str() {
            "feature" => Self::Open,
            key if fixed(key) && bank::CFG.contains(&format!("{key}=\"{}\"", value.value()).as_str()) => Self::Known,
            key if fixed(key) => Self::Out,
            _ => Self::Open,
        }
    }

    fn cfg_list(list: &MetaList) -> Self {
        let states = Self::list(list).iter().map(Self::cfg).collect::<Vec<_>>();
        match (Self::name(&list.path).as_deref(), states.as_slice()) {
            (Some("all"), _) => states.iter().fold(Self::Known, |all, &one| all.min(one)),
            (Some("any"), _) => states.iter().copied().max().unwrap_or(Self::Out),
            (Some("not"), &[one]) => one.not(),
            _ => Self::Open,
        }
    }

    /// The state a `cfg` predicate gives.
    pub(crate) fn cfg(meta: &Meta) -> Self {
        match meta {
            Meta::Path(path) => Self::name(path).map_or(Self::Open, |name| Self::cfg_name(&name)),
            Meta::NameValue(pair) => Self::cfg_pair(pair),
            Meta::List(list) => Self::cfg_list(list),
        }
    }

    fn attr_known(path: &syn::Path) -> Self {
        let known = path
            .segments
            .first()
            .is_some_and(|first| bank::ATTRIBUTES.contains(&first.ident.to_string().as_str()));
        if known { Self::Known } else { Self::Open }
    }

    fn attr_conditional(meta: &Meta) -> Self {
        let Meta::List(list) = meta else { return Self::Open };
        let items = Self::list(list);
        let Some((condition, nested)) = items.split_first() else {
            return Self::Open;
        };
        let condition = Self::cfg(condition);
        match condition {
            Self::Out => Self::Known,
            _ => nested.iter().fold(Self::Known, |state, one| {
                let selected = Self::attr(one);
                let lifted = match (condition, selected, one.path().is_ident("path")) {
                    (Self::Open, Self::Known, false) => Self::Known,
                    (Self::Open, _, _) => Self::Open,
                    _ => selected,
                };
                state.min(lifted)
            }),
        }
    }

    pub(crate) fn attr(meta: &Meta) -> Self {
        match (Self::name(meta.path()).as_deref(), meta) {
            (Some("cfg"), Meta::List(list)) => match Self::list(list).as_slice() {
                [one] => Self::cfg(one),
                _ => Self::Open,
            },
            (Some("cfg"), _) => Self::Open,
            (Some("test" | "bench"), _) => Self::Out,
            (Some("cfg_attr"), _) => Self::attr_conditional(meta),
            _ => Self::attr_known(meta.path()),
        }
    }

    /// The state of an item from its attributes alone.
    pub(crate) fn of(attrs: &[Attribute]) -> Self {
        attrs
            .iter()
            .fold(Self::Known, |state, attr| state.min(Self::attr(&attr.meta)))
    }

    fn path_conditional(list: &MetaList) -> Result<Option<String>, Opaque> {
        let items = Self::list(list);
        let (condition, nested) = items.split_first().ok_or(Opaque)?;
        match Self::cfg(condition) {
            Self::Out => Ok(None),
            state => nested.iter().try_fold(None, |found, one| {
                let named = one.path().is_ident("path") || one.path().is_ident("cfg_attr");
                match (state, Self::path(one)?) {
                    (Self::Open, _) if named => Err(Opaque),
                    (Self::Known, Some(_)) if found.is_some() => Err(Opaque),
                    (Self::Known, Some(path)) => Ok(Some(path)),
                    _ => Ok(found),
                }
            }),
        }
    }

    /// The `#[path]` a `mod x;` is declared with, when the attribute names one.
    pub(crate) fn path(meta: &Meta) -> Result<Option<String>, Opaque> {
        match (Self::name(meta.path()).as_deref(), meta) {
            (
                Some("path"),
                Meta::NameValue(MetaNameValue {
                    value: Expr::Lit(ExprLit {
                        lit: Lit::Str(path), ..
                    }),
                    ..
                }),
            ) => Ok(Some(path.value())),
            (Some("path"), _) => Err(Opaque),
            (Some("cfg_attr"), Meta::List(list)) => Self::path_conditional(list),
            _ => Ok(None),
        }
    }
}
