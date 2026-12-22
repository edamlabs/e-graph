import { BLOSSOM } from './blossom.js';
import { MOSS } from './moss.js';

const THEMES = Object.freeze({ blossom: BLOSSOM, moss: MOSS });

const HEX = /^#([0-9a-f]{6})$/i;

/** [r, g, b] in 0..1 of a '#rrggbb' string, with no colour management: Archify's r128 values, hex / 255. */
export const rgb = (style) => {
  const digits = HEX.exec(style)?.[1];
  if (digits === undefined) throw new TypeError(`theme colour must be #rrggbb, got ${style}`);
  const n = Number.parseInt(digits, 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
};

/**
 * The theme to draw with. `spec` is `projection.theme` or an explicit option: a name selects a built-in theme,
 * and any field it carries overrides that theme's (a theme that carries only `name` is the built-in one).
 */
export const resolveTheme = (spec) => {
  const base = THEMES[spec?.name] ?? BLOSSOM;
  return Object.freeze({
    ...base,
    ...spec,
    palette: { ...base.palette, ...spec?.palette },
    severities: { ...base.severities, ...spec?.severities },
    labels: { ...base.labels, ...spec?.labels },
    hazePerSize: spec?.hazePerSize ?? base.hazePerSize,
  });
};
