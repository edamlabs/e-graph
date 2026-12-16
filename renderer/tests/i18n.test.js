import { expect, test } from 'vitest';
import { DICTIONARIES, translator } from '../src/i18n/index.js';

test('a count of one takes the singular form when the dictionary has one', () => {
  const en = translator('en');
  expect(en('hits', { n: 1 })).toBe('1 match');
  expect(en('hits', { n: 3 })).toBe('3 matches');
  expect(translator('es')('hits', { n: 1 })).toBe('1 coincidencia');
});

test('every locale has the same keys as English', () => {
  const keys = Object.keys(DICTIONARIES.en).sort();
  Object.values(DICTIONARIES).forEach((dict) => expect(Object.keys(dict).sort()).toEqual(keys));
});
