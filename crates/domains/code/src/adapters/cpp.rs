//! C++, parsed by `tree-sitter-cpp`. Owns what C shares with it: the walk of a file under a grammar's table
//! ([`Walk`]) and the resolution of includes ([`Includes`]); C++ is the superset, so C borrows from here.
//!
//! Archify drives libclang from a compilation database, which a source-only scan lacks, so there is no reference
//! graph: the rules are Archify's (`extract/cpp/extract.py` @ 694919b8) as far as syntax alone reaches, and
//! the gaps are named here.
//!
//! Gaps against libclang: every preprocessor branch is seen (both arms of an `#ifdef` count, and an include
//! under a false branch yields an edge); macro-generated definitions and macro-obscured ones are not found; types
//! are the text as written, never resolved, so `size_t` is not `unsigned long`; a function template's name omits
//! libclang's `<typename T>`; a function a local class defines inside another function is not found; a `friend`
//! definition is qualified by its class, where libclang qualifies it by the enclosing namespace; a defaulted
//! or deleted member has no body and is not a definition. A `.h` belongs to C: in a C++ tree it is parsed as C,
//! a known limit. A namespace a macro opens (`NS_BEGIN`) is read as a body, so its functions lose the namespace in
//! their name. A template function's line is its declaration's, not its `template<...>` prefix's (Archify's
//! libclang extent may start at the prefix: unconfirmed).

use engine::Source;
use foldhash::{HashMap, HashMapExt, HashSet};
use tree_sitter::{Node, Parser};

use crate::adapters::{Entry, Language, Link, Scope, Tree};
use crate::bank::cpp::{self as bank, Table, field, kind};
use crate::bank::traits;
use crate::facts::cpp::{CppFacts, Include};
use crate::facts::{Callable, Dialect, Extra, Facts, Function, Traits, Visibility};

/// The C++ language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Cpp;

/// One walk of a file under a grammar's table: its functions, measures and includes.
pub struct Walk<'t> {
    table: &'static Table,
    bytes: &'t [u8],
    facts: Facts,
    includes: Vec<Include>,
}

impl<'t> Walk<'t> {
    fn text(&self, node: Node) -> &'t str {
        node.utf8_text(self.bytes).unwrap_or_default()
    }

    fn line(row: usize) -> u32 {
        u32::try_from(row + 1).unwrap_or(u32::MAX)
    }

    fn walk_normalise(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The first name inside a parameter's declarator, never looking into a parameter list.
    fn walk_ident(node: Node) -> Option<Node> {
        match node.kind() {
            kind::IDENTIFIER | kind::FIELD_IDENTIFIER => Some(node),
            kind::PARAMETERS => None,
            _ => {
                let mut cursor = node.walk();
                node.named_children(&mut cursor).find_map(Self::walk_ident)
            }
        }
    }

    /// A parameter as its type is written: its text without its name and its default value.
    fn walk_parameter(&self, param: Node) -> String {
        let end = param
            .child_by_field_name(field::DEFAULT)
            .map_or(param.end_byte(), |default| default.start_byte());
        let name = param
            .child_by_field_name(field::DECLARATOR)
            .and_then(Self::walk_ident)
            .filter(|name| name.end_byte() <= end);
        let (from, to) = name.map_or((end, end), |name| (name.start_byte(), name.end_byte()));
        let slice = |a: usize, b: usize| String::from_utf8_lossy(self.bytes.get(a..b).unwrap_or_default()).into_owned();
        let written = slice(param.start_byte(), from) + &slice(to, end);
        Self::walk_normalise(&written).trim_end_matches(['=', ' ']).to_owned()
    }

    fn walk_parameters(&self, list: Option<Node>) -> String {
        let params = list.map_or_else(Vec::new, |list| {
            let mut cursor = list.walk();
            list.named_children(&mut cursor)
                .filter(|param| param.kind() != kind::COMMENT)
                .map(|param| self.walk_parameter(param))
                .collect::<Vec<_>>()
        });
        match params.as_slice() {
            [only] if only == bank::VOID => String::new(),
            _ => params.join(", "),
        }
    }

    /// The name as written and the parameter list of a declarator, through what only wraps it.
    fn walk_signature(&self, node: Node<'t>) -> Option<(String, Option<Node<'t>>)> {
        match node.kind() {
            wrapper if bank::WRAPPERS.contains(&wrapper) => {
                let mut cursor = node.walk();
                let inner = node
                    .child_by_field_name(field::DECLARATOR)
                    .or_else(|| node.named_children(&mut cursor).last())?;
                self.walk_signature(inner)
            }
            kind::FUNCTION_DECLARATOR => {
                let name = node.child_by_field_name(field::DECLARATOR)?;
                let params = node.child_by_field_name(field::PARAMETERS);
                bank::WRAPPERS
                    .contains(&name.kind())
                    .then(|| self.walk_signature(name))
                    .flatten()
                    .or_else(|| Some((Self::walk_normalise(self.text(name)), params)))
            }
            kind::CONVERSION => {
                let typ = Self::walk_normalise(self.text(node.child_by_field_name(field::TYPE)?));
                let params = node
                    .child_by_field_name(field::DECLARATOR)
                    .and_then(|declarator| declarator.child_by_field_name(field::PARAMETERS));
                Some((format!("operator {typ}"), params))
            }
            _ => None,
        }
    }

    /// The name of a scope node as written, `None` when anonymous.
    fn walk_scope(&self, scope: Node<'t>) -> Option<String> {
        scope
            .child_by_field_name(field::NAME)
            .map(|name| match name.kind() {
                kind::TEMPLATE_TYPE => name.child_by_field_name(field::NAME).unwrap_or(name),
                _ => name,
            })
            .map(|name| Self::walk_normalise(self.text(name)))
    }

    /// The names of the enclosing scopes, outermost first; an anonymous one has none.
    fn walk_prefix(&self, node: Node<'t>) -> Vec<String> {
        let mut scopes = std::iter::successors(node.parent(), Node::parent)
            .filter(|ancestor| self.table.scopes.contains(&ancestor.kind()))
            .filter_map(|scope| self.walk_scope(scope))
            .collect::<Vec<_>>();
        scopes.reverse();
        scopes
    }

    /// The class whose body directly holds a definition, and the member of that body that holds it: a template
    /// wraps the definition without leaving the body.
    fn walk_member(node: Node<'t>) -> Option<(Node<'t>, Node<'t>)> {
        let item = std::iter::successors(Some(node), |item| {
            item.parent().filter(|up| up.kind() == kind::TEMPLATE)
        })
        .last()?;
        let class = item
            .parent()
            .filter(|list| list.kind() == kind::FIELD_LIST)?
            .parent()
            .filter(|class| bank::CLASSES.contains(&class.kind()))?;
        Some((class, item))
    }

    /// The access in effect at a member: the last specifier before it, else the class's default. One forward pass
    /// over the body: tree-sitter's `prev_sibling` restarts from the first child, quadratic on a large class.
    fn walk_access(&self, class: Node<'t>, item: Node<'t>) -> Visibility {
        let mut cursor = item.walk();
        let written = item
            .parent()
            .into_iter()
            .flat_map(|body| body.children(&mut cursor).collect::<Vec<_>>())
            .take_while(|sibling| sibling.id() != item.id())
            .filter(|sibling| sibling.kind() == kind::ACCESS)
            .last()
            .map(|access| self.text(access).trim_end_matches(':'));
        match written {
            Some(bank::PROTECTED) => Visibility::Internal,
            Some(bank::PRIVATE) => Visibility::Private,
            None if class.kind() == kind::CLASS => Visibility::Private,
            Some(_) | None => Visibility::Public,
        }
    }

    /// Whether a free definition is private to its file: `static`, or inside an anonymous namespace.
    fn walk_hidden(&self, node: Node<'t>) -> bool {
        let mut cursor = node.walk();
        let is_static = node
            .children(&mut cursor)
            .any(|child| child.kind() == kind::STORAGE && self.text(child) == bank::STATIC);
        is_static
            || std::iter::successors(node.parent(), Node::parent).any(|ancestor| {
                ancestor.kind() == kind::NAMESPACE && ancestor.child_by_field_name(field::NAME).is_none()
            })
    }

    /// What a definition is: a method of the class holding it or of the last qualifier of its name, else a free
    /// function. A qualified name outside a class tells its owner but not its access.
    fn walk_traits(&self, node: Node<'t>, name: &str, prefix: &[String]) -> Traits {
        let member = Self::walk_member(node);
        let qualifier = name.rsplit_once(bank::SEPARATOR).map(|(head, _)| head);
        let owner = member.and_then(|(class, _)| self.walk_scope(class)).or_else(|| {
            qualifier
                .and_then(|head| head.rsplit(bank::SEPARATOR).next())
                .and_then(|last| last.split('<').next())
                .map(str::to_owned)
        });
        let free = member.is_none() && qualifier.is_none();
        Traits {
            callable: if free { Callable::Function } else { Callable::Method },
            owner,
            visibility: match member {
                Some((class, item)) => Some(self.walk_access(class, item)),
                None if free => Some(if self.walk_hidden(node) {
                    Visibility::Private
                } else {
                    Visibility::Public
                }),
                None => None,
            },
            entry: free && prefix.is_empty() && name == bank::MAIN,
            ..Traits::default()
        }
    }

    /// Complexity and nesting of a definition: every node under it but nested definitions and what is opaque.
    fn walk_measure(&self, node: Node<'t>) -> (u32, u32) {
        let mut cursor = node.walk();
        let mut pending = node
            .children(&mut cursor)
            .map(|child| (child, 0_u32))
            .collect::<Vec<_>>();
        let (mut complexity, mut nesting) = (1, 0);
        while let Some((child, depth)) = pending.pop() {
            let kind = child.kind();
            if kind != kind::FUNCTION && !self.table.opaque.contains(&kind) {
                let depth = depth + u32::from(self.table.deepens.contains(&kind));
                let counts = self.table.branches.contains(&kind)
                    && (kind != kind::CASE || child.child_by_field_name(field::VALUE).is_some());
                complexity += u32::from(counts);
                nesting = nesting.max(depth * u32::from(counts));
                let mut inner = child.walk();
                pending.extend(child.children(&mut inner).map(|grand| (grand, depth)));
            }
        }
        (complexity, nesting)
    }

    /// A definition with a body and a declarator that names it; whether it is one. A macro before a block makes
    /// the grammar read the block as the body of a definition that names nothing: the walk then enters it.
    fn walk_function(&mut self, node: Node<'t>) -> bool {
        let body = node.child_by_field_name(field::BODY);
        let signature = node
            .child_by_field_name(field::DECLARATOR)
            .and_then(|declarator| self.walk_signature(declarator));
        let function = body
            .zip(signature)
            .filter(|_| !node.is_error() && !node.is_missing())
            .map(|(body, (name, params))| {
                let (complexity, nesting) = self.walk_measure(node);
                let prefix = self.walk_prefix(node);
                let traits = self.walk_traits(node, &name, &prefix);
                let mut parts = prefix;
                parts.push(name);
                Function {
                    name: format!("{}({})", parts.join(bank::SEPARATOR), self.walk_parameters(params)),
                    line: Self::line(node.start_position().row),
                    end: Self::line(body.end_position().row),
                    span: Function::span_of(node.byte_range()),
                    complexity,
                    nesting,
                    traits,
                }
            });
        let found = function.is_some();
        self.facts.functions.extend(function);
        found
    }

    fn walk_include(&mut self, node: Node<'t>) {
        let path = node.child_by_field_name(field::PATH);
        let import = path.and_then(|path| match path.kind() {
            kind::QUOTED => Some((true, self.text(path).trim_matches('"'))),
            kind::ANGLED => Some((false, self.text(path).trim_matches(['<', '>']))),
            _ => None,
        });
        self.includes.extend(import.map(|(quoted, module)| Include {
            module: module.to_owned(),
            quoted,
        }));
    }

    /// Every node once, in source order, and the inside of a definition it names not at all.
    fn walk_file(&mut self, root: Node<'t>) {
        let mut cursor = root.walk();
        loop {
            let node = cursor.node();
            match node.kind() {
                kind::FUNCTION if self.walk_function(node) => {}
                kind::INCLUDE => self.walk_include(node),
                _ if cursor.goto_first_child() => continue,
                _ => {}
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return;
                }
            }
        }
    }

    /// Facts of a source under a grammar's table; an unreadable grammar or parse leaves only the lines.
    #[must_use]
    pub fn parse(table: &'static Table, source: &Source) -> Facts {
        let facts = Facts {
            loc: Facts::loc_of(&source.text),
            ..Facts::default()
        };
        let mut parser = Parser::new();
        let Some(tree) = parser
            .set_language(&(table.language)())
            .ok()
            .and_then(|()| parser.parse(&source.text, None))
        else {
            return facts;
        };
        let mut walk = Walk {
            table,
            bytes: source.text.as_bytes(),
            facts,
            includes: Vec::new(),
        };
        walk.walk_file(tree.root_node());
        Facts {
            extra: Extra::Cpp(CppFacts {
                includes: walk.includes,
            }),
            ..walk.facts
        }
    }
}

/// The includes of a project: its files, and every path suffix of them, built once.
pub struct Includes<'a> {
    files: &'a HashSet<String>,
    suffixes: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Includes<'a> {
    /// The index of a tree: each file under every suffix of its path that starts a segment.
    #[must_use]
    pub fn of(tree: &'a Tree) -> Self {
        let mut suffixes: HashMap<&str, Vec<&str>> = HashMap::new();
        tree.files.iter().map(String::as_str).for_each(|path| {
            std::iter::once(path)
                .chain(path.match_indices('/').map(|(at, _)| &path[at + 1..]))
                .for_each(|suffix| suffixes.entry(suffix).or_default().push(path));
        });
        Self {
            files: &tree.files,
            suffixes,
        }
    }

    /// A path joined to a directory and cleaned of `.` and `..`; `None` when it climbs out of the root.
    fn resolve_join(dir: &str, path: &str) -> Option<String> {
        let mut parts: Vec<&str> = Vec::new();
        for part in dir.split('/').chain(path.split('/')).filter(|part| !part.is_empty()) {
            match part {
                "." => {}
                ".." => {
                    parts.pop()?;
                }
                part => parts.push(part),
            }
        }
        Some(parts.join("/"))
    }
}

impl Includes<'_> {
    /// The file an include lands on: beside the includer when quoted, then from the root, then by a unique suffix.
    fn resolve_include(&self, include: &Include, from: &str) -> Option<String> {
        let dir = from.rsplit_once('/').map_or("", |(dir, _)| dir);
        let beside = include
            .quoted
            .then(|| Self::resolve_join(dir, &include.module))
            .flatten();
        let root = Self::resolve_join("", &include.module);
        let exact = beside
            .into_iter()
            .chain(root.clone())
            .find(|path| self.files.contains(path));
        let unique = || {
            root.as_deref()
                .and_then(|root| self.suffixes.get(root))
                .filter(|paths| paths.len() == 1)
                .and_then(|paths| paths.first())
                .map(|path| (*path).to_owned())
        };
        exact.or_else(unique)
    }
}

impl Scope for Includes<'_> {
    fn resolve(&self, facts: &Facts, from: &str) -> Vec<Link> {
        match &facts.extra {
            Extra::Cpp(cpp) => cpp
                .includes
                .iter()
                .filter_map(|include| self.resolve_include(include, from))
                .map(Link::of)
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl Language for Cpp {
    fn name(&self, _path: &str) -> &'static str {
        traits::CPP
    }

    fn extensions(&self) -> &'static [&'static str] {
        bank::CPP.extensions
    }

    fn dialect(&self) -> Dialect {
        Dialect::Include
    }

    fn parse(&self, source: &Source) -> Facts {
        Walk::parse(&bank::CPP, source)
    }

    fn scope<'a>(&'a self, tree: &'a Tree, _files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        Box::new(Includes::of(tree))
    }
}

#[cfg(test)]
mod tests;
