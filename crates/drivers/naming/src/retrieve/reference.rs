//! The five questions answered from the graph in process: the oracle a driver is held to, and where seeded requests
//! come from.
//!
//! No engine, no mapping: the document's own labels and ids. A shortest path is not unique, so [`Reference::agrees`]
//! accepts any walk of the right ends and length; every other answer is compared whole.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use egraph_core::model::graph::{Edge, Graph};

use crate::retrieve::{Answer, Direction, Hops, Path, Retrieve, Shape};

/// A graph indexed by id and by the edges at each node.
#[derive(Debug)]
pub struct Reference<'a> {
    graph: &'a Graph,
    at: HashMap<&'a str, usize>,
    out: Vec<Vec<usize>>,
    into: Vec<Vec<usize>>,
}

/// `SplitMix64`: a seeded stream, so a request set is the same on every run and every machine.
struct Stream(u64);

impl Stream {
    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[allow(clippy::cast_possible_truncation, reason = "the remainder is under `bound`, a usize")]
    const fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    const fn one_in(&mut self, odds: usize) -> bool {
        self.below(odds) == 0
    }
}

impl<'a> Reference<'a> {
    /// Indexes `graph`; an edge whose end is not a node is ignored.
    #[must_use]
    pub fn of(graph: &'a Graph) -> Self {
        let at: HashMap<&str, usize> = graph
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.id.as_str(), index))
            .collect();
        let mut out = vec![Vec::new(); graph.nodes.len()];
        let mut into = vec![Vec::new(); graph.nodes.len()];
        for (index, edge) in graph.edges.iter().enumerate() {
            if let (Some(&from), Some(&to)) = (at.get(edge.from.as_str()), at.get(edge.to.as_str())) {
                out[from].push(index);
                into[to].push(index);
            }
        }
        Self { graph, at, out, into }
    }

    /// The edges at node `at` in `direction`, with the node at their other end.
    fn run_ends(&self, at: usize, direction: Direction) -> impl Iterator<Item = (&Edge, usize)> {
        let outward = (direction != Direction::In)
            .then_some(&self.out[at])
            .into_iter()
            .flatten()
            .map(|&index| (index, true));
        let inward = (direction != Direction::Out)
            .then_some(&self.into[at])
            .into_iter()
            .flatten()
            .map(|&index| (index, false));
        outward.chain(inward).filter_map(|(index, forward)| {
            let edge = &self.graph.edges[index];
            let other = if forward { &edge.to } else { &edge.from };
            self.at.get(other.as_str()).map(|&to| (edge, to))
        })
    }

    fn run_neighbours(&self, id: &str, direction: Direction, kind: Option<&str>) -> BTreeSet<String> {
        self.at
            .get(id)
            .into_iter()
            .flat_map(|&at| self.run_ends(at, direction))
            .filter(|(edge, _)| kind.is_none_or(|kind| edge.label == kind))
            .map(|(_, to)| self.graph.nodes[to].id.clone())
            .collect()
    }

    fn run_pattern(&self, from: &str, kind: &str, to: &str, name: Option<&str>) -> BTreeSet<(String, String)> {
        self.graph
            .edges
            .iter()
            .filter(|edge| edge.label == kind)
            .filter_map(|edge| {
                let (&a, &b) = (self.at.get(edge.from.as_str())?, self.at.get(edge.to.as_str())?);
                let (a, b) = (&self.graph.nodes[a], &self.graph.nodes[b]);
                (a.label == from && b.label == to && name.is_none_or(|name| b.name == name))
                    .then(|| (a.id.clone(), b.id.clone()))
            })
            .collect()
    }

    fn run_path(&self, from: &str, to: &str) -> Option<Path> {
        let (&start, &goal) = (self.at.get(from)?, self.at.get(to)?);
        let mut parent: HashMap<usize, usize> = HashMap::from([(start, start)]);
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front().filter(|&at| at != goal) {
            for (_, next) in self.run_ends(at, Direction::Out) {
                if let std::collections::hash_map::Entry::Vacant(slot) = parent.entry(next) {
                    slot.insert(at);
                    queue.push_back(next);
                }
            }
        }
        parent.contains_key(&goal).then(|| {
            let mut ids = vec![self.graph.nodes[goal].id.clone()];
            let mut at = goal;
            while at != start {
                at = parent[&at];
                ids.push(self.graph.nodes[at].id.clone());
            }
            ids.reverse();
            Path(ids)
        })
    }

    fn run_subgraph(&self, id: &str, hops: Hops, direction: Direction) -> Answer {
        let mut seen: HashSet<usize> = self.at.get(id).copied().into_iter().collect();
        let mut frontier: Vec<usize> = seen.iter().copied().collect();
        for _ in 0..hops.get() {
            frontier = frontier
                .iter()
                .flat_map(|&at| self.run_ends(at, direction).map(|(_, to)| to))
                .filter(|&to| seen.insert(to))
                .collect();
        }
        let nodes = seen.iter().map(|&at| self.graph.nodes[at].clone()).collect();
        let edges = self
            .graph
            .edges
            .iter()
            .filter(|edge| {
                [&edge.from, &edge.to]
                    .iter()
                    .all(|end| self.at.get(end.as_str()).is_some_and(|at| seen.contains(at)))
            })
            .cloned()
            .collect();
        Answer::subgraph(nodes, edges)
    }

    /// The answer to `request`, from the graph itself. An id the graph lacks asks for nothing: no node, no neighbours,
    /// no path, an empty subgraph. A node is at distance zero from itself.
    #[must_use]
    pub fn answer(&self, request: &Retrieve) -> Answer {
        match request {
            Retrieve::Lookup { id } => Answer::Node(self.at.get(id.as_str()).map(|&at| self.graph.nodes[at].clone())),
            Retrieve::Neighbours { id, direction, kind } => {
                Answer::Ids(self.run_neighbours(id, *direction, kind.as_deref()))
            }
            Retrieve::Pattern { from, kind, to, name } => {
                Answer::Pairs(self.run_pattern(from, kind, to, name.as_deref()))
            }
            Retrieve::Path { from, to } => Answer::Path(self.run_path(from, to)),
            Retrieve::Subgraph { id, hops, direction } => self.run_subgraph(id, *hops, *direction),
        }
    }

    fn run_walks(&self, request: &Retrieve, found: &Path) -> bool {
        let Retrieve::Path { from, to } = request else {
            return false;
        };
        let ids = found.ids();
        let expected = self.run_path(from, to);
        ids.first() == Some(from)
            && ids.last() == Some(to)
            && expected.is_some_and(|best| best.length() == found.length())
            && ids.windows(2).all(|pair| {
                self.run_neighbours(&pair[0], Direction::Out, None)
                    .contains(pair[1].as_str())
            })
    }

    /// Whether `answer` is what the graph says to `request`: equal, except that any shortest path will do.
    #[must_use]
    pub fn agrees(&self, request: &Retrieve, answer: &Answer) -> bool {
        match (self.answer(request), answer) {
            (Answer::Path(None), Answer::Path(found)) => found.is_none(),
            (Answer::Path(Some(_)), Answer::Path(Some(found))) => self.run_walks(request, found),
            (expected, found) => expected == *found,
        }
    }

    fn run_sample(&self, stream: &mut Stream, shape: Shape) -> Option<Retrieve> {
        let nodes = &self.graph.nodes;
        let edges = &self.graph.edges;
        let node = &nodes[stream.below(nodes.len())];
        let edge = edges.get(stream.below(edges.len().max(1)));
        let direction = [Direction::Out, Direction::In, Direction::Both][stream.below(3)];
        Some(match shape {
            Shape::Lookup => Retrieve::Lookup {
                id: if stream.one_in(10) {
                    format!("{}~", node.id)
                } else {
                    node.id.clone()
                },
            },
            Shape::Neighbours => Retrieve::Neighbours {
                id: node.id.clone(),
                direction,
                kind: stream
                    .one_in(2)
                    .then(|| {
                        self.run_ends(self.at[node.id.as_str()], direction)
                            .map(|(edge, _)| edge.label.clone())
                            .next()
                            .or_else(|| edge.map(|edge| edge.label.clone()))
                    })
                    .flatten(),
            },
            Shape::Pattern => {
                let edge = edge?;
                let (a, b) = (self.at.get(edge.from.as_str())?, self.at.get(edge.to.as_str())?);
                let target = &nodes[*b].name;
                Retrieve::Pattern {
                    from: nodes[*a].label.clone(),
                    kind: edge.label.clone(),
                    to: nodes[*b].label.clone(),
                    name: Some(if stream.one_in(5) {
                        format!("{target}~")
                    } else {
                        target.clone()
                    }),
                }
            }
            Shape::Path => {
                let mut at = self.at[node.id.as_str()];
                let steps = stream.below(7);
                for _ in 0..steps {
                    at = self
                        .run_ends(at, Direction::Out)
                        .nth(stream.below(self.out[at].len().max(1)))
                        .map_or(at, |(_, to)| to);
                }
                let to = if stream.one_in(3) {
                    nodes[stream.below(nodes.len())].id.clone()
                } else {
                    nodes[at].id.clone()
                };
                Retrieve::Path {
                    from: node.id.clone(),
                    to,
                }
            }
            Shape::Subgraph => Retrieve::Subgraph {
                id: node.id.clone(),
                hops: Hops(u8::try_from(1 + stream.below(usize::from(Hops::MAX))).unwrap_or(Hops::MAX)),
                direction,
            },
        })
    }

    /// `count` requests of one shape drawn from this graph with `seed`: mostly ones with an answer, some without.
    /// The same graph and seed give the same requests.
    #[must_use]
    pub fn sample(&self, seed: u64, shape: Shape, count: usize) -> Vec<Retrieve> {
        let mut stream = Stream(seed ^ (shape as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let mut requests = Vec::with_capacity(count);
        while requests.len() < count && !self.graph.nodes.is_empty() {
            requests.extend(self.run_sample(&mut stream, shape));
        }
        requests
    }
}
