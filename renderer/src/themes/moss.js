// A cool, green palette: the second built-in theme, proof that the look changes by data alone (phase 4).

export const MOSS = Object.freeze({
  name: 'moss',
  background: '#080c0a',
  palette: Object.freeze({
    bark: '#dcebd9',
    branch: '#b9d6b4',
    haze: '#9fd0a6',
    ground: '#8fa596',
    element: '#e3f2df',
    thread: '#8fd3e8',
    selection: '#f4e7a1',
  }),
  severities: Object.freeze({ info: '#7fd6a0', warning: '#e8c547', error: '#ff6b4a' }),
  labels: Object.freeze({}),
  hazePerSize: 0.25,
});
