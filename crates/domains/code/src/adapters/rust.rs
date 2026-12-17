//! Rust, parsed by `syn`. Functions, measures and `use` resolution follow Archify's Rust helper
//! (`extract/rust/index.mjs` and `extract/rust/src/main.rs` @ 694919b8) so the two graphs compare.
//!
//! A file is parsed alone, so what resolution needs travels in [`Facts::declares`] as records
//! `<tag> <known> <path> [extra]` (tags in `bank::rust`): `path` is the inline-module chain plus the name,
//! `known` whether the item is certainly in the source profile. Imports carry their origin in `level` and the
//! inline-module chain they sit in as `names`. The crate's module tree is walked in [`Scope`], where the
//! manifests are known.

use std::path::Path;

use egraph_engine::Source;
use foldhash::{HashMap, HashMapExt, HashSet, HashSetExt};
use quote::ToTokens;
use syn::parse::Parser;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Arm, Attribute, BinOp, Expr, ExprClosure, ExprLit, ImplItem, Item, ItemFn, ItemUse, Lit, Meta, MetaList,
    MetaNameValue, Pat, Signature, Token, TraitItem, UseTree, Visibility,
};

use crate::adapters::{Entry, Language, Scope, Tree};
use crate::bank::rust as bank;
use crate::facts::{Facts, Function, Import};

/// The Rust language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Rust;

/// Whether an item is part of the source profile: the order is Archify's `and`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Out,
    Open,
    Known,
}

/// A `#[path]` the profile cannot read.
struct Opaque;

impl State {
    fn list(list: &MetaList) -> Vec<Meta> {
        syn::punctuated::Punctuated::<Meta, Token![,]>::parse_terminated
            .parse2(list.tokens.clone())
            .map_or_else(|_| Vec::new(), |metas| metas.into_iter().collect())
    }

    fn name(path: &syn::Path) -> Option<String> {
        path.get_ident().map(ToString::to_string)
    }

    fn not(self) -> Self {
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
    fn cfg(meta: &Meta) -> Self {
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

    fn attr(meta: &Meta) -> Self {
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
    fn of(attrs: &[Attribute]) -> Self {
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
    fn path(meta: &Meta) -> Result<Option<String>, Opaque> {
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

/// The names a `use` tree binds: an alias with the path it stands for, or a glob over a path.
struct UseName {
    alias: Option<String>,
    path: Vec<String>,
    absolute: bool,
}

impl UseName {
    fn of(tree: &UseTree, prefix: &[String], absolute: bool) -> Vec<Self> {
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
    fn written(&self) -> String {
        format!("{}{}", if self.absolute { "::" } else { "" }, self.path.join("::"))
    }
}

/// What a function body shows: Archify's complexity and nesting, and the `use` items inside it.
/// A closure and a nested `fn` are not the function's own, but their `use` items still count.
struct Body<'c> {
    chain: &'c [String],
    complexity: u32,
    depth: u32,
    nesting: u32,
    paused: u32,
    uses: Vec<Import>,
}

impl<'c> Body<'c> {
    fn of(chain: &'c [String], block: &syn::Block) -> Self {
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
                .map(|name| Import {
                    level: bank::LEVEL_BODY,
                    module: name.written(),
                    names: self.chain.to_vec(),
                }),
        );
    }
}

/// One file: the functions, imports and records it declares, with the modules it nests.
struct Walk {
    modpath: Vec<String>,
    chain: Vec<String>,
    facts: Facts,
}

impl Walk {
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

    fn items_declare(&mut self, tag: &str, known: bool, name: &str, extra: Option<&str>) {
        let path = [self.chain.as_slice(), &[name.to_owned()]].concat().join("::");
        let extra = extra.map_or_else(String::new, |extra| format!(" {extra}"));
        self.facts
            .declares
            .push(format!("{tag} {} {path}{extra}", u8::from(known)));
    }

    fn items_function(&mut self, name: String, vis: &Visibility, sig: &Signature, block: &syn::Block) {
        let start = match vis {
            Visibility::Inherited => sig.span(),
            _ => vis.span(),
        };
        let body = Body::of(&self.chain, block);
        self.facts.functions.push(Function {
            name,
            line: Self::items_line(start, false),
            end: Self::items_line(block.span(), true),
            complexity: body.complexity,
            nesting: body.nesting,
        });
        self.facts.imports.extend(body.uses);
    }

    fn items_use(&mut self, item: &ItemUse, state: State) {
        let known = state == State::Known;
        for name in UseName::of(&item.tree, &[], item.leading_colon.is_some()) {
            match (&name.alias, known) {
                (Some(alias), true) => {
                    self.items_declare(bank::USE, true, alias, Some(&name.written()));
                    self.facts.imports.push(Import {
                        level: bank::LEVEL_USE,
                        module: name.written(),
                        names: self.chain.clone(),
                    });
                }
                (Some(alias), false) => self.items_declare(bank::OTHER, false, alias, None),
                (None, _) => self.items_declare(bank::GLOB, known, "*", Some(&name.written())),
            }
        }
    }

    fn items_mod(&mut self, item: &syn::ItemMod, state: State) {
        let name = item.ident.to_string();
        let known = state == State::Known;
        if let Some((_, items)) = &item.content {
            self.items_declare(bank::MOD, known, &name, None);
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
                    self.items_declare(bank::FILE, known, &name, path.as_deref());
                    self.facts.imports.push(Import {
                        level: bank::LEVEL_MOD,
                        module: name,
                        names: self.chain.clone(),
                    });
                }
                Err(Opaque) => self.items_declare(bank::OTHER, known, &name, None),
            }
        }
    }

    fn items_trait(&mut self, item: &syn::ItemTrait, state: State) {
        let name = item.ident.to_string();
        let qualified = self.items_qualify(&name);
        self.items_declare(bank::OTHER, state == State::Known, &name, None);
        item.items.iter().for_each(|member| {
            let TraitItem::Fn(method) = member else { return };
            let (open, Some(block)) = (State::of(&method.attrs).min(state), &method.default) else {
                return;
            };
            (open != State::Out).then(|| {
                let own = format!("{qualified}::{}", method.sig.ident);
                self.items_function(own, &Visibility::Inherited, &method.sig, block);
            });
        });
    }

    fn items_impl(&mut self, item: &syn::ItemImpl, state: State) {
        let owner = item.self_ty.to_token_stream().to_string();
        item.items.iter().for_each(|member| {
            let ImplItem::Fn(method) = member else { return };
            (State::of(&method.attrs).min(state) != State::Out).then(|| {
                let name = format!("{}::{owner}::{}", self.modpath.join("::"), method.sig.ident);
                self.items_function(name, &method.vis, &method.sig, &method.block);
            });
        });
    }

    fn items(&mut self, items: &[Item], state: State) {
        for item in items {
            let state = state.min(State::of(Self::items_attrs(item)));
            let known = state == State::Known;
            match (state, item) {
                (State::Out, _) => {}
                (_, Item::Fn(one)) => {
                    let name = one.sig.ident.to_string();
                    let qualified = self.items_qualify(&name);
                    self.items_function(qualified, &one.vis, &one.sig, &one.block);
                    self.items_declare(bank::FN, known, &name, None);
                }
                (_, Item::Use(one)) => self.items_use(one, state),
                (_, Item::Mod(one)) => self.items_mod(one, state),
                (_, Item::Trait(one)) => self.items_trait(one, state),
                (_, Item::Impl(one)) => self.items_impl(one, state),
                (_, Item::Struct(one)) => {
                    let tag = if known { bank::TYPE } else { bank::OTHER };
                    self.items_declare(tag, known, &one.ident.to_string(), None);
                }
                (_, Item::Enum(one)) => {
                    let tag = if known { bank::TYPE } else { bank::OTHER };
                    self.items_declare(tag, known, &one.ident.to_string(), None);
                }
                (_, Item::Union(one)) => self.items_declare(bank::OTHER, known, &one.ident.to_string(), None),
                (_, Item::Type(one)) => self.items_declare(bank::OTHER, known, &one.ident.to_string(), None),
                (_, Item::Const(one)) => self.items_declare(bank::OTHER, known, &one.ident.to_string(), None),
                (_, Item::Static(one)) => self.items_declare(bank::OTHER, known, &one.ident.to_string(), None),
                _ => {}
            }
        }
    }
}

impl Rust {
    /// Lines as Archify counts them: split on `\r\n`, `\n` or `\r`, a closing terminator adds none.
    fn parse_loc(text: &str) -> u32 {
        let bytes = text.as_bytes();
        let breaks = bytes
            .iter()
            .enumerate()
            .filter(|&(at, &byte)| byte == b'\n' || (byte == b'\r' && bytes.get(at + 1) != Some(&b'\n')))
            .count();
        let open = usize::from(!text.is_empty() && !text.ends_with(['\n', '\r']));
        u32::try_from(breaks + open).unwrap_or(u32::MAX)
    }

    /// The module path a file has in its crate, by where it lies: `src/a/mod.rs` and `src/a.rs` are `a`.
    /// Exact for the layouts Cargo discovers; a `#[path]` module is named as if it were found by its place.
    fn parse_modpath(path: &str) -> Vec<String> {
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

impl Language for Rust {
    fn extensions(&self) -> &'static [&'static str] {
        &["rs"]
    }

    fn manifests(&self) -> &'static [&'static str] {
        &[bank::MANIFEST]
    }

    fn parse(&self, source: &Source) -> Facts {
        let mut walk = Walk {
            modpath: Self::parse_modpath(&source.path),
            chain: Vec::new(),
            facts: Facts {
                loc: Self::parse_loc(&source.text),
                ..Facts::default()
            },
        };
        if let Ok(file) = syn::parse_file(&source.text) {
            walk.items(&file.items, State::Known);
        }
        walk.facts
    }

    fn scope<'a>(&'a self, tree: &'a Tree, files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        Box::new(Project::of(tree, files))
    }
}

/// A declared record of a file, decoded.
struct Record {
    tag: String,
    known: bool,
    chain: Vec<String>,
    name: String,
    extra: Option<String>,
}

impl Record {
    fn of(line: &str) -> Option<Self> {
        let mut parts = line.splitn(4, ' ');
        let (tag, known, path) = (parts.next()?, parts.next()?, parts.next()?);
        let mut chain = path.split("::").map(str::to_owned).collect::<Vec<_>>();
        let name = chain.pop()?;
        Some(Self {
            tag: tag.to_owned(),
            known: known == "1",
            chain,
            name,
            extra: parts.next().map(str::to_owned),
        })
    }
}

/// What a name stands for inside a module.
#[derive(Debug, Clone)]
enum Binding {
    Function(usize),
    Module(usize),
    Type(usize),
    Use(Vec<String>, bool),
    Other,
}

/// A module of a crate: the file it lives in, and the names it binds.
#[derive(Debug)]
struct Module {
    krate: usize,
    file: String,
    parent: Option<usize>,
    known: bool,
    bindings: HashMap<String, Vec<Binding>>,
    globs: Vec<Vec<String>>,
    uncertain: bool,
}

/// A Cargo target that is read: its key, its root file, the crates it can name and its root module.
#[derive(Debug)]
struct Crate {
    key: String,
    file: String,
    deps: HashMap<String, usize>,
    root: Option<usize>,
}

/// The crates of a tree and their module trees, built once per scan.
#[derive(Debug, Default)]
struct Project {
    crates: Vec<Crate>,
    modules: Vec<Module>,
    index: HashMap<String, usize>,
    owners: HashMap<String, Vec<usize>>,
}

/// The features a manifest turns on by default, and everything they name.
struct Features {
    selected: HashSet<String>,
    named: HashSet<String>,
}

impl Features {
    fn of(table: &toml::Table) -> Self {
        let declared = table.get("features").and_then(toml::Value::as_table);
        let mut selected = HashSet::new();
        let mut named = HashSet::new();
        let mut pending = vec!["default".to_owned()];
        while let Some(feature) = pending.pop() {
            let fresh = selected.insert(feature.clone());
            let values = declared
                .and_then(|all| all.get(&feature))
                .and_then(toml::Value::as_array);
            let values = values
                .into_iter()
                .flatten()
                .filter_map(toml::Value::as_str)
                .filter(|_| fresh);
            values.for_each(|value| {
                named.insert(value.to_owned());
                pending.push(value.to_owned());
            });
        }
        Self { selected, named }
    }

    /// Whether an optional dependency is switched on.
    fn names(&self, alias: &str) -> bool {
        self.named
            .iter()
            .any(|value| value == alias || value == &format!("dep:{alias}") || value.starts_with(&format!("{alias}/")))
    }
}

/// A package: its manifest, and the crates its targets make.
struct Package<'t> {
    dir: String,
    table: &'t toml::Table,
    features: Features,
    lib: Option<(usize, String)>,
    own: Vec<usize>,
}

/// Build state of a [`Project`]: the files that exist and the records of each.
struct Build<'a> {
    tree: &'a Tree,
    records: &'a HashMap<&'a str, Vec<Record>>,
    project: Project,
}

impl Build<'_> {
    fn join(parent: &str, part: &str) -> String {
        let joined = [parent, part]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("/");
        joined
            .split('/')
            .try_fold(Vec::new(), |mut out: Vec<&str>, step| match step {
                "" | "." => Some(out),
                ".." => out.pop().map(|_| out),
                step => {
                    out.push(step);
                    Some(out)
                }
            })
            .map_or_else(|| "<outside>".to_owned(), |out| out.join("/"))
    }

    fn dir(file: &str) -> &str {
        file.rsplit_once('/').map_or("", |(dir, _)| dir)
    }

    /// The directory above one, `None` above the root.
    fn up(dir: &str) -> Option<&str> {
        (!dir.is_empty()).then(|| dir.rsplit_once('/').map_or("", |(up, _)| up))
    }

    fn key(krate: usize, file: &str, chain: &[String]) -> String {
        format!("{krate}|{file}|{}", chain.join("::"))
    }

    /// Whether a file is that of `module` or of a module above it.
    fn walk_inside(&self, module: usize, file: &str) -> bool {
        std::iter::successors(Some(module), |&at| self.project.modules[at].parent)
            .any(|at| self.project.modules[at].file == file)
    }

    fn walk_file(&mut self, krate: usize, module: usize, record: &Record, dir: &str, known: bool) -> Binding {
        let file = self.project.modules[module].file.clone();
        let inline = self.project.modules[module]
            .parent
            .is_some_and(|at| self.project.modules[at].file == file);
        let base = if inline { dir } else { Self::dir(&file) };
        let candidates = match &record.extra {
            Some(path) => vec![Self::join(base, path)],
            None => vec![
                Self::join(dir, &format!("{}.rs", record.name)),
                Self::join(dir, &format!("{}/mod.rs", record.name)),
            ],
        };
        let found = candidates
            .into_iter()
            .filter(|path| self.tree.files.contains(path))
            .collect::<Vec<_>>();
        let [child] = found.as_slice() else {
            return Binding::Other;
        };
        match (
            self.walk_inside(module, child),
            self.records.contains_key(child.as_str()),
        ) {
            (false, true) => {
                let stem = Path::new(child)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default();
                let own = match stem {
                    "mod" => Self::dir(child).to_owned(),
                    stem => Self::join(Self::dir(child), stem),
                };
                Binding::Module(self.walk(krate, Some(module), child, &[], &own, known))
            }
            _ => Binding::Other,
        }
    }

    fn walk_bind(&mut self, krate: usize, module: usize, record: &Record, dir: &str) {
        let known = self.project.modules[module].known && record.known;
        let file = self.project.modules[module].file.clone();
        let target = record.extra.as_deref().unwrap_or_default();
        let parts = target
            .trim_start_matches("::")
            .split("::")
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let binding = match record.tag.as_str() {
            bank::FN => Binding::Function(module),
            bank::TYPE if known => Binding::Type(module),
            bank::MOD => {
                let chain = [record.chain.as_slice(), std::slice::from_ref(&record.name)].concat();
                let inner = Self::join(dir, &record.name);
                Binding::Module(self.walk(krate, Some(module), &file, &chain, &inner, known))
            }
            bank::FILE => self.walk_file(krate, module, record, dir, known),
            bank::USE if known => Binding::Use(parts, target.starts_with("::")),
            bank::GLOB => {
                let at = &mut self.project.modules[module];
                if known {
                    at.globs.push(parts);
                } else {
                    at.uncertain = true;
                }
                return;
            }
            _ => Binding::Other,
        };
        self.project.modules[module]
            .bindings
            .entry(record.name.clone())
            .or_default()
            .push(binding);
    }

    /// The module of `file` at `chain`, with every module below it.
    fn walk(
        &mut self,
        krate: usize,
        parent: Option<usize>,
        file: &str,
        chain: &[String],
        dir: &str,
        known: bool,
    ) -> usize {
        let id = self.project.modules.len();
        self.project.modules.push(Module {
            krate,
            file: file.to_owned(),
            parent,
            known,
            bindings: HashMap::new(),
            globs: Vec::new(),
            uncertain: false,
        });
        self.project.index.insert(Self::key(krate, file, chain), id);
        let owners = self.project.owners.entry(file.to_owned()).or_default();
        if !owners.contains(&krate) {
            owners.push(krate);
        }
        let records = self.records;
        records
            .get(file)
            .into_iter()
            .flatten()
            .filter(|record| record.chain == chain)
            .for_each(|record| self.walk_bind(krate, id, record, dir));
        id
    }

    /// The binaries of a package: those Cargo finds by their place, then those its manifest names.
    fn targets_bins(
        &self,
        package: &str,
        dir: &str,
        table: &toml::Table,
        features: &Features,
    ) -> Vec<(String, String)> {
        let main = Self::join(dir, bank::MAIN);
        let base = format!("{}/", Self::join(dir, bank::BIN));
        let found = self.tree.files.iter().filter_map(|file| {
            let rest = file.strip_prefix(&base)?;
            match rest.split('/').collect::<Vec<_>>().as_slice() {
                [one] => Some((one.strip_suffix(".rs")?.to_owned(), file.clone())),
                [name, last] if *last == bank::BIN_MAIN => Some(((*name).to_owned(), file.clone())),
                _ => None,
            }
        });
        let discovered = self
            .tree
            .files
            .contains(&main)
            .then(|| (package.to_owned(), main))
            .into_iter()
            .chain(found)
            .collect::<HashMap<_, _>>();
        let explicit = table.get("bin").and_then(toml::Value::as_array).into_iter().flatten();
        let named = explicit
            .filter_map(|bin| {
                let bin = bin.as_table()?;
                let name = bin.get("name")?.as_str()?.to_owned();
                let wanted = bin
                    .get("required-features")
                    .and_then(toml::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_str)
                    .all(|feature| features.selected.contains(feature));
                let path = bin
                    .get("path")
                    .and_then(toml::Value::as_str)
                    .map(|path| Self::join(dir, path))
                    .or_else(|| discovered.get(&name).cloned())?;
                Some((name, path, wanted))
            })
            .collect::<Vec<_>>();
        let mut all = discovered;
        for (name, path, wanted) in named {
            all.retain(|found, at| *found == name || *at != path);
            if wanted {
                all.insert(name, path);
            } else {
                all.remove(&name);
            }
        }
        let mut sorted = all.into_iter().collect::<Vec<_>>();
        sorted.sort();
        sorted
    }

    fn targets_lib(&self, package: &str, dir: &str, table: &toml::Table) -> Option<(String, String, String)> {
        let lib = table.get("lib").and_then(toml::Value::as_table);
        let text = |key: &str| lib.and_then(|lib| lib.get(key)).and_then(toml::Value::as_str);
        let kinds = lib
            .and_then(|lib| lib.get("crate-type"))
            .and_then(toml::Value::as_array)
            .map_or_else(
                || vec!["lib"],
                |kinds| kinds.iter().filter_map(toml::Value::as_str).collect::<Vec<_>>(),
            );
        let macros = kinds.contains(&"proc-macro")
            || lib
                .and_then(|lib| lib.get("proc-macro"))
                .and_then(toml::Value::as_bool)
                .unwrap_or(false);
        let root = Self::join(dir, text("path").unwrap_or(bank::LIB));
        let name = text("name").unwrap_or(package).replace('-', "_");
        (!macros && self.tree.files.contains(&root)).then(|| (name, kinds.join("+"), root))
    }

    /// Where a dependency lives, written in the manifest or inherited from the workspace.
    fn targets_path(
        alias: &str,
        spec: &toml::Value,
        dir: &str,
        tables: &HashMap<&str, &toml::Table>,
    ) -> Option<String> {
        let spec = spec.as_table()?;
        let local = spec
            .get("path")
            .and_then(toml::Value::as_str)
            .map(|path| Self::join(dir, path));
        let inherited = || {
            let root = std::iter::successors(Some(dir), |at| Self::up(at))
                .find(|at| tables.get(at).is_some_and(|table| table.contains_key("workspace")))?;
            let shared = tables.get(root)?.get("workspace")?.get("dependencies")?.get(alias)?;
            Some(Self::join(root, shared.get("path")?.as_str()?))
        };
        let shared = spec
            .get("workspace")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false)
            .then(inherited)
            .flatten();
        local.or(shared)
    }

    /// The crates a package's targets can name: its path dependencies that have a library, and its own library.
    fn targets_deps(
        package: &Package,
        libs: &HashMap<String, (usize, String)>,
        tables: &HashMap<&str, &toml::Table>,
    ) -> HashMap<String, usize> {
        let table = package.table.get("dependencies").and_then(toml::Value::as_table);
        let declared = table.into_iter().flatten().filter_map(|(alias, spec)| {
            let optional = spec.get("optional").and_then(toml::Value::as_bool).unwrap_or(false);
            let renamed = spec.get("package").is_some();
            let path = Self::targets_path(alias, spec, &package.dir, tables)?;
            let (krate, lib) = libs.get(&path)?;
            (!optional || package.features.names(alias)).then(|| {
                let name = if renamed { alias } else { lib };
                (name.replace('-', "_"), *krate)
            })
        });
        declared
            .chain(package.lib.clone().map(|(krate, lib)| (lib, krate)))
            .collect()
    }

    /// Every target of every package, as crates, and the crates each can name.
    fn targets(&mut self, tables: &[(&str, toml::Table)]) {
        let by_dir = tables
            .iter()
            .map(|(path, table)| (Self::dir(path), table))
            .collect::<HashMap<_, _>>();
        let mut libs: HashMap<String, (usize, String)> = HashMap::new();
        let mut packages = Vec::new();
        for (path, table) in tables {
            let Some(name) = table
                .get("package")
                .and_then(|package| package.get("name"))
                .and_then(toml::Value::as_str)
            else {
                continue;
            };
            let dir = Self::dir(path).to_owned();
            let features = Features::of(table);
            let lib = self.targets_lib(name, &dir, table).map(|(lib, kinds, file)| {
                let at = self.project.crates.len();
                self.project.crates.push(Crate {
                    key: format!("{}{path}#{kinds}:{lib}", bank::KEY),
                    file,
                    deps: HashMap::new(),
                    root: None,
                });
                libs.insert(dir.clone(), (at, lib.clone()));
                (at, lib)
            });
            let mut own = lib.iter().map(|(at, _)| *at).collect::<Vec<_>>();
            for (bin, file) in self.targets_bins(name, &dir, table, &features) {
                own.push(self.project.crates.len());
                self.project.crates.push(Crate {
                    key: format!("{}{path}#bin:{bin}", bank::KEY),
                    file,
                    deps: HashMap::new(),
                    root: None,
                });
            }
            packages.push(Package {
                dir,
                table,
                features,
                lib,
                own,
            });
        }
        for package in &packages {
            let deps = Self::targets_deps(package, &libs, &by_dir);
            for &at in &package.own {
                self.project.crates[at].deps = deps
                    .iter()
                    .filter(|&(_, &dep)| dep != at)
                    .map(|(name, &dep)| (name.clone(), dep))
                    .collect();
            }
        }
    }
}

impl Project {
    fn of(tree: &Tree, files: &[&Entry]) -> Self {
        let records = files
            .iter()
            .map(|entry| {
                let found = entry.1.declares.iter().filter_map(|line| Record::of(line));
                (entry.0.path.as_str(), found.collect::<Vec<_>>())
            })
            .collect::<HashMap<_, _>>();
        let mut manifests = tree
            .notes
            .iter()
            .filter(|(path, _)| path.rsplit('/').next() == Some(bank::MANIFEST))
            .filter_map(|(path, text)| Some((path.as_str(), text.parse::<toml::Table>().ok()?)))
            .collect::<Vec<_>>();
        manifests.sort_by(|a, b| a.0.cmp(b.0));
        let mut build = Build {
            tree,
            records: &records,
            project: Self::default(),
        };
        build.targets(&manifests);
        for at in 0..build.project.crates.len() {
            let file = build.project.crates[at].file.clone();
            let root = records
                .contains_key(file.as_str())
                .then(|| build.walk(at, None, &file, &[], Build::dir(&file), true));
            build.project.crates[at].root = root;
        }
        build.project
    }

    fn resolve_follow(&self, module: usize, binding: &Binding, depth: usize) -> Option<Binding> {
        match binding {
            Binding::Use(parts, absolute) => self.resolve_path(module, parts, *absolute, depth),
            other => Some(other.clone()),
        }
    }

    fn resolve_lookup(&self, module: usize, name: &str, depth: usize) -> Option<Binding> {
        let at = &self.modules[module];
        match (depth > 32, at.bindings.get(name).map(Vec::as_slice)) {
            (true, _) => None,
            (_, Some([only])) => self.resolve_follow(module, only, depth + 1),
            (_, Some(_)) => None,
            _ if at.uncertain => Some(Binding::Other),
            _ => {
                let found = at
                    .globs
                    .iter()
                    .filter_map(|glob| match self.resolve_path(module, glob, false, depth + 1) {
                        Some(Binding::Module(other)) => self.resolve_lookup(other, name, depth + 1),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                match found.as_slice() {
                    [one] => Some(one.clone()),
                    _ => None,
                }
            }
        }
    }

    /// What a path written inside `module` stands for.
    fn resolve_path(&self, module: usize, parts: &[String], absolute: bool, depth: usize) -> Option<Binding> {
        let first = parts.first()?;
        let krate = self.modules[module].krate;
        let root = self.crates[krate].root?;
        let (start, rest) = match first.as_str() {
            "crate" => (Binding::Module(root), &parts[1..]),
            "self" => (Binding::Module(module), &parts[1..]),
            "super" => {
                let up = parts.iter().take_while(|part| *part == "super").count();
                let at = (0..up).try_fold(module, |at, _| self.modules[at].parent)?;
                (Binding::Module(at), &parts[up..])
            }
            name => {
                let origin = if absolute { root } else { module };
                let found = match self.resolve_lookup(origin, name, depth + 1) {
                    Some(found) => found,
                    None if self.modules[origin].bindings.contains_key(name) => return None,
                    None => Binding::Module(self.crates[*self.crates[krate].deps.get(name)?].root?),
                };
                (found, &parts[1..])
            }
        };
        rest.iter().try_fold(start, |current, part| match current {
            Binding::Module(at) => self.resolve_lookup(at, part, depth + 1),
            _ => None,
        })
    }

    /// The file a binding is defined in, for the kinds an import of that level lands on.
    fn resolve_file(&self, binding: Option<Binding>, level: u32) -> Option<String> {
        match (binding?, level) {
            (Binding::Function(at) | Binding::Module(at), _) | (Binding::Type(at), bank::LEVEL_USE) => {
                Some(self.modules[at].file.clone())
            }
            _ => None,
        }
    }

    fn resolve_import(&self, import: &Import, module: usize, from: &str) -> Option<String> {
        let target = import.module.as_str();
        match import.level {
            bank::LEVEL_MOD => self.modules[module]
                .bindings
                .get(target)?
                .iter()
                .find_map(|binding| match binding {
                    Binding::Module(child) if self.modules[*child].file != from => {
                        Some(self.modules[*child].file.clone())
                    }
                    _ => None,
                }),
            level => {
                let parts = target
                    .trim_start_matches("::")
                    .split("::")
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                let live = level == bank::LEVEL_BODY || self.modules[module].known;
                let binding = live
                    .then(|| self.resolve_path(module, &parts, target.starts_with("::"), 0))
                    .flatten();
                self.resolve_file(binding, level)
            }
        }
    }
}

impl Scope for Project {
    fn module(&self, path: &str) -> Option<(String, String)> {
        let owners = self.owners.get(path)?;
        let key = match owners.as_slice() {
            [one] => self.crates[*one].key.clone(),
            _ => format!("{}{path}", bank::SHARED),
        };
        let label = key
            .strip_prefix(bank::KEY)
            .unwrap_or(&key)
            .rsplit('/')
            .next()
            .unwrap_or(&key)
            .to_owned();
        Some((key, label))
    }

    fn keeps(&self, path: &str) -> bool {
        self.crates.is_empty() || self.owners.contains_key(path)
    }

    fn resolve(&self, import: &Import, from: &str) -> Vec<String> {
        self.owners
            .get(from)
            .into_iter()
            .flatten()
            .filter_map(|&krate| self.index.get(&Build::key(krate, from, &import.names)))
            .filter_map(|&module| self.resolve_import(import, module, from))
            .collect()
    }
}
