// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b

/**
 * Index of the unit whose centre is closest to the pointer on screen (within `pick.radius` pixels), or -1.
 * Among near ties, the one closest to the camera wins. `project` maps a world point to [x, y, depth].
 */
export const pickUnit = (unitCenter, project, x, y, pick) => {
  const limit = pick.radius ** 2;
  const best = unitCenter.reduce(
    (acc, center, i) => {
      if (!center) return acc;
      const [sx, sy, sz] = project(center);
      const d = (sx - x) ** 2 + (sy - y) ** 2;
      return d < limit && (d < acc.d - pick.tie || (d < acc.d + pick.tie && sz < acc.z)) ? { i, d, z: sz } : acc;
    },
    { i: -1, d: limit, z: 2 },
  );
  return best.i;
};
