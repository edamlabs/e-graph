// Demo: loads a projection.json by ?src= (default: the contract example) and draws it. ?locale=es switches the language.
import { createRenderer } from '../src/index.js';

const EXAMPLE = '/tests/resources/contracts/projection.json';
const DATASETS = ['minimal', 'archify', 'aivo', 'e-law', 'langchain-core'];
const params = new URLSearchParams(location.search);
const src = params.get('src') ?? EXAMPLE;
const locale = params.get('locale') ?? 'en';

const bar = document.getElementById('egraph-bar');
const host = document.getElementById('egraph-host');
const status = document.createElement('span');

const link = (label, target) => {
  const a = document.createElement('button');
  a.type = 'button';
  a.textContent = label;
  a.setAttribute('aria-pressed', String(src === target));
  a.addEventListener('click', () => {
    const next = new URLSearchParams(params);
    next.set('src', target);
    location.search = next.toString();
  });
  return a;
};
bar.append(link('contract example', EXAMPLE), ...DATASETS.map((name) => link(name, `/tests/resources/archify/${name}/projection.json`)), status);

const response = await fetch(src);
if (!response.ok) {
  status.textContent = `${src}: HTTP ${response.status}`;
  throw new Error(`cannot load ${src}`);
}
const projection = await response.json();
status.textContent = `${projection.containers.length} containers · ${projection.units.length} units · ${projection.elements.length} elements`;
const renderer = createRenderer(host, projection, { locale });
renderer.on('select', (sel) => (status.textContent = sel ? `${sel.type} #${sel.index}` : `${projection.containers.length} containers · ${projection.units.length} units · ${projection.elements.length} elements`));
window.egraph = renderer;
