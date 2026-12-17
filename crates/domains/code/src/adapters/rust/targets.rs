//! The Cargo targets of a tree: the crates its manifests make and the crates each can name.

use foldhash::{HashMap, HashMapExt, HashSet, HashSetExt};

use crate::adapters::rust::modules::Build;
use crate::adapters::rust::scope::Crate;
use crate::bank::rust as bank;

/// The features a manifest turns on by default, and everything they name.
pub(crate) struct Features {
    pub(crate) selected: HashSet<String>,
    pub(crate) named: HashSet<String>,
}

impl Features {
    pub(crate) fn of(table: &toml::Table) -> Self {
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
    pub(crate) fn names(&self, alias: &str) -> bool {
        self.named
            .iter()
            .any(|value| value == alias || value == &format!("dep:{alias}") || value.starts_with(&format!("{alias}/")))
    }
}

/// A package: its manifest, and the crates its targets make.
pub(crate) struct Package<'t> {
    pub(crate) dir: String,
    table: &'t toml::Table,
    features: Features,
    pub(crate) lib: Option<(usize, String)>,
    pub(crate) own: Vec<usize>,
}

impl Build<'_> {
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
    pub(crate) fn targets(&mut self, tables: &[(&str, toml::Table)]) {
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
