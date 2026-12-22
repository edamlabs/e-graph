import { fileURLToPath } from 'node:url';
import { describe, expect, test } from 'vitest';
import { scan, scanText } from '../scan.mjs';

const HOME = fileURLToPath(new URL('../../../', import.meta.url));
const words = (path, text) => scanText(path, text).map((hit) => hit.word);

describe('the scan reads identifiers and strings, never comments', () => {
  test('identifiers split at case changes and underscores, plurals folded', () => {
    expect(words('crates/kernel/src/a.rs', 'let unitFiles = 1; fn run_module() {}')).toEqual(['file', 'module']);
  });

  test('string literals are interface text', () => {
    expect(words('renderer/src/a.js', "const t = 'Complexity of each finding';")).toEqual(['complexity', 'finding']);
    expect(words('crates/kernel/src/a.rs', 'let m = r#"a "loc" here"#;')).toEqual(['loc']);
  });

  test('comments say what they like', () => {
    expect(words('crates/kernel/src/a.rs', '// a module\n/* every file */ let x = 1;')).toEqual([]);
  });

  test('a lifetime is not a char literal opening a string', () => {
    expect(words('crates/kernel/src/a.rs', "fn f<'a>(x: &'a str) -> &'a str { let imports = x; imports }")).toEqual([
      'import',
      'import',
    ]);
  });

  test('a keyword is excepted only as itself', () => {
    expect(words('renderer/src/a.js', "import x from 'y'; function f() {} const importLabel = 1;")).toEqual(['import']);
  });
});

test('the core, the engine and the renderer speak no domain word outside the listed exceptions', () => {
  expect(scan(HOME)).toEqual([]);
});
