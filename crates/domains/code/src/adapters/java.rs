//! Java, parsed by `tree-sitter-java`. Functions, measures, modules and import resolution follow Archify's Java
//! extractor (`extract/java/{functions,imports}.mjs`, `graphs/module.mjs` @ 694919b8) so the two graphs compare.
//!
//! An edge is a resolved type reference, not an import statement, so `parse` records what resolution needs and
//! `scope` resolves it once the whole project is known: the package and the declared types (with their supertypes,
//! static members and visibility) travel in `Facts::declares`; import statements (levels 1 to 3) and every type
//! reference (level 0, its scope context in `names`) in `Facts::imports`.

mod functions;
mod modules;
mod parse;
mod scope;

use egraph_engine::Source;
use foldhash::{HashMap, HashMapExt};
use tree_sitter::Parser;

use crate::adapters::java::functions::Collect;
use crate::adapters::java::parse::Declare;
use crate::adapters::java::scope::Project;
use crate::adapters::{Entry, Language, Scope, Tree};
use crate::bank::java as bank;
use crate::facts::Facts;

/// The Java language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Java;

impl Language for Java {
    fn extensions(&self) -> &'static [&'static str] {
        &["java"]
    }

    fn manifests(&self) -> &'static [&'static str] {
        bank::MANIFESTS
    }

    fn parse(&self, source: &Source) -> Facts {
        let facts = Facts {
            loc: Facts::loc_of(&source.text),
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
        let mut declare = Declare::of(bytes);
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
