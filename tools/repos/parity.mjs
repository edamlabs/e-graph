// Our engine's graph against the analyser's, as measures with bars: the same four sets, compared by name.
const jaccard = (a, b) => {
  const both = [...a].filter((x) => b.has(x)).length;
  const all = a.size + b.size - both;
  return all === 0 ? 1 : both / all;
};

/** The comparable sets of a graph document: modules with their label, files with their module and size, functions with their measures, import pairs. */
export const sets = (graph) => {
  const byId = new Map(graph.nodes.map((n) => [n.id, n]));
  const of = (label, key) => new Set(graph.nodes.filter((n) => n.label === label).map(key));
  const m = (n, k) => n.metrics[k];
  return {
    modules: of('Module', (n) => `${n.name}|${n.props.label}`),
    files: of('File', (n) => `${n.name}|${byId.get(n.parent).name}|${m(n, 'loc')}`),
    functions: of('Function', (n) => `${byId.get(n.parent).name}|${n.name}|${m(n, 'order')}|${m(n, 'complexity')}|${m(n, 'nesting')}|${m(n, 'length')}`),
    imports: new Set(graph.edges.map((e) => `${byId.get(e.from).name}|${byId.get(e.to).name}`)),
  };
};

/** Lowest agreement each set may show. */
export const BARS = Object.freeze({ modules: 1, files: 1, functions: 0.99, imports: 0.98 });

/** Agreement per set (Jaccard) and whether each meets its bar. */
export const parity = (ours, theirs) => {
  const [a, b] = [sets(ours), sets(theirs)];
  const score = Object.fromEntries(Object.keys(BARS).map((k) => [k, jaccard(a[k], b[k])]));
  return { score, ok: Object.keys(BARS).every((k) => score[k] >= BARS[k]) };
};
