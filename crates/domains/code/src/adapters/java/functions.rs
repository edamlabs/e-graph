//! The second walk of a file: every function with a body, named and measured as Archify does.

use foldhash::HashMap;
use tree_sitter::{Node, Point};

use crate::adapters::java::parse::Declare;
use crate::bank::java::{self as bank, field, kind};
use crate::facts::{Function, Traits};

/// Complexity and nesting of one body; nested types, functions and anonymous bodies are not its own.
pub(crate) struct Measure {
    complexity: u32,
    nesting: u32,
}

impl Measure {
    pub(crate) fn of(root: Node) -> Self {
        let mut measure = Self {
            complexity: 1,
            nesting: 0,
        };
        measure.visit(root, 0);
        measure
    }

    /// Paths a node adds: loops, branches, handlers, guards, non-default labels, ternaries, `&&` and `||`.
    pub(crate) fn paths(node: Node) -> u32 {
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
    pub(crate) fn visit(&mut self, node: Node, depth: u32) {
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
pub(crate) struct Collect<'t> {
    pub(crate) bytes: &'t [u8],
    pub(crate) functions: Vec<Function>,
    pub(crate) anonymous: HashMap<String, u32>,
    pub(crate) initializers: HashMap<String, u32>,
}

impl<'t> Collect<'t> {
    pub(crate) fn text(&self, node: Node) -> &'t str {
        node.utf8_text(self.bytes).unwrap_or_default()
    }

    pub(crate) fn line(position: Point) -> u32 {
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

    fn walk_record(&mut self, owners: &[String], name: &str, node: Node, body: Node, traits: Traits) {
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
            span: Function::span_of(node.byte_range()),
            complexity: measure.complexity,
            nesting: measure.nesting,
            traits,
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
        self.walk_record(owners, &name, node, body, self.traits_member(owner));
        owners.extend([name, bank::LOCALS.to_owned()]);
        let mut cursor = body.walk();
        for child in body.children(&mut cursor) {
            self.walk(child, owners, owner);
        }
        owners.truncate(owners.len() - 2);
    }

    /// A field whose initializer holds a lambda is a function named by the field.
    fn walk_field(&mut self, node: Node, owners: &[String], owner: Option<Node>) {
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
                    span: Function::span_of(declarator.byte_range()),
                    complexity: measure.complexity,
                    nesting: measure.nesting,
                    traits: self.traits_member(owner),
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
        let signature = parameters.map_or_default(|list| self.walk_signature(list));
        let label = format!("{name}({signature})");
        let traits = self.traits_function(node, owner, &signature);
        self.walk_record(owners, &label, node, body, traits);
        owners.extend([label, bank::LOCALS.to_owned()]);
        let mut cursor = body.walk();
        for child in body.children(&mut cursor) {
            self.walk(child, owners, owner);
        }
        owners.truncate(owners.len() - 2);
    }

    pub(crate) fn walk<'n>(&mut self, node: Node<'n>, owners: &mut Vec<String>, owner: Option<Node<'n>>) {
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
                    self.walk_field(node, owners, owner);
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
