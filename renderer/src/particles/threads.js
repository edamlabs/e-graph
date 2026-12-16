// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
import { DEFAULT_CONFIG } from '../config.js';
import { quadratic } from './curve.js';

/**
 * Vertices (pairs of points, 3 floats each) of arched curves between {from, to} points, for a LineSegments.
 * Each arch lifts by `lift` plus a share of its length, so long threads clear the crown.
 */
export const buildCurves = (pairs, lift, config = DEFAULT_CONFIG) => {
  const { segments, spread } = config.threads;
  const verts = pairs.flatMap(({ from, to }) => {
    const mid = { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 + lift + Math.hypot(to.x - from.x, to.y - from.y, to.z - from.z) * spread, z: (from.z + to.z) / 2 };
    const points = Array.from({ length: segments + 1 }, (_, d) => quadratic(d / segments, from, mid, to));
    return points.slice(0, -1).flatMap((p, i) => [p.x, p.y, p.z, points[i + 1].x, points[i + 1].y, points[i + 1].z]);
  });
  return Float32Array.from(verts);
};

/** Thread vertices of every `projection.threads` entry whose two containers are placed. */
export const buildThreads = (projection, layoutResult, config = DEFAULT_CONFIG) =>
  buildCurves(
    projection.threads.filter((t) => layoutResult.nodes[t.from] && layoutResult.nodes[t.to]).map((t) => ({ from: layoutResult.nodes[t.from], to: layoutResult.nodes[t.to] })),
    config.threads.lift,
    config,
  );
