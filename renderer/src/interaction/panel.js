// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// The generic side panel: name, label, path, totals, signals and the source link of whatever is selected, or the overview.
import { foldable } from '../collapse/index.js';
import { STRATEGIES } from '../collapse/strategy.js';
import { layersOf, overviewOf, sectionsOf } from './annotations.js';
import { el, fmt } from './dom.js';
import { short } from './short.js';

const SAFE_URI = /^https?:\/\//i;
const SEVERITY_RANK = Object.freeze({ error: 0, warning: 1, info: 2 });

const tiles = (list) => el('div', { class: 'egraph-tiles' }, list.map(([v, k]) => el('div', {}, el('b', { text: fmt(v) }), el('span', { text: k }))));
const heading = (title, note) => el('h5', { class: 'egraph-h' }, title, note ? el('small', { text: note }) : null);

/** Everything the panel needs to know about one projection; `show(sel)` renders the selection into `root`. */
export const createPanel = ({ root, projection, unitNames, t, theme, consistent, limit = Infinity, work = null, onSelect, onFold, onStrategy }) => {
  const { containers, units, elements, signals, namespaces = [], intrinsics } = projection;
  const declared = intrinsics ? [intrinsics, ...namespaces] : namespaces;
  const notes = (item, rolled) => sectionsOf(layersOf(item, intrinsics), declared, rolled, t);
  const names = short(containers.map((c) => c.path));
  const dot = (severity) => el('i', { style: `background:${theme.severities[severity] ?? theme.palette.element}` });
  const row = (sel, severity, name, note) => {
    const b = el('button', { type: 'button', class: 'egraph-rel' }, dot(severity), el('span', { text: name }), el('em', { text: note ?? '' }));
    b.addEventListener('click', () => onSelect(sel));
    return b;
  };
  const worst = (list) => list.map((s) => signals[s].severity).sort((a, b) => (SEVERITY_RANK[a] ?? 3) - (SEVERITY_RANK[b] ?? 3))[0];
  const signalRow = (i) => row({ type: 'signal', index: i }, signals[i].severity, signals[i].message || signals[i].kind, signals[i].severity);
  const signalList = (list) => (list.length ? [heading(t('signals'), fmt(list.length)), ...list.map(signalRow)] : [heading(t('signals')), el('p', { class: 'egraph-note', text: t('noSignals') })]);
  const sourceOf = (item) => {
    const uri = item.source?.uri;
    return uri ? [heading(t('source')), SAFE_URI.test(uri) ? el('a', { class: 'egraph-loc', href: uri, target: '_blank', rel: 'noopener', text: uri }) : el('p', { class: 'egraph-loc', text: uri })] : [];
  };
  const REFUSED = Object.freeze({ stale: 'contentStale', missing: 'contentMissing' });
  const contentOf = ({ content }) => {
    if (!content) return [];
    if (content.text === undefined) return [heading(t('content')), el('p', { class: 'egraph-note', text: t(REFUSED[content.state] ?? REFUSED.missing) })];
    const cut = content.text.length > limit;
    return [heading(t('content'), cut ? t('contentCut', { n: fmt(limit), all: fmt(content.text.length) }) : null), el('pre', { class: 'egraph-code', text: content.text.slice(0, limit) })];
  };
  const JOB_STATES = Object.freeze({ running: 'jobRunning', done: 'jobDone', failed: 'jobFailed', cancelled: 'jobCancelled' });
  const action = (name, text, onClick, attrs = {}) => {
    const b = el('button', { type: 'button', class: 'egraph-fold', 'data-egraph-action': name, text, ...attrs });
    b.addEventListener('click', onClick);
    return b;
  };
  /** One annotator's row for a node: the action over its subtree, then how the last run stands (count, bar, words, cancel). */
  const jobRow = (annotator, id) => {
    const entry = work.entry(annotator.name, id);
    const running = entry?.state === 'running';
    return el(
      'div',
      { class: 'egraph-job', 'data-egraph-annotator': annotator.name, 'data-state': entry?.state ?? 'idle' },
      el('b', { text: annotator.name }),
      el('em', { text: annotator.cascade === 'up' ? `${annotator.scope} · ${t('cascade')}` : annotator.scope }),
      action('run', t('runSubtree'), () => work.run(annotator.name, id), running ? { disabled: '' } : {}),
      entry?.nodes != null ? el('span', { class: 'egraph-note', text: t('workNodes', { n: fmt(entry.nodes) }) }) : null,
      entry ? el('progress', { max: '1', value: String(entry.progress ?? 0) }) : null,
      entry ? el('span', { class: 'egraph-note', text: t(JOB_STATES[entry.state]) }) : null,
      running ? action('cancel', t('cancel'), () => work.cancel(annotator.name, id)) : null,
      entry?.message ? el('p', { class: 'egraph-err', text: entry.message }) : null,
    );
  };
  /** What the door offers to run on a node, redrawn in place by `refresh()` while a job moves; nothing when it offers none. */
  let refill = null;
  const workOf = (item) => {
    const offered = work?.offered()?.annotators ?? [];
    if (!offered.length) return [];
    const box = el('div', { class: 'egraph-work' });
    refill = () => box.replaceChildren(...offered.map((annotator) => jobRow(annotator, item.id)));
    refill();
    return [heading(t('work'), fmt(offered.length)), box];
  };
  const kick = (text, severity) => el('p', { class: 'egraph-kick' }, dot(severity), text);
  const title = (text, sub) => [el('h4', { class: 'egraph-title', text }), sub ? el('p', { class: 'egraph-sub', text: sub }) : null];

  const fold = (c) => {
    const way = foldable(projection, c);
    if (!way) return [];
    const b = el('button', { type: 'button', class: 'egraph-fold', text: t(way === 'open' ? 'unfold' : 'fold') });
    b.addEventListener('click', () => onFold(c));
    return [b];
  };
  const touching = (test) => signals.map((_, i) => i).filter((i) => test(signals[i]));

  const views = {
    container: (c) => {
      const k = containers[c];
      const list = touching((s) => s.containers.includes(c) || s.units.some((u) => units[u].container === c) || s.elements.some((e) => units[elements[e].unit].container === c));
      const role = k.trunk ? t('trunkRole') : k.treeParent === -1 ? t('groundRole') : t('layerOf', { n: k.layer });
      const related = [
        ...(k.treeParent === -1 ? [] : [[k.treeParent, t('branch'), k.branchWeight]]),
        ...containers.flatMap((o, i) => (o.treeParent === c ? [[i, t('branch'), o.branchWeight]] : [])),
        ...projection.threads.flatMap((th) => (th.from === c ? [[th.to, t('thread'), th.weight]] : th.to === c ? [[th.from, t('thread'), th.weight]] : [])),
      ];
      return [
        kick(`${role}${k.inCycle ? ` · ${t('inCycle')}` : ''}`, worst(list)),
        ...title(names[c], `${k.label} · ${k.path}`),
        ...fold(c),
        tiles([[k.totals.units, t('units')], [k.totals.elements, t('elements')], [k.totals.size, t('size')]]),
        ...notes(k, true),
        ...workOf(k),
        ...signalList(list),
        ...(related.length ? [heading(t('related'), fmt(related.length)), ...related.map(([i, kind, w]) => row({ type: 'container', index: i }, undefined, names[i], `${kind} · ${fmt(w)}`))] : []),
      ];
    },
    unit: (u) => {
      const k = units[u];
      const own = elements.map((_, i) => i).filter((i) => elements[i].unit === u);
      const list = touching((s) => s.units.includes(u) || s.elements.some((e) => elements[e].unit === u));
      return [
        kick(k.label, worst(list)),
        ...title(unitNames[u], k.name),
        tiles([[k.size, t('size')], [own.length, t('elements')]]),
        ...notes(k, true),
        ...workOf(k),
        heading(t('belongsTo')),
        row({ type: 'container', index: k.container }, undefined, names[k.container], containers[k.container].path),
        ...signalList(list),
        ...(own.length ? [heading(t('elements'), fmt(own.length)), ...own.slice().sort((a, b) => elements[b].size - elements[a].size).slice(0, 8).map((i) => row({ type: 'element', index: i }, signals[elements[i].signal]?.severity, elements[i].name, fmt(elements[i].size)))] : []),
        ...sourceOf(k),
        ...contentOf(k),
      ];
    },
    element: (e) => {
      const k = elements[e];
      const s = signals[k.signal];
      return [
        kick(k.label, s?.severity),
        ...title(k.name, `${t('belongsTo')} ${unitNames[k.unit]}`),
        tiles([[k.size, t('size')]]),
        ...notes(k, false),
        ...workOf(k),
        ...signalList(k.signal === -1 ? [] : [k.signal]),
        ...sourceOf(k),
        ...contentOf(k),
      ];
    },
    signal: (i) => {
      const s = signals[i];
      return [
        kick(`${s.kind} · ${s.severity}`, s.severity),
        ...title(s.message || s.kind, s.id),
        tiles([[s.containers.length, t('containers')], [s.units.length, t('units')], [s.elements.length, t('elements')]]),
        heading(t('affects')),
        ...s.containers.map((c) => row({ type: 'container', index: c }, undefined, names[c])),
        ...s.units.map((u) => row({ type: 'unit', index: u }, undefined, unitNames[u])),
        ...s.elements.map((e) => row({ type: 'element', index: e }, s.severity, elements[e].name)),
      ];
    },
  };

  /** The strategy selector: only where the host can re-project (`onStrategy` given), with the projection's own strategy chosen. */
  const strategyPicker = () => {
    if (!onStrategy) return null;
    const select = el('select', { class: 'egraph-strategy', 'aria-label': t('strategy') }, STRATEGIES.map((name) => el('option', { value: name, text: t(`strategy_${name}`) })));
    select.value = projection.strategy;
    select.addEventListener('change', () => onStrategy(select.value));
    return el('label', { class: 'egraph-pick' }, el('span', { text: t('strategy') }), select);
  };

  const overview = () => {
    const ranked = signals.map((_, i) => i).sort((a, b) => (SEVERITY_RANK[signals[a].severity] ?? 3) - (SEVERITY_RANK[signals[b].severity] ?? 3));
    return [
      kick(projection.strategy ?? projection.domain ?? ''),
      ...title(projection.title ?? t('overview'), projection.domain),
      tiles([[containers.length, t('containers')], [units.length, t('units')], [elements.length, t('elements')]]),
      tiles([[signals.length, t('signals')], [projection.links.length, t('links')], [projection.threads.length, t('threads')]]),
      el('p', { class: `egraph-note ${consistent.ok ? 'ok' : 'bad'}`, text: consistent.ok ? t('consistent', { elements: fmt(elements.length), units: fmt(units.length) }) : t('inconsistent') }),
      ...overviewOf(projection, t),
      ...signalList(ranked.slice(0, 12)),
    ];
  };

  return {
    /** Render `sel` ({ type, index }) or, with a falsy `sel`, the overview. */
    show(sel) {
      refill = null;
      root.replaceChildren(...[strategyPicker(), ...(views[sel?.type]?.(sel.index) ?? overview())].filter(Boolean));
      root.scrollTop = 0;
    },
    /** Redraw the work section of what is shown, and nothing else: a job moves while the reader scrolls. */
    refresh() {
      refill?.();
    },
  };
};
