// Derived from Archify atlas.mjs moduleLabels (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// The shortest name that tells a container apart: the fewest trailing `/` segments of its path no other container shares.

const tail = (path, cut) => (cut === -1 ? path : path.slice(cut + 1));

/** Short names for `paths`, in order; a name widens only while another, still ambiguous, path shares it. */
export const short = (paths) => {
  const names = paths.map((p) => (p ? null : '.'));
  let open = paths.flatMap((p, i) => (p ? [{ i, cut: p.lastIndexOf('/') }] : []));
  const empty = paths.length - open.length;
  let first = true;
  while (open.length) {
    const counts = new Map(first && empty ? [['', empty]] : []);
    for (const o of open) counts.set(tail(paths[o.i], o.cut), (counts.get(tail(paths[o.i], o.cut)) ?? 0) + 1);
    first = false;
    open = open.filter((o) => {
      const t = tail(paths[o.i], o.cut);
      if (counts.get(t) === 1 || o.cut === -1) names[o.i] = counts.get(t) === 1 ? t : paths[o.i];
      return names[o.i] === null;
    });
    for (const o of open) o.cut = o.cut > 0 ? paths[o.i].lastIndexOf('/', o.cut - 1) : -1;
  }
  return names;
};
