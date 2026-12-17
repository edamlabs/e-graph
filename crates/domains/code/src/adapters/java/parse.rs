//! The first walk of a file: its package, declared types, import statements and type references.

use foldhash::{HashSet, HashSetExt};
use serde::{Deserialize, Serialize};
use tree_sitter::Node;

use crate::bank::java::{field, kind};
use crate::facts::Import;

/// How an `Import` of this adapter reads, by its `level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    Reference,
    Single,
    Static,
    Wildcard,
}

impl Level {
    pub(crate) fn of(level: u32) -> Self {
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
pub(crate) struct Site {
    pub(crate) name: String,
    /// The type whose `implements` clause holds it, as an index into the file's types.
    pub(crate) header: Option<usize>,
    /// The types whose member scope holds it, outermost first, as indices into the file's types.
    pub(crate) enclosing: Vec<usize>,
}

/// What a declared type is, as far as member lookup cares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Shape {
    #[default]
    Class,
    Interface,
    Enumeration,
}

/// A type a file declares, outside any block.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Decl {
    pub(crate) name: String,
    pub(crate) full: String,
    /// How many types enclose it.
    pub(crate) depth: usize,
    pub(crate) shape: Shape,
    pub(crate) inheritable: bool,
    pub(crate) private: bool,
    /// Whether the first supertype is a superclass.
    pub(crate) extends: bool,
    pub(crate) supers: Vec<Site>,
    /// Names a static import of this type may bind: static members and member types.
    pub(crate) statics: Vec<String>,
}

/// What a file declares besides its package.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Declared {
    /// Every type parameter and local type name of the file.
    pub(crate) shadowed: Vec<String>,
    pub(crate) types: Vec<Decl>,
}

/// A name and where it sits in the file.
pub(crate) struct Raw {
    pub(crate) name: String,
    start: usize,
    pub(crate) end: usize,
}

/// The extent of a declared type's scopes.
pub(crate) struct Frame {
    pub(crate) body: usize,
    pub(crate) end: usize,
    gap: Option<(usize, usize)>,
    pub(crate) header: Option<(usize, usize)>,
}

impl Frame {
    pub(crate) fn holds(range: Option<(usize, usize)>, raw: &Raw) -> bool {
        range.is_some_and(|(start, end)| start <= raw.start && end >= raw.end)
    }

    pub(crate) fn site(frames: &[Self], raw: &Raw) -> Site {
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
pub(crate) struct Declare<'t> {
    pub(crate) bytes: &'t [u8],
    pub(crate) package: String,
    pub(crate) types: Vec<Decl>,
    frames: Vec<Frame>,
    pub(crate) supers: Vec<Vec<Raw>>,
    pub(crate) shadowed: HashSet<String>,
    uncertain: Vec<(usize, usize)>,
    pub(crate) statements: Vec<Import>,
    refs: Vec<Raw>,
}

impl<'t> Declare<'t> {
    /// An empty walk over the bytes of a file.
    pub(crate) fn of(bytes: &'t [u8]) -> Self {
        Self {
            bytes,
            package: String::new(),
            types: Vec::new(),
            frames: Vec::new(),
            supers: Vec::new(),
            shadowed: HashSet::new(),
            uncertain: Vec::new(),
            statements: Vec::new(),
            refs: Vec::new(),
        }
    }

    pub(crate) fn text(&self, node: Node) -> &'t str {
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

    pub(crate) fn child_of<'n>(node: Node<'n>, wanted: &str) -> Option<Node<'n>> {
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

    pub(crate) fn visit(&mut self, node: Node, owners: &mut Vec<String>, local: bool) {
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
    pub(crate) fn finish(self) -> (String, Declared, Vec<Import>) {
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
