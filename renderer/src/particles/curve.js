// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// The two Bézier curves Archify draws with, as plain math on {x,y,z}: three.js is not needed to build buffers.

const AXES = ['x', 'y', 'z'];

/** Point of the cubic Bézier p0..p3 at t (Bernstein terms, in three.js' order). */
export const cubic = (t, p0, p1, p2, p3) => {
  const k = 1 - t;
  return Object.fromEntries(AXES.map((a) => [a, k * k * k * p0[a] + 3 * k * k * t * p1[a] + 3 * k * t * t * p2[a] + t * t * t * p3[a]]));
};

/** Point of the quadratic Bézier p0, p1, p2 at t. */
export const quadratic = (t, p0, p1, p2) => {
  const k = 1 - t;
  return Object.fromEntries(AXES.map((a) => [a, k * k * p0[a] + 2 * k * t * p1[a] + t * t * p2[a]]));
};
