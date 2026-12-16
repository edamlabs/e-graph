// Container search: a case-insensitive substring over the short name and the full path.

/** Distance from each container to its tree root along `treeParent`, memoised, no recursion. */
const depths = (containers) => {
  const depth = containers.map(() => -1);
  containers.forEach((_, start) => {
    const chain = [];
    let at = start;
    while (at !== -1 && depth[at] === -1) {
      chain.push(at);
      at = containers[at].treeParent;
    }
    const base = at === -1 ? 0 : depth[at] + 1;
    chain.reduceRight((d, i) => ((depth[i] = d), d + 1), base);
  });
  return depth;
};

/**
 * Container indices matching `query`, top-level containers first (shallower in the tree before deeper), a hit in the short
 * name before one only in the path, then projection order. A blank query is inactive and returns `null`; no hit returns [].
 */
export const matchContainers = (containers, names, query) => {
  const needle = String(query ?? '').trim().toLowerCase();
  if (!needle) return null;
  const depth = depths(containers);
  return containers
    .flatMap((c, i) => {
      const byName = names[i].toLowerCase().includes(needle);
      return byName || c.path.toLowerCase().includes(needle) ? [{ i, d: depth[i], miss: byName ? 0 : 1 }] : [];
    })
    .sort((a, b) => a.d - b.d || a.miss - b.miss || a.i - b.i)
    .map((x) => x.i);
};
