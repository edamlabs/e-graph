//! The module each file belongs to: its Maven or Gradle module, else its package below the source root.

use foldhash::{HashMap, HashMapExt, HashSet};

use crate::adapters::java::Java;
use crate::adapters::{Entry, Kind, Tree};
use crate::bank::java as bank;

impl Java {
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
    pub(crate) fn scope_modules(tree: &Tree, files: &[&Entry]) -> HashMap<String, (String, String)> {
        let paths = files
            .iter()
            .map(|(source, _)| source.path.as_str())
            .filter(|path| path.contains('/') && tree.kinds.get(*path) == Some(&Kind::Source))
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
