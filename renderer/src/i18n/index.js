import { en } from './en.js';
import { es } from './es.js';

export const DICTIONARIES = Object.freeze({ en, es });

/**
 * Translator for a locale ('es', 'es-ES', 'en'): `t(key, { n })` fills `{n}`, and `n === 1` reads `<key>_one` when it exists;
 * an unknown locale falls back to English, an unknown key to the key.
 */
export const translator = (locale) => {
  const dict = DICTIONARIES[String(locale ?? 'en').slice(0, 2).toLowerCase()] ?? en;
  const pick = (key, n) => (n === 1 && (dict[`${key}_one`] ?? en[`${key}_one`])) || dict[key] || en[key] || key;
  return (key, vars = {}) => pick(key, vars.n).replace(/\{(\w+)\}/g, (_, name) => String(vars[name] ?? `{${name}}`));
};
