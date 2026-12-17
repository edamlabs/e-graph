//! Java, parsed by `tree-sitter-java`. Functions, measures, modules and import resolution follow Archify's Java
//! extractor (`extract/java/{functions,imports}.mjs`, `graphs/module.mjs` @ 694919b8) so the two graphs compare.
//!
//! An edge is a resolved type reference, not an import statement, so `parse` records what resolution needs and
//! `scope` resolves it once the whole project is known: the package and the declared types (with their supertypes,
//! static members and visibility) travel in `Facts::declares`; import statements (levels 1 to 3) and every type
//! reference (level 0, its scope context in `names`) in `Facts::imports`.

use std::cell::RefCell;

use egraph_engine::Source;
use foldhash::{HashMap, HashMapExt, HashSet, HashSetExt};
use serde::{Deserialize, Serialize};
use tree_sitter::{Node, Parser, Point};

use crate::adapters::{Entry, Language, Scope, Tree};
use crate::bank::java::{self as bank, field, kind};
use crate::facts::{Facts, Function, Import};
use crate::model::{Kind, Select};

/// The Java language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Java;

/// How an `Import` of this adapter reads, by its `level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Reference,
    Single,
    Static,
    Wildcard,
}

impl Level {
    fn of(level: u32) -> Self {
        match level {
            1 => Self::Single,
            2 => Self::Static,
            3 => Self::Wildcard,
            _ => Self::Reference,
        }
    }

    fn code(self) -> u32 {
        self as u32
    }
}

/// A type name as written, with the declarations whose scope holds it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Site {
    name: String,
    /// The type whose `implements` clause holds it, as an index into the file's types.
    header: Option<usize>,
    /// The types whose member scope holds it, outermost first, as indices into the file's types.
    enclosing: Vec<usize>,
}

/// What a declared type is, as far as member lookup cares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Shape {
    #[default]
    Class,
    Interface,
    Enumeration,
}

/// A type a file declares, outside any block.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Decl {
    name: String,
    full: String,
    /// How many types enclose it.
    depth: usize,
    shape: Shape,
    inheritable: bool,
    private: bool,
    /// Whether the first supertype is a superclass.
    extends: bool,
    supers: Vec<Site>,
    /// Names a static import of this type may bind: static members and member types.
    statics: Vec<String>,
}

/// What a file declares besides its package.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Declared {
    /// Every type parameter and local type name of the file.
    shadowed: Vec<String>,
    types: Vec<Decl>,
}

/// A name and where it sits in the file.
struct Raw {
    name: String,
    start: usize,
    end: usize,
}

/// The extent of a declared type's scopes.
struct Frame {
    body: usize,
    end: usize,
    gap: Option<(usize, usize)>,
    header: Option<(usize, usize)>,
}

impl Frame {
    fn holds(range: Option<(usize, usize)>, raw: &Raw) -> bool {
        range.is_some_and(|(start, end)| start <= raw.start && end >= raw.end)
    }

    fn site(frames: &[Self], raw: &Raw) -> Site {
        Site {
            name: raw.name.clone(),
            header: frames.iter().position(|frame| Self::holds(frame.header, raw)),
            enclosing: frames
                .iter()
                .enumerate()
                .filter(|(_, frame)| Self::holds(Some((frame.body, frame.end)), raw) && !Self::holds(frame.gap, raw))
                .map(|(at, _)| at)
                .collect(),
        }
    }
}

/// First walk of a file: its package, declared types, statements and type references.
struct Declare<'t> {
    bytes: &'t [u8],
    package: String,
    types: Vec<Decl>,
    frames: Vec<Frame>,
    supers: Vec<Vec<Raw>>,
    shadowed: HashSet<String>,
    uncertain: Vec<(usize, usize)>,
    statements: Vec<Import>,
    refs: Vec<Raw>,
}

impl<'t> Declare<'t> {
    fn text(&self, node: Node) -> &'t str {
        node.utf8_text(self.bytes).unwrap_or_default()
    }

    /// A dotted name written as identifiers: `a.b.C`.
    fn dotted(&self, node: Node) -> Option<String> {
        let part = |name: &str| node.child_by_field_name(name).and_then(|child| self.dotted(child));
        match node.kind() {
            kind::IDENTIFIER | kind::TYPE_IDENTIFIER => Some(self.text(node).to_owned()),
            kind::SCOPED_IDENTIFIER => Some(format!("{}.{}", part("scope")?, part("name")?)),
            kind::FIELD_ACCESS => Some(format!("{}.{}", part("object")?, part("field")?)),
            _ => None,
        }
    }

    /// A type's own name: qualifiers joined, type arguments left out.
    fn type_name(&self, node: Node) -> String {
        let mut cursor = node.walk();
        let named = |child: &Node| matches!(child.kind(), kind::TYPE_IDENTIFIER | kind::SCOPED_TYPE | kind::GENERIC);
        match node.kind() {
            kind::SCOPED_TYPE => node
                .named_children(&mut cursor)
                .filter(named)
                .map(|child| self.type_name(child))
                .collect::<Vec<_>>()
                .join("."),
            kind::GENERIC => node
                .named_children(&mut cursor)
                .find(named)
                .map_or_else(String::new, |child| self.type_name(child)),
            _ => self.text(node).to_owned(),
        }
    }

    fn raw(name: String, node: Node) -> Raw {
        Raw {
            name,
            start: node.start_byte(),
            end: node.end_byte(),
        }
    }

    fn has_modifier(node: Option<Node>, word: &str) -> bool {
        node.is_some_and(|modifiers| {
            let mut cursor = modifiers.walk();
            modifiers.children(&mut cursor).any(|child| child.kind() == word)
        })
    }

    fn child_of<'n>(node: Node<'n>, wanted: &str) -> Option<Node<'n>> {
        let mut cursor = node.walk();
        node.children(&mut cursor).find(|child| child.kind() == wanted)
    }

    /// Whether a creation is `outer.new Inner()`, whose type is relative to `outer`.
    fn visit_qualified(node: Node) -> bool {
        let mut at = node;
        while let Some(parent) = at.parent().filter(|parent| parent.kind() == kind::GENERIC) {
            at = parent;
        }
        at.parent().is_some_and(|creation| {
            creation.kind() == kind::CREATION
                && creation.child(0).is_some_and(|first| first.kind() != kind::NEW)
                && creation
                    .child_by_field_name(field::TYPE)
                    .is_some_and(|typ| typ.id() == at.id())
        })
    }

    fn visit_package(&mut self, node: Node) {
        let mut cursor = node.walk();
        let name = node
            .named_children(&mut cursor)
            .find_map(|child| self.dotted(child))
            .unwrap_or_default();
        self.package = name;
    }

    fn visit_import(&mut self, node: Node) {
        let mut cursor = node.walk();
        let name = node.named_children(&mut cursor).find_map(|child| self.dotted(child));
        let level = match (
            Self::child_of(node, kind::STATIC).is_some(),
            Self::child_of(node, kind::ASTERISK).is_some(),
        ) {
            (_, true) => Level::Wildcard,
            (true, false) => Level::Static,
            (false, false) => Level::Single,
        };
        self.statements.extend(name.map(|module| Import {
            level: level.code(),
            module,
            names: Vec::new(),
        }));
    }

    fn visit_shadow(&mut self, node: Node) {
        let mut cursor = node.walk();
        let name = node
            .named_children(&mut cursor)
            .find(|child| child.kind() == kind::TYPE_IDENTIFIER)
            .map(|child| self.text(child).to_owned());
        self.shadowed.extend(name);
    }

    /// A type written in a type position, unless it only names the qualifier of a longer type.
    fn visit_type(&mut self, node: Node) {
        let parent = node.parent();
        let part = match parent.map(|parent| parent.kind()) {
            Some(kind::SCOPED_TYPE | kind::TYPE_PARAMETER) => true,
            Some(kind::GENERIC) => parent.is_some_and(|generic| {
                generic.parent().is_some_and(|up| up.kind() == kind::SCOPED_TYPE)
                    && generic.named_child(0).is_some_and(|first| first.id() == node.id())
            }),
            _ => false,
        };
        if !part && !Self::visit_qualified(node) {
            let raw = Self::raw(self.type_name(node), node);
            self.refs.push(raw);
        }
    }

    fn visit_annotation(&mut self, node: Node) {
        let named = node
            .child_by_field_name(field::NAME)
            .and_then(|name| self.dotted(name).map(|dotted| (dotted, name)));
        let raw = named.map(|(dotted, name)| Self::raw(dotted, name));
        self.refs.extend(raw);
    }

    /// `T::new` names a type; any other method reference does not.
    fn visit_reference(&mut self, node: Node) {
        let named = Self::child_of(node, kind::NEW)
            .and(node.named_child(0))
            .and_then(|first| self.dotted(first).map(|dotted| (dotted, first)));
        let raw = named.map(|(dotted, first)| Self::raw(dotted, first));
        self.refs.extend(raw);
    }

    fn visit_supers(&self, node: Node) -> Vec<Raw> {
        let listed = |holder: Option<Node>| -> Vec<Raw> {
            holder
                .and_then(|holder| Self::child_of(holder, kind::TYPE_LIST))
                .map_or_default(|list| {
                    let mut cursor = list.walk();
                    list.named_children(&mut cursor)
                        .filter(|child| {
                            matches!(child.kind(), kind::TYPE_IDENTIFIER | kind::SCOPED_TYPE | kind::GENERIC)
                        })
                        .map(|child| Self::raw(self.type_name(child), child))
                        .collect()
                })
        };
        let superclass = Self::child_of(node, kind::SUPERCLASS)
            .and_then(|holder| holder.named_child(0))
            .map(|child| Self::raw(self.type_name(child), child));
        superclass
            .into_iter()
            .chain(listed(node.child_by_field_name(field::INTERFACES)))
            .chain(listed(Self::child_of(node, kind::EXTENDS_INTERFACES)))
            .collect()
    }

    /// Names a static import of a type may bind, as `memberNames` of Archify.
    fn visit_statics(&self, node: Node, interface: bool) -> Vec<String> {
        let Some(body) = node.child_by_field_name(field::BODY) else {
            return Vec::new();
        };
        let mut cursor = body.walk();
        let members = body
            .named_children(&mut cursor)
            .flat_map(|child| {
                let mut inner = child.walk();
                match child.kind() {
                    kind::ENUM_MEMBERS => child.named_children(&mut inner).collect::<Vec<_>>(),
                    _ => vec![child],
                }
            })
            .collect::<Vec<_>>();
        members
            .into_iter()
            .flat_map(|member| {
                let modifiers = Self::child_of(member, kind::MODIFIERS);
                let named = |node: Node| {
                    node.child_by_field_name(field::NAME)
                        .map(|name| self.text(name).to_owned())
                };
                let declared = |all: bool| -> Vec<String> {
                    let mut inner = member.walk();
                    let found = member
                        .children(&mut inner)
                        .filter(|child| child.kind() == kind::DECLARATOR)
                        .filter_map(named)
                        .collect::<Vec<_>>();
                    found.into_iter().filter(|_| all).collect()
                };
                match member.kind() {
                    kind::CLASS => named(member)
                        .filter(|_| interface || Self::has_modifier(modifiers, kind::STATIC))
                        .into_iter()
                        .collect(),
                    kind::INTERFACE | kind::ENUM | kind::RECORD | kind::ANNOTATION_TYPE | kind::ENUM_CONSTANT => {
                        named(member).into_iter().collect()
                    }
                    kind::METHOD => named(member)
                        .filter(|_| Self::has_modifier(modifiers, kind::STATIC))
                        .into_iter()
                        .collect(),
                    kind::FIELD => declared(Self::has_modifier(modifiers, kind::STATIC)),
                    kind::CONSTANT => declared(true),
                    _ => Vec::new(),
                }
            })
            .collect()
    }

    /// A declared type: a member when no block holds it, a shadowing local otherwise.
    fn visit_declaration(&mut self, node: Node, owners: &mut Vec<String>, local: bool) -> bool {
        let Some(name) = node
            .child_by_field_name(field::NAME)
            .map(|name| self.text(name).to_owned())
        else {
            return false;
        };
        let modifiers = Self::child_of(node, kind::MODIFIERS);
        if local {
            self.shadowed.insert(name.clone());
            let start = modifiers.map_or(node.start_byte(), |modifiers| modifiers.end_byte());
            self.uncertain.push((start, node.end_byte()));
        } else {
            let join = |tail: &[String]| {
                std::iter::once(self.package.as_str())
                    .chain(owners.iter().map(String::as_str))
                    .chain(tail.iter().map(String::as_str))
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(".")
            };
            let enclosing = join(&[]);
            let shape = match node.kind() {
                kind::INTERFACE | kind::ANNOTATION_TYPE => Shape::Interface,
                kind::ENUM => Shape::Enumeration,
                _ => Shape::Class,
            };
            let interface = shape == Shape::Interface;
            let in_interface = self
                .types
                .iter()
                .find(|decl| decl.full == enclosing)
                .is_some_and(|decl| decl.shape == Shape::Interface);
            let body = match node.kind() {
                kind::RECORD => node.child_by_field_name(field::PARAMETERS),
                _ => node.child_by_field_name(field::BODY),
            };
            let implemented = match node.kind() {
                kind::INTERFACE | kind::ANNOTATION_TYPE => None,
                _ => node.child_by_field_name(field::INTERFACES),
            }
            .map(|clause| (clause.start_byte(), clause.end_byte()));
            self.frames.push(Frame {
                body: body.map_or(node.start_byte(), |body| body.start_byte()),
                end: node.end_byte(),
                gap: implemented.filter(|_| node.kind() == kind::RECORD),
                header: implemented,
            });
            let full = join(std::slice::from_ref(&name));
            let statics = self.visit_statics(node, interface);
            let supers = self.visit_supers(node);
            self.supers.push(supers);
            self.types.push(Decl {
                full,
                name: name.clone(),
                depth: owners.len(),
                shape,
                inheritable: Self::has_modifier(modifiers, kind::PUBLIC)
                    || Self::has_modifier(modifiers, kind::PROTECTED)
                    || in_interface,
                private: Self::has_modifier(modifiers, kind::PRIVATE),
                extends: node.kind() == kind::CLASS && Self::child_of(node, kind::SUPERCLASS).is_some(),
                supers: Vec::new(),
                statics,
            });
        }
        owners.push(name);
        true
    }

    fn visit(&mut self, node: Node, owners: &mut Vec<String>, local: bool) {
        let node_kind = node.kind();
        match node_kind {
            kind::PACKAGE => self.visit_package(node),
            kind::IMPORT => self.visit_import(node),
            kind::TYPE_PARAMETER => self.visit_shadow(node),
            kind::TYPE_IDENTIFIER | kind::SCOPED_TYPE => self.visit_type(node),
            kind::ANNOTATION | kind::MARKER => self.visit_annotation(node),
            kind::REFERENCE => self.visit_reference(node),
            _ => {}
        }
        let declared = kind::TYPES.contains(&node_kind) && self.visit_declaration(node, owners, local);
        let inside = local || kind::LOCAL_SCOPES.contains(&node_kind);
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            let anonymous =
                child.kind() == kind::CLASS_BODY && matches!(node_kind, kind::CREATION | kind::ENUM_CONSTANT);
            if anonymous {
                self.uncertain.push((child.start_byte(), child.end_byte()));
            }
            self.visit(child, owners, inside || anonymous);
        }
        if declared {
            owners.pop();
        }
    }

    /// The package, what the file declares, and its statements followed by its references that are certain.
    fn finish(self) -> (String, Declared, Vec<Import>) {
        let certain = |raw: &Raw| {
            !self
                .uncertain
                .iter()
                .any(|&(start, end)| start <= raw.start && end >= raw.end)
        };
        let references = self.refs.iter().filter(|raw| certain(raw)).map(|raw| {
            let site = Frame::site(&self.frames, raw);
            Import {
                level: Level::Reference.code(),
                module: raw.name.clone(),
                names: vec![serde_json::to_string(&site).unwrap_or_default()],
            }
        });
        let imports = self.statements.iter().cloned().chain(references).collect();
        let types = self
            .types
            .iter()
            .zip(&self.supers)
            .map(|(decl, supers)| Decl {
                supers: supers.iter().map(|raw| Frame::site(&self.frames, raw)).collect(),
                ..decl.clone()
            })
            .collect();
        let mut shadowed = self.shadowed.iter().cloned().collect::<Vec<_>>();
        shadowed.sort_unstable();
        (self.package, Declared { shadowed, types }, imports)
    }
}

/// Complexity and nesting of one body; nested types, functions and anonymous bodies are not its own.
struct Measure {
    complexity: u32,
    nesting: u32,
}

impl Measure {
    fn of(root: Node) -> Self {
        let mut measure = Self {
            complexity: 1,
            nesting: 0,
        };
        measure.visit(root, 0);
        measure
    }

    /// Paths a node adds: loops, branches, handlers, guards, non-default labels, ternaries, `&&` and `||`.
    fn paths(node: Node) -> u32 {
        let node_kind = node.kind();
        u32::from(
            kind::PATHS.contains(&node_kind)
                || (node_kind == kind::SWITCH_LABEL && node.child(0).is_some_and(|first| first.kind() == kind::CASE))
                || (node_kind == kind::BINARY
                    && node
                        .child_by_field_name(field::OPERATOR)
                        .is_some_and(|op| matches!(op.kind(), bank::AND | bank::OR))),
        )
    }

    /// An `else if` keeps the depth of the `if` it continues.
    fn visit(&mut self, node: Node, depth: u32) {
        let node_kind = node.kind();
        if kind::TYPES.contains(&node_kind) || kind::FUNCTIONS.contains(&node_kind) || node_kind == kind::CLASS_BODY {
            return;
        }
        self.complexity += Self::paths(node);
        let next = depth + u32::from(kind::BLOCKS.contains(&node_kind));
        self.nesting = self.nesting.max(next);
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            let continued = node_kind == kind::IF
                && child.kind() == kind::IF
                && node
                    .child_by_field_name(field::ALTERNATIVE)
                    .is_some_and(|alternative| alternative.id() == child.id());
            self.visit(child, if continued { depth } else { next });
        }
    }
}

/// Second walk of a file: every function with a body, named as Archify names it.
struct Collect<'t> {
    bytes: &'t [u8],
    functions: Vec<Function>,
    anonymous: HashMap<String, u32>,
    initializers: HashMap<String, u32>,
}

impl<'t> Collect<'t> {
    fn text(&self, node: Node) -> &'t str {
        node.utf8_text(self.bytes).unwrap_or_default()
    }

    fn line(position: Point) -> u32 {
        u32::try_from(position.row + 1).unwrap_or(u32::MAX)
    }

    /// The tokens of a node written together, comments left out.
    fn tokens(&self, node: Node) -> String {
        match (node.child_count(), node.kind()) {
            (_, kind::LINE_COMMENT | kind::BLOCK_COMMENT) => String::new(),
            (0, _) => self.text(node).to_owned(),
            _ => {
                let mut cursor = node.walk();
                node.children(&mut cursor).map(|child| self.tokens(child)).collect()
            }
        }
    }

    fn walk_contains(node: Node) -> bool {
        let mut cursor = node.walk();
        match node.kind() {
            kind::LAMBDA => true,
            kind::CLASS_BODY => false,
            other if kind::TYPES.contains(&other) => false,
            _ => node.children(&mut cursor).any(Self::walk_contains),
        }
    }

    fn walk_record(&mut self, owners: &[String], name: &str, node: Node, body: Node) {
        let measure = Measure::of(body);
        self.functions.push(Function {
            name: owners
                .iter()
                .map(String::as_str)
                .chain([name])
                .collect::<Vec<_>>()
                .join("."),
            line: Self::line(node.start_position()),
            end: Self::line(node.end_position()),
            complexity: measure.complexity,
            nesting: measure.nesting,
        });
    }

    /// `T`, `T[]`, `T...` of each parameter, as its tokens written together.
    fn walk_signature(&self, parameters: Node) -> String {
        let mut cursor = parameters.walk();
        parameters
            .named_children(&mut cursor)
            .filter_map(|parameter| match parameter.kind() {
                kind::PARAMETER => {
                    let typ = parameter.child_by_field_name(field::TYPE)?;
                    let dims = parameter.child_by_field_name(field::DIMENSIONS);
                    Some(self.tokens(typ) + &dims.map_or_default(|dims| self.tokens(dims)))
                }
                kind::SPREAD => {
                    let mut inner = parameter.walk();
                    let typ = parameter.named_children(&mut inner).find(|child| {
                        !matches!(child.kind(), kind::MODIFIERS | kind::LINE_COMMENT | kind::BLOCK_COMMENT)
                    })?;
                    let dims = Declare::child_of(parameter, kind::DECLARATOR)
                        .and_then(|declarator| declarator.child_by_field_name(field::DIMENSIONS));
                    Some(self.tokens(typ) + &dims.map_or_default(|dims| self.tokens(dims)) + bank::VARARGS)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    fn walk_initializer<'n>(&mut self, node: Node<'n>, owners: &mut Vec<String>, owner: Option<Node<'n>>) {
        let (label, body) = match node.kind() {
            kind::STATIC_INITIALIZER => (bank::STATIC_INITIALIZER, Declare::child_of(node, kind::BLOCK)),
            _ => (bank::INSTANCE_INITIALIZER, Some(node)),
        };
        let Some(body) = body else {
            return;
        };
        let key = owners
            .iter()
            .map(String::as_str)
            .chain([label])
            .collect::<Vec<_>>()
            .join(".");
        let count = self.initializers.entry(key).or_insert(0);
        *count += 1;
        let name = match *count {
            1 => label.to_owned(),
            n => format!("{label}#{n}"),
        };
        self.walk_record(owners, &name, node, body);
        owners.extend([name, bank::LOCALS.to_owned()]);
        let mut cursor = body.walk();
        for child in body.children(&mut cursor) {
            self.walk(child, owners, owner);
        }
        owners.truncate(owners.len() - 2);
    }

    /// A field whose initializer holds a lambda is a function named by the field.
    fn walk_field(&mut self, node: Node, owners: &[String]) {
        let mut cursor = node.walk();
        for declarator in node
            .children(&mut cursor)
            .filter(|child| child.kind() == kind::DECLARATOR)
        {
            let value = declarator
                .child_by_field_name(field::VALUE)
                .filter(|value| Self::walk_contains(*value));
            let name = declarator.child_by_field_name(field::NAME).map(|name| self.text(name));
            if let Some((value, name)) = value.zip(name) {
                let measure = Measure::of(value);
                self.functions.push(Function {
                    name: owners
                        .iter()
                        .map(String::as_str)
                        .chain([name])
                        .collect::<Vec<_>>()
                        .join("."),
                    line: Self::line(declarator.start_position()),
                    end: Self::line(declarator.end_position()),
                    complexity: measure.complexity,
                    nesting: measure.nesting,
                });
            }
        }
    }

    /// An anonymous class is numbered among the anonymous classes of its owner path.
    fn walk_creation<'n>(&mut self, node: Node<'n>, owners: &mut Vec<String>, owner: Option<Node<'n>>) {
        let count = self.anonymous.entry(owners.join(".")).or_insert(0);
        *count += 1;
        let label = format!("<anonymous#{count}>");
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            let body = child.kind() == kind::CLASS_BODY;
            if body {
                owners.push(label.clone());
            }
            self.walk(child, owners, owner);
            if body {
                owners.pop();
            }
        }
    }

    fn walk_function<'n>(&mut self, node: Node<'n>, owners: &mut Vec<String>, owner: Option<Node<'n>>) {
        let Some(body) = node.child_by_field_name(field::BODY) else {
            return;
        };
        let parameters = match node.kind() {
            kind::COMPACT => owner.and_then(|owner| owner.child_by_field_name(field::PARAMETERS)),
            _ => node.child_by_field_name(field::PARAMETERS),
        };
        let name = node
            .child_by_field_name(field::NAME)
            .map_or_default(|name| self.text(name));
        let label = format!(
            "{name}({})",
            parameters.map_or_default(|list| self.walk_signature(list))
        );
        self.walk_record(owners, &label, node, body);
        owners.extend([label, bank::LOCALS.to_owned()]);
        let mut cursor = body.walk();
        for child in body.children(&mut cursor) {
            self.walk(child, owners, owner);
        }
        owners.truncate(owners.len() - 2);
    }

    fn walk<'n>(&mut self, node: Node<'n>, owners: &mut Vec<String>, owner: Option<Node<'n>>) {
        let node_kind = node.kind();
        let initializer = node_kind == kind::STATIC_INITIALIZER
            || (node_kind == kind::BLOCK
                && node
                    .parent()
                    .is_some_and(|parent| matches!(parent.kind(), kind::CLASS_BODY | kind::ENUM_MEMBERS)));
        let anonymous = node_kind == kind::CREATION && Declare::child_of(node, kind::CLASS_BODY).is_some();
        match node_kind {
            _ if initializer => self.walk_initializer(node, owners, owner),
            _ if anonymous => self.walk_creation(node, owners, owner),
            _ if kind::FUNCTIONS.contains(&node_kind) => self.walk_function(node, owners, owner),
            _ => {
                if matches!(node_kind, kind::FIELD | kind::CONSTANT) {
                    self.walk_field(node, owners);
                }
                let label = match node_kind {
                    kind::ENUM_CONSTANT if node.child_by_field_name(field::BODY).is_some() => {
                        node.child_by_field_name(field::NAME)
                    }
                    other if kind::TYPES.contains(&other) => node.child_by_field_name(field::NAME),
                    _ => None,
                }
                .map(|name| self.text(name).to_owned());
                let owner = if kind::TYPES.contains(&node_kind) {
                    Some(node)
                } else {
                    owner
                };
                let pushed = label.is_some();
                owners.extend(label);
                let mut cursor = node.walk();
                for child in node.children(&mut cursor) {
                    self.walk(child, owners, owner);
                }
                if pushed {
                    owners.pop();
                }
            }
        }
    }
}

impl Java {
    /// Lines as Archify counts them: `\n`, `\r\n` or `\r` ends one; a trailing terminator adds none.
    fn parse_loc(text: &str) -> u32 {
        let bytes = text.as_bytes();
        let breaks = bytes
            .iter()
            .enumerate()
            .filter(|&(i, &b)| b == b'\n' || (b == b'\r' && bytes.get(i + 1) != Some(&b'\n')))
            .count();
        let trailing = usize::from(matches!(bytes.last(), Some(b'\n' | b'\r')));
        u32::try_from((breaks + 1 - trailing) * usize::from(!bytes.is_empty())).unwrap_or(u32::MAX)
    }

    /// The directory of a path; empty at the root.
    fn scope_dir(path: &str) -> &str {
        path.rsplit_once('/').map_or("", |(dir, _)| dir)
    }

    /// The conventional source root `src/<set>/java` a path sits under, the deepest one.
    fn scope_root(path: &str) -> Option<&str> {
        let segments = path.split('/').collect::<Vec<_>>();
        let (src, java) = bank::SOURCE_ROOT;
        let at = (0..segments.len().saturating_sub(3))
            .rev()
            .find(|&i| segments[i] == src && !segments[i + 1].is_empty() && segments[i + 2] == java)?;
        let end = segments[..=at + 2].iter().map(|part| part.len() + 1).sum::<usize>() - 1;
        path.get(..end)
    }

    /// Files split by package inside one base: at the first directory below the one every file shares.
    fn scope_split<'p>(base: &str, paths: &[&'p str]) -> Vec<(&'p str, String)> {
        let offset = if base.is_empty() { 0 } else { base.len() + 1 };
        let dirs = paths
            .iter()
            .map(|path| path.get(offset..Self::scope_dir(path).len()).unwrap_or_default())
            .collect::<Vec<_>>();
        let shared = dirs
            .iter()
            .filter(|dir| !dir.is_empty())
            .fold(None::<&str>, |shared, dir| {
                let mut common = shared.unwrap_or(dir);
                while !common.is_empty()
                    && !(dir.starts_with(common) && (dir.len() == common.len() || dir[common.len()..].starts_with('/')))
                {
                    common = common.rsplit_once('/').map_or("", |(head, _)| head);
                }
                Some(common)
            });
        let first = shared
            .filter(|shared| !shared.is_empty())
            .map_or(0, |shared| shared.len() + 1);
        paths
            .iter()
            .zip(&dirs)
            .map(|(path, dir)| {
                let cut = dir
                    .get(first..)
                    .and_then(|rest| rest.find('/'))
                    .map_or(dir.len(), |at| first + at);
                let dir = &dir[..cut];
                let key = match (base.is_empty(), dir.is_empty()) {
                    (false, false) => format!("{base}/{dir}"),
                    (false, true) => base.to_owned(),
                    (true, _) => dir.to_owned(),
                };
                (*path, key)
            })
            .collect()
    }

    /// The module of every file that has one: the Maven or Gradle module owning it when there are several, else
    /// its package split below the shared prefix of its source root.
    fn scope_modules(tree: &Tree, files: &[&Entry]) -> HashMap<String, (String, String)> {
        let select = Select::of();
        let paths = files
            .iter()
            .map(|(source, _)| source.path.as_str())
            .filter(|path| path.contains('/') && select.kind(path) == Kind::Source)
            .collect::<Vec<_>>();
        let builds = tree
            .notes
            .keys()
            .filter(|path| {
                path.rsplit('/')
                    .next()
                    .is_some_and(|name| bank::MANIFESTS.contains(&name))
            })
            .map(|path| Self::scope_dir(path))
            .collect::<HashSet<_>>();
        let owners = paths
            .iter()
            .filter_map(|path| {
                let owner = std::iter::successors(Some(Self::scope_dir(path)), |dir| {
                    (!dir.is_empty()).then(|| Self::scope_dir(dir))
                })
                .find(|dir| builds.contains(dir))?;
                Some((*path, owner))
            })
            .collect::<Vec<_>>();
        let distinct = owners.iter().map(|(_, owner)| *owner).collect::<HashSet<_>>().len();
        let keys: Vec<(&str, String)> = if builds.len() > 1 && distinct > 1 {
            owners
                .into_iter()
                .map(|(path, owner)| (path, owner.to_owned()))
                .collect()
        } else {
            let mut roots: HashMap<&str, Vec<&str>> = HashMap::new();
            paths
                .iter()
                .filter_map(|path| Self::scope_root(path).map(|root| (root, *path)))
                .for_each(|(root, path)| roots.entry(root).or_default().push(path));
            if roots.is_empty() {
                Self::scope_split("", &paths)
            } else {
                roots
                    .iter()
                    .flat_map(|(root, group)| Self::scope_split(root, group))
                    .collect()
            }
        };
        keys.into_iter()
            .map(|(path, key)| {
                let label = if key.is_empty() {
                    bank::ROOT_LABEL.to_owned()
                } else {
                    key.clone()
                };
                (path.to_owned(), (key, label))
            })
            .collect()
    }
}

impl Language for Java {
    fn extensions(&self) -> &'static [&'static str] {
        &["java"]
    }

    fn manifests(&self) -> &'static [&'static str] {
        bank::MANIFESTS
    }

    fn parse(&self, source: &Source) -> Facts {
        let facts = Facts {
            loc: Self::parse_loc(&source.text),
            ..Facts::default()
        };
        let mut parser = Parser::new();
        let tree = parser
            .set_language(&tree_sitter_java::LANGUAGE.into())
            .ok()
            .and_then(|()| parser.parse(&source.text, None))
            .filter(|tree| !tree.root_node().has_error());
        let Some(tree) = tree else {
            return facts;
        };
        let bytes = source.text.as_bytes();
        let root = tree.root_node();
        let mut declare = Declare {
            bytes,
            package: String::new(),
            types: Vec::new(),
            frames: Vec::new(),
            supers: Vec::new(),
            shadowed: HashSet::new(),
            uncertain: Vec::new(),
            statements: Vec::new(),
            refs: Vec::new(),
        };
        declare.visit(root, &mut Vec::new(), false);
        let (package, declared, imports) = declare.finish();
        let mut collect = Collect {
            bytes,
            functions: Vec::new(),
            anonymous: HashMap::new(),
            initializers: HashMap::new(),
        };
        let mut cursor = root.walk();
        for child in root.children(&mut cursor) {
            collect.walk(child, &mut Vec::new(), None);
        }
        collect
            .functions
            .sort_by(|a, b| (a.line, &a.name).cmp(&(b.line, &b.name)));
        Facts {
            functions: collect.functions,
            imports,
            declares: vec![package, serde_json::to_string(&declared).unwrap_or_default()],
            ..facts
        }
    }

    fn scope<'a>(&'a self, tree: &'a Tree, files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        Box::new(Project::of(tree, files))
    }
}

/// A declared type: the file it sits in and its index there.
type At = (usize, usize);

/// A statement of a file, as `import` or `import static`.
struct Statement {
    name: String,
    level: Level,
}

impl Statement {
    fn last(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }
}

/// One file as the project reads it.
struct Unit {
    path: String,
    package: String,
    shadowed: HashSet<String>,
    types: Vec<Decl>,
    statements: Vec<Statement>,
}

/// The member types a type has, with its analysed ancestry.
#[derive(Clone)]
struct Inherited {
    /// Member type names in scope; `true` when an analysed declaration contributes it.
    names: HashMap<String, bool>,
    complete: bool,
    ancestors: Vec<At>,
}

/// A Java project: every declared type indexed by full name, resolved as Archify resolves a type reference.
struct Project {
    units: Vec<Unit>,
    by_path: HashMap<String, usize>,
    index: HashMap<String, Vec<At>>,
    members: HashMap<String, HashSet<String>>,
    modules: HashMap<String, (String, String)>,
    inherited: RefCell<HashMap<At, Inherited>>,
}

impl Project {
    fn of(tree: &Tree, files: &[&Entry]) -> Self {
        let units = files
            .iter()
            .map(|(source, facts)| {
                let declared = facts
                    .declares
                    .get(1)
                    .and_then(|json| serde_json::from_str::<Declared>(json).ok())
                    .unwrap_or_default();
                Unit {
                    path: source.path.clone(),
                    package: facts.declares.first().cloned().unwrap_or_default(),
                    shadowed: declared.shadowed.into_iter().collect(),
                    types: declared.types,
                    statements: facts
                        .imports
                        .iter()
                        .filter(|import| Level::of(import.level) != Level::Reference)
                        .map(|import| Statement {
                            name: import.module.clone(),
                            level: Level::of(import.level),
                        })
                        .collect(),
                }
            })
            .collect::<Vec<_>>();
        let mut index: HashMap<String, Vec<At>> = HashMap::new();
        let mut members: HashMap<String, HashSet<String>> = HashMap::new();
        for (at, unit) in units.iter().enumerate() {
            for (i, decl) in unit.types.iter().enumerate() {
                index.entry(decl.full.clone()).or_default().push((at, i));
                if let Some(owner) = decl
                    .full
                    .strip_suffix(&decl.name)
                    .and_then(|owner| owner.strip_suffix('.'))
                    .filter(|_| decl.depth > 0)
                {
                    members.entry(owner.to_owned()).or_default().insert(decl.name.clone());
                }
            }
        }
        Self {
            by_path: units
                .iter()
                .enumerate()
                .map(|(at, unit)| (unit.path.clone(), at))
                .collect(),
            modules: Java::scope_modules(tree, files),
            units,
            index,
            members,
            inherited: RefCell::new(HashMap::new()),
        }
    }

    fn decl(&self, at: At) -> &Decl {
        &self.units[at.0].types[at.1]
    }

    fn join(package: &str, tail: &str) -> String {
        if package.is_empty() {
            tail.to_owned()
        } else {
            format!("{package}.{tail}")
        }
    }

    /// Declarations of a name, when every type enclosing each of them is declared once.
    fn resolve_lookup(&self, name: &str) -> Vec<At> {
        let candidates = self.index.get(name).cloned().unwrap_or_default();
        let unique = |at: &At| {
            let mut full = self.decl(*at).full.as_str();
            (0..self.decl(*at).depth).all(|_| {
                full = full.rsplit_once('.').map_or("", |(head, _)| head);
                self.index.get(full).is_some_and(|found| found.len() == 1)
            })
        };
        if candidates.iter().all(unique) {
            candidates
        } else {
            Vec::new()
        }
    }

    /// The declaration among `types` that declares the member type `first`, if it binds `name`.
    fn resolve_binding(&self, types: &[At], first: &str, name: &str) -> Option<Vec<At>> {
        let declaring = types
            .iter()
            .filter(|&&at| self.index.contains_key(&format!("{}.{first}", self.decl(at).full)))
            .collect::<Vec<_>>();
        match declaring.as_slice() {
            [] => None,
            [only] => {
                let target = self.resolve_lookup(&format!("{}.{first}", self.decl(**only).full));
                match target.as_slice() {
                    [found] if self.decl(*found).private => None,
                    [found] if name == first && self.decl(*found).inheritable => Some(target),
                    _ => Some(Vec::new()),
                }
            }
            _ => Some(Vec::new()),
        }
    }

    /// The listed JDK type an unresolved supertype name binds, through a single-type import.
    fn resolve_jdk(&self, from: usize, site: &Site) -> Option<&'static [&'static str]> {
        let unit = &self.units[from];
        let first = site.name.split('.').next()?;
        let free = !unit.shadowed.contains(first)
            && site.enclosing.iter().all(|&scope| {
                let inherited = self.resolve_inherited((from, scope));
                !self.index.contains_key(&format!("{}.{first}", unit.types[scope].full))
                    && inherited.complete
                    && !inherited.names.contains_key(first)
            });
        let single = unit
            .statements
            .iter()
            .find(|statement| statement.level == Level::Single && statement.last() == first)?;
        let name = format!("{}{}", single.name, &site.name[first.len()..]);
        bank::JDK_MEMBERS
            .iter()
            .find(|(jdk, _)| *jdk == name)
            .map(|(_, members)| *members)
            .filter(|_| free)
    }

    /// Member type names a type inherits, and whether every supertype is analysed or listed.
    fn resolve_inherited(&self, at: At) -> Inherited {
        if let Some(done) = self.inherited.borrow().get(&at) {
            return done.clone();
        }
        self.inherited.borrow_mut().insert(
            at,
            Inherited {
                names: HashMap::new(),
                complete: false,
                ancestors: Vec::new(),
            },
        );
        let decl = self.decl(at);
        let mut names: HashMap<String, bool> = HashMap::new();
        let mut inherit = |name: &str, analysed: bool| {
            let known = names.get(name).copied().unwrap_or(false);
            names.insert(name.to_owned(), known || analysed);
        };
        if decl.shape == Shape::Enumeration {
            inherit(bank::ENUM_MEMBER, false);
        }
        let mut complete = true;
        let mut ancestors: Vec<At> = Vec::new();
        for site in &decl.supers {
            let targets = self.resolve_targets(at.0, site);
            match targets.as_slice() {
                [only] => {
                    let deeper = self.resolve_inherited(*only);
                    complete &= deeper.complete;
                    for ancestor in std::iter::once(*only).chain(deeper.ancestors.iter().copied()) {
                        if !ancestors.contains(&ancestor) {
                            ancestors.push(ancestor);
                        }
                    }
                    self.members
                        .get(&self.decl(*only).full)
                        .into_iter()
                        .flatten()
                        .for_each(|name| inherit(name, true));
                    deeper
                        .names
                        .iter()
                        .for_each(|(name, analysed)| inherit(name, *analysed));
                }
                [] => match self.resolve_jdk(at.0, site) {
                    Some(listed) => listed.iter().for_each(|name| inherit(name, false)),
                    None => complete = false,
                },
                _ => complete = false,
            }
        }
        let result = Inherited {
            names,
            complete,
            ancestors,
        };
        self.inherited.borrow_mut().insert(at, result.clone());
        result
    }

    /// A name in the header of a class that extends another binds first among that superclass's members.
    fn resolve_header(&self, from: usize, site: &Site, first: &str) -> Option<Vec<At>> {
        let holder = &self.units[from].types[site.header?];
        let superclass = holder.supers.first().filter(|_| holder.extends)?;
        let bases = self.resolve_targets(from, superclass);
        let [base] = bases.as_slice() else {
            return None;
        };
        let inherited = self.resolve_inherited(*base);
        let pool = std::iter::once(*base)
            .chain(inherited.ancestors.iter().copied())
            .collect::<Vec<_>>();
        inherited
            .complete
            .then(|| self.resolve_binding(&pool, first, &site.name))
            .flatten()
    }

    /// The declarations a type name denotes in its scope; empty when it is not certain.
    fn resolve_targets(&self, from: usize, site: &Site) -> Vec<At> {
        let unit = &self.units[from];
        let name = site.name.as_str();
        let first = name.split('.').next().unwrap_or(name);
        if unit.shadowed.contains(first) {
            return Vec::new();
        }
        if let Some(bound) = self.resolve_header(from, site, first) {
            return bound;
        }
        for &scope in site.enclosing.iter().rev() {
            let full = unit.types[scope].full.as_str();
            if let Some(prefix) = self.index.get(&format!("{full}.{first}")) {
                return match prefix.len() {
                    1 => self.resolve_lookup(&format!("{full}.{name}")),
                    _ => Vec::new(),
                };
            }
            let inherited = self.resolve_inherited((from, scope));
            if inherited.names.get(first) == Some(&true) {
                return self
                    .resolve_binding(&inherited.ancestors, first, name)
                    .filter(|_| inherited.complete)
                    .unwrap_or_default();
            }
            if !inherited.complete || inherited.names.contains_key(first) {
                return Vec::new();
            }
        }
        for statement in unit
            .statements
            .iter()
            .filter(|statement| statement.level == Level::Static && statement.last() == first)
        {
            let owners = statement
                .name
                .strip_suffix(first)
                .and_then(|owner| owner.strip_suffix('.'))
                .map_or_default(|owner| self.resolve_lookup(owner));
            let [owner] = owners.as_slice() else {
                return Vec::new();
            };
            let inherited = self.resolve_inherited(*owner);
            if !self.decl(*owner).statics.iter().any(|member| member == first)
                || self.index.contains_key(&statement.name)
                || !inherited.complete
                || inherited.names.contains_key(first)
            {
                return Vec::new();
            }
        }
        let own = unit
            .types
            .iter()
            .enumerate()
            .filter(|(_, decl)| decl.depth == 0 && decl.name == first)
            .map(|(at, _)| (from, at))
            .collect::<Vec<_>>();
        if !own.is_empty() {
            return if name.contains('.') {
                self.resolve_lookup(&Self::join(&unit.package, name))
            } else {
                own
            };
        }
        let singles = unit
            .statements
            .iter()
            .filter(|statement| statement.level == Level::Single && statement.last() == first)
            .collect::<Vec<_>>();
        if let [single] = singles.as_slice() {
            return self.resolve_lookup(&format!("{}{}", single.name, &name[first.len()..]));
        }
        if !singles.is_empty() {
            return Vec::new();
        }
        let qualified = name.contains('.');
        let in_package = Self::join(&unit.package, name);
        if (!qualified || self.index.contains_key(&Self::join(&unit.package, first)))
            && self.index.contains_key(&in_package)
        {
            return self.resolve_lookup(&in_package);
        }
        let hidden = self.index.contains_key(&Self::join(&unit.package, first))
            || unit.statements.iter().any(|statement| {
                statement.level == Level::Wildcard && self.index.contains_key(&format!("{}.{first}", statement.name))
            });
        if qualified && !hidden {
            self.resolve_lookup(name)
        } else {
            Vec::new()
        }
    }
}

impl Scope for Project {
    fn module(&self, path: &str) -> Option<(String, String)> {
        self.modules.get(path).cloned()
    }

    fn resolve(&self, import: &Import, from: &str) -> Vec<String> {
        let Some(&unit) = self.by_path.get(from) else {
            return Vec::new();
        };
        let candidates = match Level::of(import.level) {
            Level::Reference => import
                .names
                .first()
                .and_then(|json| serde_json::from_str::<Site>(json).ok())
                .map_or_default(|site| self.resolve_targets(unit, &site)),
            Level::Single => self.resolve_lookup(&import.module),
            Level::Static => import
                .module
                .rsplit_once('.')
                .and_then(|(owner, member)| {
                    let owners = self.resolve_lookup(owner);
                    matches!(owners.as_slice(), [only] if self.decl(*only).statics.iter().any(|name| name == member))
                        .then_some(owners)
                })
                .unwrap_or_default(),
            Level::Wildcard => Vec::new(),
        };
        match candidates.as_slice() {
            [only] if only.0 != unit => vec![self.units[only.0].path.clone()],
            _ => Vec::new(),
        }
    }
}
