//! Language adapters: one file each, all behind [`Language`], all returning the same [`Facts`].

pub mod c;
pub mod cpp;
pub mod go;
pub mod java;
pub mod python;
pub mod rust;
pub mod script;

use egraph_engine::Source;
use foldhash::{HashMap, HashMapExt, HashSet, HashSetExt};

use crate::facts::{Dialect, Facts, Flags};

/// One parsed file: its source and what its language found in it.
pub type Entry = (Source, Facts);

/// What a file is to the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Source,
    Test,
    Generated,
}

/// The tree a scan read: every parsed path, the directories above them, and the manifests noted on the way.
#[derive(Debug, Default)]
pub struct Tree {
    pub files: HashSet<String>,
    pub dirs: HashSet<String>,
    /// What each parsed path is to the graph, by the selection the model applies.
    pub kinds: HashMap<String, Kind>,
    /// Text of every noted file (a package marker, a language's manifest), by path.
    pub notes: HashMap<String, String>,
}

impl Tree {
    /// The tree of a set of source paths, with every directory above them, and the noted files.
    pub fn of<'p>(paths: impl Iterator<Item = &'p str>, notes: &[Source]) -> Self {
        Self::of_kinds(paths.map(|path| (path, Kind::Source)), notes)
    }

    /// The tree of a set of paths with the kind of each, the directories above them, and the noted files.
    pub fn of_kinds<'p>(paths: impl Iterator<Item = (&'p str, Kind)>, notes: &[Source]) -> Self {
        let mut tree = Self {
            files: HashSet::new(),
            dirs: HashSet::new(),
            kinds: HashMap::new(),
            notes: HashMap::new(),
        };
        paths.for_each(|(path, kind)| {
            tree.files.insert(path.to_owned());
            tree.kinds.insert(path.to_owned(), kind);
            path.match_indices('/').for_each(|(at, _)| {
                tree.dirs.insert(path[..at].to_owned());
            });
        });
        tree.notes
            .extend(notes.iter().map(|note| (note.path.clone(), note.text.clone())));
        tree
    }
}

/// A file an import lands on, and how that import runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub to: String,
    pub flags: Flags,
}

impl Link {
    /// A plain link: a static import with no flag.
    #[must_use]
    pub fn of(to: String) -> Self {
        Self {
            to,
            flags: Flags::default(),
        }
    }
}

/// A language: how one of its files is parsed, and how a whole project of it is read.
pub trait Language: Sync {
    /// File extensions it reads, without the dot.
    fn extensions(&self) -> &'static [&'static str];
    /// File names it needs the text of besides its sources: its manifests.
    fn manifests(&self) -> &'static [&'static str] {
        &[]
    }
    /// The way its imports bind.
    fn dialect(&self) -> Dialect;
    /// The language a file of it is written in, as its `language` trait names it.
    fn name(&self, path: &str) -> &'static str;
    /// Facts of one file.
    fn parse(&self, source: &Source) -> Facts;
    /// The project as this language sees it, built once per scan over the tree and this language's files.
    fn scope<'a>(&'a self, tree: &'a Tree, files: &'a [&'a Entry]) -> Box<dyn Scope + 'a>;
}

/// A project read by one language: where each file belongs and where each import lands.
pub trait Scope {
    /// Key and label of the module a file belongs to, when the language groups files by a rule of its own
    /// (a crate, a package); `None` leaves the file to the directory rule.
    fn module(&self, _path: &str) -> Option<(String, String)> {
        None
    }
    /// Whether the language's own selection (build constraints, nested projects) keeps a file in the graph.
    fn keeps(&self, _path: &str) -> bool {
        true
    }
    /// Files the imports of `from`, whose facts these are, land on, inside the tree, each with its import's flags.
    fn resolve(&self, facts: &Facts, from: &str) -> Vec<Link>;
}

/// Every language the domain reads: the registry, one row each.
pub static LANGUAGES: &[&dyn Language] = &[
    &python::Python,
    &go::Go,
    &rust::Rust,
    &script::Script,
    &c::C,
    &cpp::Cpp,
    &java::Java,
];

/// The language that reads a path, by its extension.
#[must_use]
pub fn of(path: &str) -> Option<&'static dyn Language> {
    let extension = path.rsplit_once('.').map(|(_, e)| e)?;
    LANGUAGES
        .iter()
        .copied()
        .find(|language| language.extensions().contains(&extension))
}
