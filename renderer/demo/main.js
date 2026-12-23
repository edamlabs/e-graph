// Demo: loads a projection.json by ?src= (default: the contract example) and draws it. ?locale=es switches the language.
// ?door=<egraph serve URL> draws the door's projection and asks it for annotation layers on selection; ?under=<ids> preloads subtrees.
import { loadCore } from '../src/core/index.js';
import { EMPTY_CUT, createRenderer, explore } from '../src/index.js';

const EXAMPLE = '/tests/resources/contracts/projection.json';
const SYNTH = '/renderer/demo/data/synth/graph.json';
const DATASETS = ['minimal', 'archify', 'aivo', 'e-law', 'langchain-core', 'django'];
const params = new URLSearchParams(location.search);
const door = params.get('door');
const under = params.get('under')?.split(',').filter(Boolean) ?? [];
const src = params.get('src') ?? (door ? `${door}/projection` : EXAMPLE);
const locale = params.get('locale') ?? 'en';

const bar = document.getElementById('egraph-bar');
const host = document.getElementById('egraph-host');
const status = document.createElement('span');

const link = (label, target) => {
  const a = document.createElement('button');
  a.type = 'button';
  a.textContent = label;
  a.setAttribute('aria-pressed', String(!params.has('graph') && src === target));
  a.addEventListener('click', () => {
    const next = new URLSearchParams(params);
    next.set('src', target);
    location.search = next.toString();
  });
  return a;
};
const synth = document.createElement('button');
synth.type = 'button';
synth.textContent = 'synth · fold';
synth.setAttribute('aria-pressed', String(params.has('graph')));
synth.addEventListener('click', () => (location.search = `graph=${SYNTH}`));
bar.append(link('contract example', EXAMPLE), ...DATASETS.map((name) => link(name, `/tests/resources/domains/code/archify/${name}/projection.json`)), synth, status);

const status0 = (p) => `${p.containers.length} containers · ${p.units.length} units · ${p.elements.length} elements`;
const load = async (url) => {
  const response = await fetch(url);
  if (!response.ok) {
    status.textContent = `${url}: HTTP ${response.status}`;
    throw new Error(`cannot load ${url}`);
  }
  return response.json();
};

/** ?graph= (+ ?view=, ?depth=): the core runs here, in WebAssembly, and folding re-projects; otherwise ?src= draws a projection. */
const graphSrc = params.get('graph');
let current;
if (graphSrc) {
  const [graph, view, core] = await Promise.all([load(graphSrc), load(params.get('view') ?? graphSrc.replace(/graph\.json$/, 'view.json')), loadCore()]);
  const limits = { maxDepth: Number(params.get('depth') ?? 2), containerBudget: 400, unitBudget: 20000 };
  const folded = { ...view, limits };
  const first = core.project(graph, folded, EMPTY_CUT);
  const renderer = createRenderer(host, first, { locale, strategies: true });
  explore({ renderer, core, graph, view: folded, projection: first, onProject: (p, cut) => ((current = p), (status.textContent = `${status0(p)} · open ${cut.expanded.length} · closed ${cut.collapsed.length}`)) });
  renderer.on('select', (sel) => sel && (status.textContent = `${sel.type} #${sel.index} · ${status0(current)}`));
  window.egraph = renderer;
} else {
  const projection = await load(src);
  status.textContent = status0(projection);
  const renderer = createRenderer(host, projection, { locale, ...(door && { door, under }) });
  renderer.on('select', (sel) => (status.textContent = sel ? `${sel.type} #${sel.index}` : status0(projection)));
  window.egraph = renderer;
}
