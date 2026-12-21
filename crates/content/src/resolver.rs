//! The resolver: nodes in, their content out, each file read once per request.

use std::collections::{BTreeMap, HashMap, HashSet};

use kernel::error::Error;
use kernel::hash::sha256;
use kernel::lookup::Lookup;
use kernel::model::annotation::Depth;
use kernel::model::graph::{Graph, Node};

use crate::bank;
use crate::content::{Content, State, Text};
use crate::locator::Locator;
use crate::port::Port;

/// Node id to what it answers; a node that carries no locator is not in it.
pub type Resolved = BTreeMap<String, Content>;

/// Ports by uri scheme.
#[derive(Default)]
pub struct Resolver {
    ports: BTreeMap<String, Box<dyn Port>>,
}

impl Resolver {
    fn resolve_read(&self, uri: &str) -> Option<Vec<u8>> {
        let (scheme, path) = uri.split_once(bank::SEPARATOR).unwrap_or((bank::FILE, uri));
        self.ports.get(scheme)?.read(path)
    }

    /// What every node of a file answers, the file read once. The text of a node whose range is not UTF-8 bytes of the
    /// file it names under the digest it names is `stale`: the locator no longer describes it.
    fn resolve_file(&self, uri: &str, nodes: Vec<(&str, Locator)>) -> impl Iterator<Item = (String, Content)> {
        let bytes = self.resolve_read(uri);
        let digest = bytes.as_deref().map(sha256);
        nodes.into_iter().map(move |(id, locator)| {
            let content = bytes.as_deref().zip(digest.as_deref()).map_or_else(
                || Content::refused(uri, State::Missing),
                |(bytes, digest)| Self::resolve_cut(uri, &locator, bytes, digest),
            );
            (id.to_owned(), content)
        })
    }

    /// The digest the file node of each of `uris` names: one pass over the graph, none when no node asks.
    fn resolve_digests(graph: &Graph, uris: &HashSet<&str>) -> HashMap<String, String> {
        let nodes = graph.nodes.as_slice();
        let scanned = if uris.is_empty() { &nodes[..0] } else { nodes };
        scanned
            .iter()
            .filter_map(|node| Locator::digest_of(node.source.as_ref()?))
            .filter(|(uri, _)| uris.contains(uri))
            .map(|(uri, hash)| (uri.to_owned(), hash.to_owned()))
            .collect()
    }

    fn resolve_cut(uri: &str, locator: &Locator, bytes: &[u8], digest: &str) -> Content {
        let stale = || Content::refused(uri, State::Stale);
        match (
            locator.hash.as_deref().is_none_or(|hash| hash == digest),
            locator.span(),
        ) {
            (false, _) => stale(),
            (true, None) => Content::Text(Text {
                uri: uri.to_owned(),
                start: 0,
                end: bytes.len(),
                text: String::from_utf8_lossy(bytes).into_owned(),
            }),
            (true, Some(span)) => bytes
                .get(span.clone())
                .and_then(|cut| std::str::from_utf8(cut).ok())
                .map_or_else(stale, |text| {
                    Content::Text(Text {
                        uri: uri.to_owned(),
                        start: span.start,
                        end: span.end,
                        text: text.to_owned(),
                    })
                }),
        }
    }

    /// A resolver with no port.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The same resolver, serving `scheme` through `port`.
    #[must_use]
    pub fn with(mut self, scheme: impl Into<String>, port: impl Port + 'static) -> Self {
        self.ports.insert(scheme.into(), Box::new(port));
        self
    }

    /// The content of each of `nodes`, or of everything under each, grouped by uri so a file is read once. A node
    /// that names no digest of its own is checked against the file's node of the same uri. A uri no port serves, or
    /// its port cannot read, answers `missing`.
    ///
    /// # Errors
    /// A node the graph does not hold.
    pub fn resolve(&self, lookup: &Lookup, nodes: &[&str], depth: Depth) -> Result<Resolved, Error> {
        let reached = nodes
            .iter()
            .map(|node| lookup.reach(node, depth))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        Ok(self.resolve_nodes(lookup.graph(), &reached))
    }

    /// [`Self::resolve`] for nodes already in hand, of a graph that need not be validated: `nodes` may be a slice of
    /// `graph`, whose file nodes are still where a node without a digest of its own finds the one it is checked by.
    #[must_use]
    pub fn resolve_nodes(&self, graph: &Graph, nodes: &[&Node]) -> Resolved {
        let located = nodes
            .iter()
            .filter_map(|node| Some((node.id.as_str(), Locator::of(node.source.as_ref()?)?)))
            .collect::<BTreeMap<_, _>>();
        let wanted = located
            .values()
            .filter(|locator| locator.hash.is_none())
            .map(|locator| locator.uri.as_str())
            .collect::<HashSet<_>>();
        let digests = Self::resolve_digests(graph, &wanted);
        let files = located.into_iter().fold(
            BTreeMap::<String, Vec<(&str, Locator)>>::new(),
            |mut files, (id, mut locator)| {
                locator.hash = locator.hash.take().or_else(|| digests.get(&locator.uri).cloned());
                files.entry(locator.uri.clone()).or_default().push((id, locator));
                files
            },
        );
        files
            .into_iter()
            .flat_map(|(uri, nodes)| self.resolve_file(&uri, nodes).collect::<Vec<_>>())
            .collect()
    }

    /// What each of `uris` answers whole, each file read once and checked against the digest the graph's file node
    /// names (none named, none checked). Keyed by uri: what a consumer that slices the text itself is handed.
    #[must_use]
    pub fn resolve_files(&self, graph: &Graph, uris: &[&str]) -> BTreeMap<String, Content> {
        let digests = Self::resolve_digests(graph, &uris.iter().copied().collect());
        uris.iter()
            .flat_map(|&uri| {
                let whole = Locator::whole(uri, digests.get(uri).cloned());
                self.resolve_file(uri, vec![(uri, whole)]).collect::<Vec<_>>()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
