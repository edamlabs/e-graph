import { en } from './en.js';
import { es } from './es.js';

export const DICTIONARIES = Object.freeze({ en, es });

/** Translator for a locale ('es', 'es-ES', 'en'): `t(key, { n })` fills `{n}`; an unknown locale falls back to English, an unknown key to the key. */
export const translator = (locale) => {
  const dict = DICTIONARIES[String(locale ?? 'en').slice(0, 2).toLowerCase()] ?? en;
  return (key, vars = {}) => (dict[key] ?? en[key] ?? key).replace(/\{(\w+)\}/g, (_, name) => String(vars[name] ?? `{${name}}`));
};
