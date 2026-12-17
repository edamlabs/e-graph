//! A Java project: every declared type indexed by full name, a type reference resolved as Archify resolves it.

use std::cell::RefCell;

use foldhash::{HashMap, HashMapExt, HashSet};

use crate::adapters::java::Java;
use crate::adapters::java::parse::{Decl, Declared, Level, Shape, Site};
use crate::adapters::{Entry, Scope, Tree};
use crate::bank::java as bank;
use crate::facts::Import;

/// A declared type: the file it sits in and its index there.
pub(crate) type At = (usize, usize);

/// A statement of a file, as `import` or `import static`.
pub(crate) struct Statement {
    pub(crate) name: String,
    pub(crate) level: Level,
}

impl Statement {
    fn last(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }
}

/// One file as the project reads it.
pub(crate) struct Unit {
    pub(crate) path: String,
    pub(crate) package: String,
    pub(crate) shadowed: HashSet<String>,
    pub(crate) types: Vec<Decl>,
    pub(crate) statements: Vec<Statement>,
}

/// The member types a type has, with its analysed ancestry.
#[derive(Clone)]
pub(crate) struct Inherited {
    /// Member type names in scope; `true` when an analysed declaration contributes it.
    pub(crate) names: HashMap<String, bool>,
    complete: bool,
    ancestors: Vec<At>,
}

/// A Java project: every declared type indexed by full name, resolved as Archify resolves a type reference.
pub(crate) struct Project {
    units: Vec<Unit>,
    by_path: HashMap<String, usize>,
    pub(crate) index: HashMap<String, Vec<At>>,
    pub(crate) members: HashMap<String, HashSet<String>>,
    pub(crate) modules: HashMap<String, (String, String)>,
    inherited: RefCell<HashMap<At, Inherited>>,
}

impl Project {
    pub(crate) fn of(tree: &Tree, files: &[&Entry]) -> Self {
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

    pub(crate) fn decl(&self, at: At) -> &Decl {
        &self.units[at.0].types[at.1]
    }

    pub(crate) fn join(package: &str, tail: &str) -> String {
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
