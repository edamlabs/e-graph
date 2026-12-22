//! The id of a module: its name as a slug, and a short hash of its identity when another module slugs alike.

use std::collections::BTreeMap;

use foldhash::{HashMap, HashSet};

use crate::adapters::Entry;
use crate::bank;
use crate::model::Module;

/// The ids of the modules of a model.
pub struct Ids;

impl<'h> Ids {
    /// The id slug of a module name; the module of a root file is named by its file, without the extension.
    #[must_use]
    pub fn slug(name: &str, file: bool) -> String {
        let base = match (file, name.rsplit_once('.')) {
            (true, Some((stem, _))) => stem,
            _ => name,
        };
        let slug = base
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-")
            .to_lowercase();
        match slug.chars().next() {
            None => "module".to_owned(),
            Some(first) if first.is_ascii_alphanumeric() => slug,
            Some(_) => format!("module-{slug}"),
        }
    }

    /// The modules by id. Distinct modules whose names slug alike would merge, so each of them takes a short hash of
    /// its identity (`slug-1a2b3c4d`); a slug no other module shares is left as it is.
    #[must_use]
    pub fn of(files: Vec<((String, String, String), &'h Entry)>) -> BTreeMap<String, Module<'h>> {
        let mut grouped: BTreeMap<(String, String, String), Module<'h>> = BTreeMap::new();
        for ((slug, name, label), entry) in files {
            grouped
                .entry((slug, name.clone(), label.clone()))
                .or_insert_with(|| Module {
                    name,
                    label,
                    files: Vec::new(),
                })
                .files
                .push(entry);
        }
        let shared = grouped
            .keys()
            .fold(HashMap::<&str, usize>::default(), |mut count, (slug, ..)| {
                *count.entry(slug).or_default() += 1;
                count
            });
        let crowded = shared
            .into_iter()
            .filter(|&(_, count)| count > 1)
            .map(|(slug, _)| slug.to_owned())
            .collect::<HashSet<_>>();
        grouped
            .into_iter()
            .map(|((slug, name, label), module)| {
                let hash = || kernel::hash::sha256(format!("{name}\0{label}").as_bytes());
                let id = if crowded.contains(&slug) {
                    format!("{slug}-{}", &hash()[..bank::COLLISION])
                } else {
                    slug
                };
                (id, module)
            })
            .collect()
    }
}
