// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// Archify's palette: the colours of its particle block, its thread and selection lines, and its canvas clear colour.

export const BLOSSOM = Object.freeze({
  name: 'blossom',
  background: '#0c0a0e',
  palette: Object.freeze({
    bark: '#f2e2e6',
    branch: '#e9cdd6',
    haze: '#f1c9d4',
    ground: '#b9a3ad',
    element: '#f7e6ea',
    thread: '#c9b8ff',
    selection: '#ffd1dc',
  }),
  severities: Object.freeze({ info: '#ff8fb1', warning: '#ff3b6b', error: '#ff1f4b' }),
  labels: Object.freeze({}),
  hazePerSize: 0.25,
});
