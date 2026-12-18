//! Ladybug statements: schema-first DDL, bulk `COPY`, read back and the recursive-relationship traversals.

/// One Ladybug statement, by what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadybugStatement {
    Version,
    Count,
    MaxDepth,
    NodeTable,
    EdgeTable,
    CopyNodes,
    CopyEdges,
    ReadNodes,
    ReadEdges,
    Bfs,
    Sssp,
}

/// The `COPY` options: no header, a doubled quote escapes a quote.
const COPY_OPTIONS: &str = "HEADER=false, ESCAPE='\"'";
/// Quoted values may hold line breaks only when the reader is serial.
const COPY_SERIAL: &str = ", PARALLEL=false";

impl LadybugStatement {
    const fn body(self) -> &'static str {
        match self {
            Self::Version => "CALL db_version() RETURN *",
            Self::MaxDepth => "CALL var_length_extend_max_depth = {depth}",
            Self::Count => "MATCH (n:Node) RETURN count(n)",
            Self::NodeTable => {
                "CREATE NODE TABLE Node(id STRING, label STRING, name STRING, parent STRING, metrics STRING, \
                 props STRING, source STRING, traits STRING, PRIMARY KEY (id))"
            }
            Self::EdgeTable => "CREATE REL TABLE EDGE(FROM Node TO Node, label STRING, weight DOUBLE, props STRING)",
            Self::CopyNodes => "COPY Node FROM '{path}'",
            Self::CopyEdges => "COPY EDGE FROM '{path}'",
            Self::ReadNodes => {
                "MATCH (n:Node) RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::ReadEdges => {
                "MATCH (a:Node)-[e:EDGE]->(b:Node) \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::Bfs => {
                "MATCH (s:Node {id: $source})-[e:EDGE* SHORTEST 1..{depth}]->(t:Node) \
                 RETURN t.id AS id, length(e) AS value"
            }
            Self::Sssp => {
                "MATCH (s:Node {id: $source})-[e:EDGE* WSHORTEST(weight) 1..{depth}]->(t:Node) \
                 RETURN t.id AS id, cost(e) AS value"
            }
        }
    }

    /// The statement with its file `path` and traversal `depth` bound; `serial` reads quoted line breaks.
    #[must_use]
    pub fn text(self, path: &str, depth: usize, serial: bool) -> String {
        let options = match self {
            Self::CopyNodes | Self::CopyEdges => format!(" ({COPY_OPTIONS}{})", if serial { COPY_SERIAL } else { "" }),
            _ => String::new(),
        };
        let text = self
            .body()
            .replace("{path}", &path.replace('\'', "\\'"))
            .replace("{depth}", &depth.to_string());
        text + &options
    }
}
