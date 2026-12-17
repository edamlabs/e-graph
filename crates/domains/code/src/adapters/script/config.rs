//! The configurations of a project: `tsconfig` and `package.json`, read from the notes of the scan.

use serde_json::Value;

use crate::adapters::script::Script;

use crate::adapters::Tree;
use crate::bank::script as bank;

/// The patterns of `paths` with the targets each maps to.
pub(crate) type Patterns = Vec<(String, Vec<String>)>;

/// The compiler options that decide where a bare specifier lands.
#[derive(Default)]
pub(crate) struct Options {
    /// Directory every `paths` target is relative to when no `baseUrl` is set, and the patterns.
    pub(crate) paths: Option<(String, Patterns)>,
    pub(crate) base: Option<String>,
}

impl Options {
    /// These options with the ones `over` sets replacing them.
    fn under(self, over: Self) -> Self {
        Self {
            paths: over.paths.or(self.paths),
            base: over.base.or(self.base),
        }
    }
}

impl Script {
    /// The tree text with comments and trailing commas removed: what a `tsconfig` is, as plain JSON.
    fn scope_jsonc(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        let mut quoted = false;
        while let Some(c) = chars.next() {
            match (quoted, c, chars.peek().copied()) {
                (true, '\\', next) => {
                    out.push(c);
                    out.extend(next);
                    chars.next();
                }
                (true, '"', _) => {
                    quoted = false;
                    out.push(c);
                }
                (false, '"', _) => {
                    quoted = true;
                    out.push(c);
                }
                (false, '/', Some('/')) => {
                    chars.by_ref().find(|&n| n == '\n');
                    out.push('\n');
                }
                (false, '/', Some('*')) => {
                    chars.next();
                    let mut last = ' ';
                    chars
                        .by_ref()
                        .find(|&n| std::mem::replace(&mut last, n) == '*' && n == '/');
                }
                (false, '}' | ']', _) => {
                    let kept = out.trim_end().len();
                    out.truncate(if out[..kept].ends_with(',') {
                        kept - 1
                    } else {
                        out.len()
                    });
                    out.push(c);
                }
                _ => out.push(c),
            }
        }
        out
    }

    /// `dir` joined with a relative path, normalised; `None` when it leaves the tree or is rooted.
    pub(crate) fn scope_join(dir: &str, relative: &str) -> Option<String> {
        let mut parts = dir.split('/').filter(|part| !part.is_empty()).collect::<Vec<_>>();
        (!relative.starts_with('/')).then_some(())?;
        for part in relative.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                other => parts.push(other),
            }
        }
        Some(parts.join("/"))
    }

    pub(crate) fn scope_dir(path: &str) -> &str {
        path.rsplit_once('/').map_or("", |(dir, _)| dir)
    }

    /// The configuration an `extends` names, when it is a path to one the scan noted.
    fn scope_extends(tree: &Tree, dir: &str, specifier: &str) -> Option<String> {
        let joined = specifier
            .starts_with('.')
            .then(|| Self::scope_join(dir, specifier))
            .flatten()?;
        [joined.clone(), format!("{joined}.json")]
            .into_iter()
            .find(|path| tree.notes.contains_key(path))
    }

    /// A configuration's options, those it extends underneath.
    pub(crate) fn scope_config(tree: &Tree, path: &str, depth: usize) -> Options {
        let dir = Self::scope_dir(path);
        let Some(Value::Object(root)) = tree.notes.get(path).and_then(|text| {
            serde_json::from_str::<Value>(Self::scope_jsonc(text.trim_start_matches('\u{feff}')).as_str()).ok()
        }) else {
            return Options::default();
        };
        let parents = match root.get("extends") {
            Some(Value::String(one)) => vec![one.as_str()],
            Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        let inherited = parents
            .into_iter()
            .filter(|_| depth < 8)
            .filter_map(|parent| Self::scope_extends(tree, dir, parent))
            .fold(Options::default(), |acc, parent| {
                acc.under(Self::scope_config(tree, &parent, depth + 1))
            });
        let compiler = root.get("compilerOptions").and_then(Value::as_object);
        let base = compiler
            .and_then(|options| options.get("baseUrl"))
            .and_then(Value::as_str)
            .and_then(|base| Self::scope_join(dir, base));
        let paths = compiler
            .and_then(|options| options.get("paths"))
            .and_then(Value::as_object)
            .map(|paths| {
                let patterns = paths
                    .iter()
                    .map(|(pattern, targets)| {
                        let targets = targets.as_array().into_iter().flatten().filter_map(Value::as_str);
                        (pattern.clone(), targets.map(str::to_owned).collect())
                    })
                    .collect();
                (dir.to_owned(), patterns)
            });
        inherited.under(Options { paths, base })
    }

    /// The path a package names as its entry, relative to its directory.
    pub(crate) fn scope_entry(text: &str) -> Option<String> {
        let Value::Object(root) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()? else {
            return None;
        };
        bank::ENTRIES
            .iter()
            .find_map(|field| root.get(*field).and_then(Value::as_str))
            .map(str::to_owned)
    }

    /// The key of the module a file belongs to when it sits under a source root: the root, or its first folder.
    pub(crate) fn scope_source(path: &str) -> Option<&str> {
        let dir = Self::scope_dir(path);
        let root = format!("/{}", bank::SOURCE);
        match (dir.ends_with(&root), dir.rfind(&format!("{root}/"))) {
            (true, _) => Some(dir),
            (false, Some(at)) => {
                let below = at + root.len() + 1;
                Some(dir[below..].find('/').map_or(dir, |next| &dir[..below + next]))
            }
            (false, None) => None,
        }
    }
}
