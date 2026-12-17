// Our engine's graph against the analyser's, as measures with bars: the same four sets and the signals, compared by name.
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
  const module = (n) => {
    let at = n;
    while (at.label !== 'Module') at = byId.get(at.parent);
    return at.name;
  };
  return {
    modules: of('Module', (n) => `${n.name}|${n.props.label}`),
    files: of('File', (n) => `${n.name}|${module(n)}|${m(n, 'loc')}`),
    functions: of('Function', (n) => `${byId.get(n.parent).name}|${n.name}|${m(n, 'order')}|${m(n, 'complexity')}|${m(n, 'nesting')}|${m(n, 'length')}`),
    imports: new Set(graph.edges.map((e) => `${byId.get(e.from).name}|${byId.get(e.to).name}`)),
    signals: new Set((graph.signals ?? []).map((s) => `${s.id}|${s.kind}|${s.severity}|${s.message ?? ''}`)),
  };
};

/** A node by what it is whatever id its graph gave it: a module by name, a file by path, a function by file, name and order. */
const stable = (graph) => {
  const byId = new Map(graph.nodes.map((n) => [n.id, n]));
  return (id) => {
    const n = byId.get(id);
    return `${n.label}:${n.label === 'Function' ? `${byId.get(n.parent).name}|${n.name}|${n.metrics.order}` : n.name}`;
  };
};

/** What each signal id names (its nodes, then its edges as pairs), by stable key. */
const named = (graph) => {
  const key = stable(graph);
  return new Map((graph.signals ?? []).map((s) => [s.id, [...new Set([...(s.nodes ?? []).map(key), ...(s.edges ?? []).map(([a, b]) => `${key(a)} -> ${key(b)}`)])].sort().join('\n')]));
};

/** Share of the signal ids both graphs have whose named nodes and edges agree. */
const nodesAgreement = (ours, theirs) => {
  const [a, b] = [named(ours), named(theirs)];
  const shared = [...a.keys()].filter((id) => b.has(id));
  return shared.length === 0 ? 1 : shared.filter((id) => a.get(id) === b.get(id)).length / shared.length;
};

/** Lowest agreement each set may show. */
export const BARS = Object.freeze({ modules: 1, files: 1, functions: 0.99, imports: 0.98, signals: 1 });

/** Agreement per set (Jaccard) and whether each meets its bar. */
export const parity = (ours, theirs) => {
  const [a, b] = [sets(ours), sets(theirs)];
  const score = Object.fromEntries(Object.keys(BARS).map((k) => [k, jaccard(a[k], b[k])]));
  score.signalNodes = nodesAgreement(ours, theirs);
  return { score, ok: Object.keys(BARS).every((k) => score[k] >= BARS[k]) && score.signalNodes === 1 };
};
