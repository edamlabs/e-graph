//! Go, parsed by `tree-sitter-go`. Functions, measures, selection and import resolution follow Archify's Go
//! extractor (`extract/go/{index.mjs,extract.go}` @ 694919b8) so the two graphs compare.

use engine::Source;
use foldhash::{HashMap, HashMapExt, HashSet};
use tree_sitter::{Node, Parser, Point};

use crate::adapters::{Entry, Language, Link, Scope, Tree};
use crate::bank::go::{self as bank, field, kind};
use crate::bank::traits;
use crate::facts::{Callable, Dialect, Facts, Flags, Function, Import, Traits, Visibility};

/// The Go language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Go;

/// Complexity and nesting of the function being walked.
struct Measure {
    complexity: u32,
    nesting: u32,
}

impl Measure {
    const START: Self = Self {
        complexity: 1,
        nesting: 0,
    };
}

/// One walk of a file: every function, interface method and import, and the measures of each function body.
struct Collect<'t> {
    bytes: &'t [u8],
    /// The file is a `_test.go` file.
    test_file: bool,
    /// The file's package clause names `main`.
    main_package: bool,
    measure: Measure,
    facts: Facts,
}

impl<'t> Collect<'t> {
    fn text(&self, node: Node) -> &'t str {
        node.utf8_text(self.bytes).unwrap_or_default()
    }

    fn line(position: Point) -> u32 {
        u32::try_from(position.row + 1).unwrap_or(u32::MAX)
    }

    /// Paths a node adds: loops and branches, each non-default clause, each `&&` and `||`.
    fn walk_paths(node: Node) -> u32 {
        match node.kind() {
            kind::IF | kind::FOR | kind::EXPRESSION_CASE | kind::TYPE_CASE | kind::COMMUNICATION_CASE => 1,
            kind::BINARY => u32::from(matches!(
                node.child_by_field_name(field::OPERATOR).map(|op| op.kind()),
                Some(bank::AND | bank::OR)
            )),
            _ => 0,
        }
    }

    /// Whether a node opens a block that deepens the nesting.
    fn walk_block(node: Node) -> bool {
        matches!(
            node.kind(),
            kind::IF | kind::FOR | kind::EXPRESSION_SWITCH | kind::TYPE_SWITCH | kind::SELECT
        )
    }

    /// The type a top-level `type X interface{...}` declares is named `X`; any other interface is anonymous.
    fn walk_owner(&self, node: Node) -> Option<&'t str> {
        let spec = node
            .parent()
            .filter(|spec| matches!(spec.kind(), kind::TYPE_SPEC | kind::TYPE_ALIAS))?;
        let top = spec
            .parent()
            .and_then(|declaration| declaration.parent())
            .is_some_and(|root| root.kind() == kind::SOURCE);
        let direct = spec
            .child_by_field_name(field::TYPE)
            .is_some_and(|typ| typ.id() == node.id());
        (top && direct)
            .then(|| spec.child_by_field_name(field::NAME).map(|name| self.text(name)))
            .flatten()
    }

    fn walk_interface(&mut self, node: Node) {
        let owner = self.walk_owner(node);
        let mut cursor = node.walk();
        let methods = node
            .named_children(&mut cursor)
            .filter(|child| child.kind() == kind::METHOD)
            .filter_map(|method| {
                let name = self.text(method.child_by_field_name(field::NAME)?);
                Some(Function {
                    name: owner.map_or_else(|| name.to_owned(), |owner| format!("{owner}.{name}")),
                    line: Self::line(method.start_position()),
                    end: Self::line(method.end_position()),
                    span: Function::span_of(method.byte_range()),
                    complexity: 1,
                    nesting: 0,
                    traits: Traits {
                        visibility: Some(Self::walk_visibility(name)),
                        ..Traits::default()
                    },
                })
            })
            .collect::<Vec<_>>();
        self.facts.functions.extend(methods);
    }

    fn walk_import(&mut self, node: Node) {
        let path = node.child_by_field_name(field::PATH).map(|path| self.text(path));
        self.facts.imports.extend(path.map(|path| Import {
            level: 0,
            module: path.trim_matches(['"', '`']).to_owned(),
            names: vec!["*".to_owned()],
            flags: Flags::default(),
        }));
    }

    /// Every node once; only the body of a function counts, and a function literal inside it does not.
    fn walk(&mut self, node: Node, depth: u32, counting: bool) {
        let counting = counting && node.kind() != kind::LITERAL;
        let deeper = depth + u32::from(counting && Self::walk_block(node));
        self.measure.complexity += Self::walk_paths(node) * u32::from(counting);
        self.measure.nesting = self.measure.nesting.max(deeper * u32::from(counting));
        match node.kind() {
            kind::INTERFACE => self.walk_interface(node),
            kind::IMPORT => self.walk_import(node),
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.walk(child, deeper, counting);
        }
    }

    /// The receiver's type as written, keeping `*` and type parameters.
    fn walk_receiver(node: Node<'t>) -> Option<Node<'t>> {
        node.child_by_field_name(field::RECEIVER)
            .and_then(|list| list.named_child(0))
            .and_then(|param| param.child_by_field_name(field::TYPE))
    }

    /// A receiver's type name, without `*`, parentheses or type parameters.
    fn walk_base(&self, typ: Node<'t>) -> &'t str {
        let inner = match typ.kind() {
            kind::POINTER | kind::PARENTHESIZED => typ.named_child(0),
            kind::GENERIC => typ.child_by_field_name(field::TYPE),
            _ => None,
        };
        inner.map_or_else(|| self.text(typ), |inner| self.walk_base(inner))
    }

    /// A method is named by its receiver type as written, keeping `*` and type parameters.
    fn walk_name(&self, node: Node<'t>) -> Option<String> {
        let name = self.text(node.child_by_field_name(field::NAME)?);
        let receiver = Self::walk_receiver(node).map(|typ| self.text(typ));
        Some(receiver.map_or_else(|| name.to_owned(), |receiver| format!("{receiver}.{name}")))
    }

    /// Exported names are public, the rest internal to their package.
    fn walk_visibility(name: &str) -> Visibility {
        if name.starts_with(char::is_uppercase) {
            Visibility::Public
        } else {
            Visibility::Internal
        }
    }

    /// `Test*`, `Benchmark*`, `Fuzz*` and `Example*` followed by the end or a non-lowercase letter.
    fn walk_test(name: &str) -> bool {
        bank::TEST_PREFIXES.iter().any(|prefix| {
            name.strip_prefix(prefix)
                .is_some_and(|rest| !rest.starts_with(char::is_lowercase))
        })
    }

    /// A method has a receiver; only a function can be a test or the entry.
    fn walk_traits(&self, node: Node<'t>) -> Traits {
        let name = node.child_by_field_name(field::NAME).map_or("", |name| self.text(name));
        let receiver = Self::walk_receiver(node);
        let free = receiver.is_none();
        Traits {
            callable: if free { Callable::Function } else { Callable::Method },
            owner: receiver.map(|typ| self.walk_base(typ).to_owned()),
            visibility: Some(Self::walk_visibility(name)),
            test: free && self.test_file && Self::walk_test(name),
            entry: free && self.main_package && name == bank::MAIN,
            ..Traits::default()
        }
    }

    fn walk_function(&mut self, node: Node) {
        let body = node.child_by_field_name(field::BODY);
        self.measure = Measure::START;
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.walk(child, 0, body.is_some_and(|body| body.id() == child.id()));
        }
        let function = self.walk_name(node).zip(body).map(|(name, body)| Function {
            name,
            line: Self::line(node.start_position()),
            end: Self::line(body.end_position()),
            span: Function::span_of(node.byte_range()),
            complexity: self.measure.complexity,
            nesting: self.measure.nesting,
            traits: self.walk_traits(node),
        });
        self.facts.functions.extend(function);
    }

    fn walk_file(&mut self, root: Node) {
        let mut cursor = root.walk();
        for child in root.children(&mut cursor) {
            match child.kind() {
                kind::FUNCTION | kind::METHOD_DECLARATION => self.walk_function(child),
                _ => self.walk(child, 0, false),
            }
        }
    }
}

/// A build constraint: `!`, `&&`, `||` and parentheses over tags, true on the default target.
struct Constraint<'a> {
    tokens: Vec<&'a str>,
    at: usize,
}

impl<'a> Constraint<'a> {
    fn of(expr: &'a str) -> Self {
        let mut rest = expr;
        let tokens = std::iter::from_fn(|| {
            rest = rest.trim_start();
            let len = match rest.chars().next()? {
                '(' | ')' | '!' => 1,
                '&' | '|' => 2,
                _ => rest
                    .find(|c: char| c.is_whitespace() || "()!&|".contains(c))
                    .unwrap_or(rest.len()),
            };
            let (token, tail) = rest.split_at_checked(len)?;
            rest = tail;
            Some(token)
        })
        .collect();
        Self { tokens, at: 0 }
    }

    fn eval_eat(&mut self, token: &str) -> bool {
        let hit = self.tokens.get(self.at) == Some(&token);
        self.at += usize::from(hit);
        hit
    }

    fn eval_tag(tag: &str) -> bool {
        let (prefix, minor) = bank::RELEASE;
        bank::TAGS.contains(&tag)
            || tag
                .strip_prefix(prefix)
                .and_then(|n| n.parse::<u32>().ok())
                .is_some_and(|n| n <= minor)
    }

    fn eval_not(&mut self) -> Option<bool> {
        let token = *self.tokens.get(self.at)?;
        self.at += 1;
        match token {
            "!" => Some(!self.eval_not()?),
            "(" => {
                let value = self.eval_or()?;
                self.eval_eat(")").then_some(value)
            }
            tag => Some(Self::eval_tag(tag)),
        }
    }

    fn eval_and(&mut self) -> Option<bool> {
        let mut value = self.eval_not()?;
        while self.eval_eat("&&") {
            value &= self.eval_not()?;
        }
        Some(value)
    }

    fn eval_or(&mut self) -> Option<bool> {
        let mut value = self.eval_and()?;
        while self.eval_eat("||") {
            value |= self.eval_and()?;
        }
        Some(value)
    }

    /// Whether the constraint holds; `None` when it does not parse.
    fn eval(mut self) -> Option<bool> {
        let value = self.eval_or()?;
        (self.at == self.tokens.len()).then_some(value)
    }
}

impl Go {
    /// The `module` directive of a `go.mod`.
    fn scope_module(manifest: &str) -> Option<String> {
        manifest.lines().find_map(|line| {
            let line = line.split_once(bank::LINE).map_or(line, |(code, _)| code);
            let rest = line.trim().strip_prefix(bank::DIRECTIVE)?;
            let path = rest.trim().trim_matches(['"', '`']);
            (!rest.is_empty() && rest.starts_with(char::is_whitespace) && !path.is_empty()).then(|| path.to_owned())
        })
    }

    /// The constraint of a `//go:build` line among the comments before the package clause.
    fn scope_header(text: &str) -> Option<&str> {
        let mut block = false;
        for line in text.lines().map(str::trim) {
            match (block, line) {
                (true, _) => block = !line.contains(bank::BLOCK.1),
                (false, "") => {}
                (false, _) if line.starts_with(bank::CONSTRAINT) => return Some(&line[bank::CONSTRAINT.len()..]),
                (false, _) if line.starts_with(bank::LINE) => {}
                (false, _) if line.starts_with(bank::BLOCK.0) => block = !line.contains(bank::BLOCK.1),
                (false, _) => return None,
            }
        }
        None
    }

    /// Whether a file name's `_GOOS`, `_GOARCH` or `_GOOS_GOARCH` suffix matches the default target.
    fn scope_name(path: &str) -> bool {
        let file = path.rsplit('/').next().unwrap_or(path);
        let stem = file.split('.').next().unwrap_or(file);
        let stem = stem.strip_suffix(bank::TEST_SUFFIX).unwrap_or(stem);
        let Some((_, suffix)) = stem.split_once('_') else {
            return true;
        };
        let parts = suffix.split('_').collect::<Vec<_>>();
        match parts.as_slice() {
            [.., os, arch] if bank::KNOWN_OS.contains(os) && bank::KNOWN_ARCH.contains(arch) => {
                Constraint::eval_tag(os) && Constraint::eval_tag(arch)
            }
            [.., last] if bank::KNOWN_OS.contains(last) || bank::KNOWN_ARCH.contains(last) => {
                Constraint::eval_tag(last)
            }
            _ => true,
        }
    }

    /// Whether a directory path, or any file path inside it, is a package Archify loads.
    fn scope_dirs(path: &str, nested: &HashSet<&str>) -> bool {
        let segments = path.split('/').collect::<Vec<_>>();
        let hidden = segments[..segments.len() - 1]
            .iter()
            .any(|part| part.starts_with(bank::HIDDEN) || bank::SKIPPED.contains(part));
        let inside = path.match_indices('/').any(|(at, _)| nested.contains(&path[..at]));
        !hidden && !inside
    }

    /// Whether a file is selected: its place, its name, its constraint and its imports of `C` all allow it.
    fn scope_keeps(entry: &Entry, nested: &HashSet<&str>) -> bool {
        let (source, facts) = entry;
        Self::scope_dirs(&source.path, nested)
            && Self::scope_name(&source.path)
            && Self::scope_header(&source.text)
                .and_then(|expr| Constraint::of(expr).eval())
                .unwrap_or(true)
            && facts.imports.iter().all(|import| import.module != bank::CGO)
    }
}

impl Language for Go {
    fn name(&self, _path: &str) -> &'static str {
        traits::GO
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["go"]
    }

    fn manifests(&self) -> &'static [&'static str] {
        &[bank::MANIFEST]
    }

    fn dialect(&self) -> Dialect {
        Dialect::Go
    }

    fn parse(&self, source: &Source) -> Facts {
        let facts = Facts {
            loc: Facts::loc_of(&source.text),
            ..Facts::default()
        };
        let mut parser = Parser::new();
        let tree = parser
            .set_language(&tree_sitter_go::LANGUAGE.into())
            .ok()
            .and_then(|()| parser.parse(&source.text, None))
            .filter(|tree| !tree.root_node().has_error());
        let Some(tree) = tree else {
            return facts;
        };
        let root = tree.root_node();
        let mut cursor = root.walk();
        let main_package = root
            .children(&mut cursor)
            .find(|child| child.kind() == kind::PACKAGE)
            .and_then(|clause| clause.named_child(0))
            .is_some_and(|name| name.utf8_text(source.text.as_bytes()) == Ok(bank::MAIN));
        let mut collect = Collect {
            bytes: source.text.as_bytes(),
            test_file: source.path.ends_with(&format!("{}{}", bank::TEST_SUFFIX, bank::SUFFIX)),
            main_package,
            measure: Measure::START,
            facts,
        };
        collect.walk_file(root);
        collect.facts
    }

    fn scope<'a>(&'a self, tree: &'a Tree, files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        let module = tree.notes.get(bank::MANIFEST).and_then(|text| Self::scope_module(text));
        let nested = tree
            .notes
            .keys()
            .filter_map(|path| path.strip_suffix(&format!("/{}", bank::MANIFEST)))
            .collect::<HashSet<_>>();
        let kept = files
            .iter()
            .filter(|entry| Self::scope_keeps(entry, &nested))
            .map(|(source, _)| source.path.clone())
            .collect::<HashSet<_>>();
        let mut packages: HashMap<String, Vec<String>> = HashMap::new();
        module
            .iter()
            .flat_map(|module| {
                kept.iter()
                    .filter(|path| {
                        path.ends_with(bank::SUFFIX)
                            && !path.ends_with(&format!("{}{}", bank::TEST_SUFFIX, bank::SUFFIX))
                    })
                    .map(move |path| (Project::path(module, path), path.clone()))
            })
            .for_each(|(import, path)| packages.entry(import).or_default().push(path));
        for files in packages.values_mut() {
            files.sort_unstable();
        }
        Box::new(Project { module, kept, packages })
    }
}

/// A Go project: the module its `go.mod` names, the files selected, and the production files of each package.
struct Project {
    module: Option<String>,
    kept: HashSet<String>,
    packages: HashMap<String, Vec<String>>,
}

impl Project {
    /// The import path of the package a file belongs to.
    fn path(module: &str, file: &str) -> String {
        file.rsplit_once('/')
            .map_or_else(|| module.to_owned(), |(dir, _)| format!("{module}/{dir}"))
    }
}

impl Scope for Project {
    fn module(&self, path: &str) -> Option<(String, String)> {
        let name = Self::path(self.module.as_deref()?, path);
        let label = name.rsplit('/').next().unwrap_or(&name).to_owned();
        Some((name, label))
    }

    fn keeps(&self, path: &str) -> bool {
        self.kept.contains(path)
    }

    fn resolve(&self, facts: &Facts, _from: &str) -> Vec<Link> {
        facts
            .imports
            .iter()
            .flat_map(|import| self.packages.get(&import.module).cloned().unwrap_or_default())
            .map(Link::of)
            .collect()
    }
}

#[cfg(test)]
mod tests;
