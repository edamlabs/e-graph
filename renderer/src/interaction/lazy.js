// The extrinsic layers a projection left out, asked of an `egraph serve` door when they are wanted: a node on click, a
// subtree ahead of time. What the door answers lands on the projection's own items, so panel and filter read it as theirs.

const DEPTH = Object.freeze({ node: 'node', subtree: 'subtree' });

/** Graph id to the drawn item, and each item's drawn children as ids: what an answer lands on, and what a subtree covers. */
const indexOf = ({ containers, units, elements }) => {
  const items = new Map([...containers, ...units, ...elements].map((item) => [item.id, item]));
  const below = new Map();
  const under = (parent, child) => parent && (below.get(parent.id) ?? below.set(parent.id, []).get(parent.id)).push(child.id);
  containers.forEach((c) => under(containers[c.containmentParent], c));
  units.forEach((u) => under(containers[u.container], u));
  elements.forEach((e) => under(units[e.unit], e));
  return { items, below };
};

/**
 * `load(id, depth)` asks `${door}/annotations` for a node (`'node'`, the default) or the subtree under it (`'subtree'`),
 * once per node, and merges the answer into the items: own layers into `annotations`, roll-ups into `rollup`. A subtree
 * marks every drawn node under it as loaded. `loaded(id)` says whether a node's layers are already here.
 */
export const createLazy = ({ door, projection, fetch = globalThis.fetch }) => {
  const { items, below } = indexOf(projection);
  const done = new Set();
  const pending = new Map();
  const merge = (field, id, layers) => {
    const item = items.get(id);
    if (item) item[field] = { ...item[field], ...layers };
  };
  const cover = (id) => {
    const stack = [id];
    while (stack.length) {
      const at = stack.pop();
      done.add(at);
      stack.push(...(below.get(at) ?? []));
    }
  };
  const ask = async (id, depth) => {
    const query = new URLSearchParams({ node: id, depth });
    const response = await fetch(`${door}/annotations?${query.toString().replaceAll('+', '%20')}`);
    if (!response.ok) throw new Error(`${door}: HTTP ${response.status} for ${id}`);
    const slice = await response.json();
    Object.entries(slice.layers ?? {}).forEach(([at, layers]) => merge('annotations', at, layers));
    Object.entries(slice.rollups ?? {}).forEach(([at, layers]) => merge('rollup', at, layers));
    depth === DEPTH.subtree ? cover(id) : done.add(id);
  };
  const loaded = (id) => done.has(id);
  return {
    loaded,
    load(id, depth = DEPTH.node) {
      if (loaded(id)) return Promise.resolve();
      const key = `${depth}\0${id}`;
      if (!pending.has(key)) pending.set(key, ask(id, depth).finally(() => pending.delete(key)));
      return pending.get(key);
    },
  };
};
