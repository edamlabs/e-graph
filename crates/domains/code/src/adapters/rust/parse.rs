//! One file parsed alone: its functions, the items it declares and the `use` items it holds.

use egraph_engine::Source;
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Arm, Attribute, BinOp, Expr, ExprClosure, ImplItem, Item, ItemFn, ItemUse, Pat, Signature, TraitItem, UseTree,
    Visibility,
};

use crate::adapters::rust::cfg::{Opaque, State};
use crate::adapters::rust::intrinsic::Site;
use crate::facts::rust::{Item as Declared, Origin, RustFacts, Tag, Use};
use crate::facts::{Extra, Facts, Function, Traits};

/// The names a `use` tree binds: an alias with the path it stands for, or a glob over a path.
pub(crate) struct UseName {
    pub(crate) alias: Option<String>,
    pub(crate) path: Vec<String>,
    pub(crate) absolute: bool,
}

impl UseName {
    pub(crate) fn of(tree: &UseTree, prefix: &[String], absolute: bool) -> Vec<Self> {
        let named = |ident: &syn::Ident, alias: Option<&syn::Ident>| {
            let name = ident.to_string();
            let path = [prefix, &[name.clone()][..usize::from(name != "self")]].concat();
            let own = alias.map_or_else(
                || path.last().cloned().unwrap_or_else(|| name.clone()),
                ToString::to_string,
            );
            let own = match (alias, name == "self") {
                (None, false) => name,
                _ => own,
            };
            Self {
                alias: Some(own),
                path,
                absolute,
            }
        };
        match tree {
            UseTree::Path(step) => Self::of(&step.tree, &[prefix, &[step.ident.to_string()]].concat(), absolute),
            UseTree::Group(group) => group
                .items
                .iter()
                .flat_map(|one| Self::of(one, prefix, absolute))
                .collect(),
            UseTree::Name(one) => vec![named(&one.ident, None)],
            UseTree::Rename(one) => vec![named(&one.ident, Some(&one.rename))],
            UseTree::Glob(_) => vec![Self {
                alias: None,
                path: prefix.to_vec(),
                absolute,
            }],
        }
    }

    /// The path as the `module` of an import: `::` leads an absolute one.
    pub(crate) fn written(&self) -> String {
        format!("{}{}", if self.absolute { "::" } else { "" }, self.path.join("::"))
    }
}

/// What a function body shows: Archify's complexity and nesting, and the `use` items inside it.
/// A closure and a nested `fn` are not the function's own, but their `use` items still count.
pub(crate) struct Body<'c> {
    pub(crate) chain: &'c [String],
    complexity: u32,
    pub(crate) depth: u32,
    nesting: u32,
    paused: u32,
    uses: Vec<Use>,
}

impl<'c> Body<'c> {
    pub(crate) fn of(chain: &'c [String], block: &syn::Block) -> Self {
        let mut body = Self {
            chain,
            complexity: 1,
            depth: 0,
            nesting: 0,
            paused: 0,
            uses: Vec::new(),
        };
        body.visit_block(block);
        body
    }

    fn visit_paused<T>(&mut self, walk: impl FnOnce(&mut Self) -> T) -> T {
        self.paused += 1;
        let out = walk(self);
        self.paused -= 1;
        out
    }

    /// A bare `_` matches anything, with or without a guard: such an arm adds no path.
    fn of_wild(pat: &Pat) -> bool {
        match pat {
            Pat::Wild(_) => true,
            Pat::Guard(guard) => Self::of_wild(&guard.pat),
            _ => false,
        }
    }
}

impl<'ast> Visit<'ast> for Body<'_> {
    fn visit_expr(&mut self, expr: &'ast Expr) {
        let live = self.paused == 0;
        let looping = matches!(expr, Expr::If(_) | Expr::ForLoop(_) | Expr::While(_) | Expr::Loop(_));
        let branch = looping || matches!(expr, Expr::Match(_));
        let joined = matches!(expr, Expr::Binary(op) if matches!(op.op, BinOp::And(_) | BinOp::Or(_)));
        let block = live && branch;
        self.complexity += u32::from(live && (looping || joined));
        self.depth += u32::from(block);
        self.nesting = self.nesting.max(self.depth * u32::from(block));
        visit::visit_expr(self, expr);
        self.depth -= u32::from(block);
    }

    fn visit_arm(&mut self, arm: &'ast Arm) {
        self.complexity += u32::from(self.paused == 0 && !Self::of_wild(&arm.pat));
        visit::visit_arm(self, arm);
    }

    fn visit_expr_closure(&mut self, closure: &'ast ExprClosure) {
        self.visit_paused(|body| visit::visit_expr_closure(body, closure));
    }

    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        self.visit_paused(|body| visit::visit_item_fn(body, item));
    }

    fn visit_item_use(&mut self, item: &'ast ItemUse) {
        let known = State::of(&item.attrs) == State::Known;
        let names = UseName::of(&item.tree, &[], item.leading_colon.is_some());
        self.uses.extend(
            names
                .iter()
                .filter(|_| known)
                .filter(|name| name.alias.is_some())
                .map(|name| Use {
                    origin: Origin::Body,
                    module: name.written(),
                    chain: self.chain.to_vec(),
                    conditional: false,
                }),
        );
    }
}

/// One file: the functions, imports and records it declares, with the modules it nests.
pub(crate) struct Walk<'t> {
    text: &'t str,
    /// Byte offset each line of the text starts at, by `\n` as `proc_macro2` counts them.
    starts: Vec<usize>,
    modpath: Vec<String>,
    pub(crate) chain: Vec<String>,
    pub(crate) facts: Facts,
    rust: RustFacts,
}

impl Walk<'_> {
    fn items_attrs(item: &Item) -> &[Attribute] {
        match item {
            Item::Fn(one) => &one.attrs,
            Item::Mod(one) => &one.attrs,
            Item::Use(one) => &one.attrs,
            Item::Impl(one) => &one.attrs,
            Item::Struct(one) => &one.attrs,
            Item::Enum(one) => &one.attrs,
            Item::Const(one) => &one.attrs,
            Item::Static(one) => &one.attrs,
            Item::Type(one) => &one.attrs,
            Item::Macro(one) => &one.attrs,
            _ => &[],
        }
    }

    /// Bytes a `proc_macro2` position stands for: its column counts chars, the locator counts bytes.
    fn items_offset(&self, at: proc_macro2::LineColumn) -> usize {
        let line = self
            .starts
            .get(at.line.saturating_sub(1))
            .copied()
            .unwrap_or(self.text.len());
        self.text[line..]
            .char_indices()
            .nth(at.column)
            .map_or(self.text.len(), |(offset, _)| line + offset)
    }

    fn items_line(span: proc_macro2::Span, end: bool) -> u32 {
        let at = if end { span.end() } else { span.start() };
        u32::try_from(at.line).unwrap_or(u32::MAX)
    }

    /// A name qualified by the module it sits in, bare at the crate root.
    fn items_qualify(&self, name: &str) -> String {
        if self.modpath.is_empty() {
            name.to_owned()
        } else {
            format!("{}::{name}", self.modpath.join("::"))
        }
    }

    fn items_declare(&mut self, tag: Tag, known: bool, name: &str, target: Option<&str>) {
        self.rust.items.push(Declared {
            tag,
            known,
            chain: self.chain.clone(),
            name: name.to_owned(),
            target: target.map(str::to_owned),
        });
    }

    fn items_function(
        &mut self,
        name: String,
        site: &Site,
        attrs: &[Attribute],
        vis: &Visibility,
        sig: &Signature,
        block: &syn::Block,
    ) {
        let start = match vis {
            Visibility::Inherited => sig.span(),
            _ => vis.span(),
        };
        let body = Body::of(&self.chain, block);
        self.facts.functions.push(Function {
            name,
            line: Self::items_line(start, false),
            end: Self::items_line(block.span(), true),
            span: Function::span_of(self.items_offset(start.start())..self.items_offset(block.span().end())),
            complexity: body.complexity,
            nesting: body.nesting,
            traits: Traits::of(site, attrs, vis, sig),
        });
        self.rust.uses.extend(body.uses);
    }

    fn items_use(&mut self, item: &ItemUse, state: State) {
        let known = state == State::Known;
        for name in UseName::of(&item.tree, &[], item.leading_colon.is_some()) {
            match (&name.alias, known) {
                (Some(alias), true) => {
                    self.items_declare(Tag::Use, true, alias, Some(&name.written()));
                    self.rust.uses.push(Use {
                        origin: Origin::Use,
                        module: name.written(),
                        chain: self.chain.clone(),
                        conditional: false,
                    });
                }
                (Some(alias), false) => self.items_declare(Tag::Other, false, alias, None),
                (None, _) => self.items_declare(Tag::Glob, known, "*", Some(&name.written())),
            }
        }
    }

    fn items_mod(&mut self, item: &syn::ItemMod, state: State) {
        let name = item.ident.to_string();
        let known = state == State::Known;
        if let Some((_, items)) = &item.content {
            self.items_declare(Tag::Module, known, &name, None);
            self.chain.push(name.clone());
            self.modpath.push(name);
            self.items(items, state);
            self.modpath.pop();
            self.chain.pop();
        } else {
            let path = item
                .attrs
                .iter()
                .try_fold(None, |found, attr| match (State::path(&attr.meta), found) {
                    (Ok(Some(_)), Some(_)) | (Err(Opaque), _) => Err(Opaque),
                    (Ok(Some(path)), None) => Ok(Some(path)),
                    (Ok(None), found) => Ok(found),
                });
            match path {
                Ok(path) => {
                    self.items_declare(Tag::File, known, &name, path.as_deref());
                    self.rust.uses.push(Use {
                        origin: Origin::Mod,
                        module: name,
                        chain: self.chain.clone(),
                        conditional: !known,
                    });
                }
                Err(Opaque) => self.items_declare(Tag::Other, known, &name, None),
            }
        }
    }

    fn items_trait(&mut self, item: &syn::ItemTrait, state: State) {
        let name = item.ident.to_string();
        let qualified = self.items_qualify(&name);
        self.items_declare(Tag::Other, state == State::Known, &name, None);
        item.items.iter().for_each(|member| {
            let TraitItem::Fn(method) = member else { return };
            let (open, Some(block)) = (State::of(&method.attrs).min(state), &method.default) else {
                return;
            };
            (open != State::Out).then(|| {
                let own = format!("{qualified}::{}", method.sig.ident);
                self.items_function(
                    own,
                    &Site::Trait { owner: &name },
                    &method.attrs,
                    &Visibility::Inherited,
                    &method.sig,
                    block,
                );
            });
        });
    }

    fn items_impl(&mut self, item: &syn::ItemImpl, state: State) {
        let owner = item.self_ty.to_token_stream().to_string();
        let site = Site::Impl {
            owner: Site::owner_of(&item.self_ty),
            of_trait: item.trait_.is_some(),
        };
        item.items.iter().for_each(|member| {
            let ImplItem::Fn(method) = member else { return };
            (State::of(&method.attrs).min(state) != State::Out).then(|| {
                let name = format!("{}::{owner}::{}", self.modpath.join("::"), method.sig.ident);
                self.items_function(name, &site, &method.attrs, &method.vis, &method.sig, &method.block);
            });
        });
    }

    pub(crate) fn items(&mut self, items: &[Item], state: State) {
        for item in items {
            let state = state.min(State::of(Self::items_attrs(item)));
            let known = state == State::Known;
            match (state, item) {
                (State::Out, _) => {}
                (_, Item::Fn(one)) => {
                    let name = one.sig.ident.to_string();
                    let qualified = self.items_qualify(&name);
                    let site = Site::Free {
                        top: self.chain.is_empty(),
                    };
                    self.items_function(qualified, &site, &one.attrs, &one.vis, &one.sig, &one.block);
                    self.items_declare(Tag::Function, known, &name, None);
                }
                (_, Item::Use(one)) => self.items_use(one, state),
                (_, Item::Mod(one)) => self.items_mod(one, state),
                (_, Item::Trait(one)) => self.items_trait(one, state),
                (_, Item::Impl(one)) => self.items_impl(one, state),
                (_, Item::Struct(one)) => {
                    let tag = if known { Tag::Type } else { Tag::Other };
                    self.items_declare(tag, known, &one.ident.to_string(), None);
                }
                (_, Item::Enum(one)) => {
                    let tag = if known { Tag::Type } else { Tag::Other };
                    self.items_declare(tag, known, &one.ident.to_string(), None);
                }
                (_, Item::Union(one)) => self.items_declare(Tag::Other, known, &one.ident.to_string(), None),
                (_, Item::Type(one)) => self.items_declare(Tag::Other, known, &one.ident.to_string(), None),
                (_, Item::Const(one)) => self.items_declare(Tag::Other, known, &one.ident.to_string(), None),
                (_, Item::Static(one)) => self.items_declare(Tag::Other, known, &one.ident.to_string(), None),
                _ => {}
            }
        }
    }
}

impl<'t> Walk<'t> {
    /// The facts of one file.
    pub(crate) fn of(source: &'t Source) -> Facts {
        let starts = std::iter::once(0)
            .chain(source.text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        let mut walk = Self {
            text: &source.text,
            starts,
            modpath: Self::of_modpath(&source.path),
            chain: Vec::new(),
            facts: Facts {
                loc: Facts::loc_of(&source.text),
                ..Facts::default()
            },
            rust: RustFacts::default(),
        };
        if let Ok(file) = syn::parse_file(&source.text) {
            walk.items(&file.items, State::Known);
        }
        Facts {
            extra: Extra::Rust(walk.rust),
            ..walk.facts
        }
    }

    /// The module path a file has in its crate, by where it lies: `src/a/mod.rs` and `src/a.rs` are `a`.
    /// Exact for the layouts Cargo discovers; a `#[path]` module is named as if it were found by its place.
    fn of_modpath(path: &str) -> Vec<String> {
        let parts = path.split('/').collect::<Vec<_>>();
        let below = parts.iter().rposition(|part| *part == "src").map_or(0, |at| at + 1);
        let rest = match &parts[below..] {
            ["bin", _] => return Vec::new(),
            ["bin", _, tail @ ..] => tail.to_vec(),
            rest => rest.to_vec(),
        };
        let Some((file, dirs)) = rest.split_last() else {
            return Vec::new();
        };
        let stem = file.strip_suffix(".rs").unwrap_or(file);
        let named = |names: &[&str]| dirs.iter().chain(names.iter()).map(|&part| part.to_owned()).collect();
        match (dirs.is_empty(), stem) {
            (true, "lib" | "main") => Vec::new(),
            (_, "mod") => named(&[]),
            _ => named(&[stem]),
        }
    }
}
