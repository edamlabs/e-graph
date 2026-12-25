// The ontology domain proven end to end: a tree of ontology files — RDF/XML, Turtle, an import between two of them and a
// subclass cycle — read by the domain under both readings, projected and drawn consistent by the renderer, and the
// graph itself drawn through the wasm core.
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { open, state } from './support.mjs';

const HOME = fileURLToPath(new URL('../../', import.meta.url));
const CLI = join(HOME, 'target/release/egraph');
const CORPUS = 'tests/resources/domains/ontology';
const FILES = ['pizza/pizza.owl', 'w3c/sosa.ttl', 'w3c/ssn.ttl', 'owlapi/dublincore.rdf'];
const OUT = 'renderer/demo/data/ontology';
const TREE = join(OUT, 'tree');
const READINGS = ['containment', 'layers'];
/** The trunk each reading must grow from: the root under containment; under layers, whichever layer the layout weighs. */
const TRUNKS = { containment: 'tree:', layers: expect.any(String) };
const CYCLE = 'subclass-cycle:http://purl.org/dc/terms/AgentClass';
/** What the legend says height is: nesting depth under containment, the dependency layer otherwise. */
const HEIGHTS = { containment: 'height = nesting depth', layers: 'height = dependency layer' };

const egraph = (...args) => {
  const run = spawnSync(CLI, args, { cwd: HOME, encoding: 'utf8' });
  expect(run.status, `egraph ${args[0]}: ${run.stderr}`).toBe(0);
};

/** The projection at `url` laid out by the renderer's own layout: the trunk, the units and the flowers drawn. */
const placed = (page, url) =>
  page.evaluate(async (src) => {
    const { layout } = await import('/renderer/src/layout/index.js');
    const { DEFAULT_CONFIG } = await import('/renderer/src/config.js');
    const projection = await (await fetch(src)).json();
    const laid = layout(projection, DEFAULT_CONFIG);
    return {
      trunk: projection.containers[laid.trunk]?.id ?? null,
      units: projection.units.length,
      flowers: laid.unitCenter.filter(Boolean).length,
      theme: projection.theme?.name ?? null,
    };
  }, url);

test.describe('a tree of ontologies is drawn under both readings', { tag: '@integrity' }, () => {
  test.describe.configure({ mode: 'serial' });

  test.beforeAll(() => {
    mkdirSync(join(HOME, TREE), { recursive: true });
    FILES.forEach((file) => copyFileSync(join(HOME, CORPUS, file), join(HOME, TREE, basename(file))));
    READINGS.forEach((reading) => {
      const dir = join(OUT, reading);
      mkdirSync(join(HOME, dir), { recursive: true });
      egraph('scan', TREE, '--domain', 'ontology', '--reading', reading, '--out', dir);
      egraph('project', '--graph', join(dir, 'graph.json'), '--view', join(dir, 'view.json'), '--out', join(dir, 'projection.json'));
    });
  });
  test.afterAll(() => rmSync(join(HOME, OUT), { recursive: true, force: true }));

  test('every file is read and the Dublin Core cycle is signalled', () => {
    const graph = JSON.parse(readFileSync(join(HOME, OUT, 'containment/graph.json'), 'utf8'));
    const ontologies = graph.nodes.filter((node) => node.label === 'Ontology');
    expect(ontologies.length).toBe(FILES.length);
    expect(ontologies.every((node) => node.traits?.error === undefined)).toBe(true);
    expect(graph.edges.some((edge) => edge.label === 'imports')).toBe(true);
    expect(graph.signals.map((signal) => signal.id)).toContain(CYCLE);
  });

  for (const reading of READINGS) {
    test(`${reading}: drawn consistent, a flower per term`, async ({ page }) => {
      const src = `/${OUT}/${reading}/projection.json`;
      await page.emulateMedia({ reducedMotion: 'reduce' });
      const { errors } = await open(page, { src, locale: 'en' });
      expect(errors).toEqual([]);
      expect((await state(page)).egraphConsistent).toBe('true');
      await expect(page.locator('.egraph-height')).toHaveText(HEIGHTS[reading]);
      const laid = await placed(page, src);
      expect(laid.trunk).toEqual(TRUNKS[reading]);
      expect(laid.units).toBeGreaterThan(0);
      expect(laid.flowers).toBe(laid.units);
      expect(laid.theme).toBe('blossom');
      await page.screenshot({ path: join(HOME, `.ergon/reports/acceptance/ontology-${reading}.png`) });
    });

    test(`${reading}: the graph itself is drawn through the wasm core`, async ({ page }) => {
      const dir = `/${OUT}/${reading}`;
      const { errors } = await open(page, { graph: `${dir}/graph.json`, view: `${dir}/view.json`, depth: 8 });
      expect(errors).toEqual([]);
      expect((await state(page)).egraphConsistent).toBe('true');
    });
  }
});
