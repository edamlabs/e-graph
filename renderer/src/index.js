// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// @edamlabs/egraph-renderer: draws an egraph projection as a 3D particle tree and lets the user explore it.
import { resolveConfig } from './config.js';
import { createOrbit } from './interaction/camera.js';
import { el, fmt } from './interaction/dom.js';
import { annotationKeysOf, compileFilter, labelsOf, particleMask, severitiesOf } from './interaction/filter.js';
import { createFinder } from './interaction/finder.js';
import { createLazy } from './interaction/lazy.js';
import { createWork } from './interaction/work.js';
import { createLabels } from './interaction/labels.js';
import { advance, createMotion } from './interaction/motion.js';
import { createPanel } from './interaction/panel.js';
import { pickUnit } from './interaction/pick.js';
import { selectionOf } from './interaction/selection.js';
import { short } from './interaction/short.js';
import { translator } from './i18n/index.js';
import { layout } from './layout/index.js';
import { consistency } from './particles/consistency.js';
import { buildParticles } from './particles/index.js';
import { buildCurves, buildThreads } from './particles/threads.js';
import { createScene } from './render/scene.js';
import { STYLE, STYLE_ID } from './render/style.js';
import { resolveTheme } from './themes/index.js';

export { DEFAULT_CONFIG, resolveConfig } from './config.js';
export { annotationKeysOf, compileFilter, labelsOf, particleMask, severitiesOf } from './interaction/filter.js';
export { matchContainers } from './interaction/search.js';
export { EMPTY_CUT, explore, foldable, toggle } from './collapse/index.js';
export { layout } from './layout/index.js';
export { buildParticles } from './particles/index.js';
export { buildThreads } from './particles/threads.js';
export { resolveTheme } from './themes/index.js';

const hasWebgl2 = () => {
  try {
    return Boolean(document.createElement('canvas').getContext('webgl2'));
  } catch {
    return false;
  }
};

const themeSpec = (projection, option) => (typeof option === 'string' ? { name: option } : { ...projection.theme, ...option });

/**
 * Mount a projection in `host`.
 * Options: `theme` (name or partial theme, over `projection.theme`), `locale` ('en' | 'es'), `config` (partial overrides of DEFAULT_CONFIG),
 * `door` (the base URL of an `egraph serve`: a selected node's annotation layers the projection left out are asked of it
 * on selection) and `under` (graph ids whose whole subtree is asked of the door as soon as the projection is drawn).
 * `strategies: true` adds a strategy selector to the panel; picking one emits 'strategy' (`{ type }`) for a host that re-projects
 * (`explore` does). Without it, a host that has only a projection shows no selector.
 * The root's `data-egraph-lazy` reads `loading`, `ready` or `failed` while the door is asked.
 * A selected node that carries a `source` also asks the door's `/content` for its text, once, and the panel shows it in a
 * `<pre>` block cut at `config.content.maxChars`; `data-egraph-content` reads `loading`, `ready` or `failed`.
 * With a door that offers annotators (`/annotators`), a selected node's panel lists them, each with "run on subtree": the
 * door sizes the subtree, runs it as a job, the panel follows its progress (and cancels it) and, once done, draws what it
 * left as it draws the lazy layers. The root's `data-egraph-job` reads `running`, `done`, `failed` or `cancelled`.
 * Returns `{ setProjection, select, clearSelection, setFilter, on, resetCamera, dispose }`; `on('select', fn)` hands `{ type, index }` or null.
 * `setFilter({ labels, severities, query, annotation: { namespace, key, value }, mode })` dims (`mode: 'dim'`, default) or hides (`'hide'`) what fails the filter, at draw time only.
 * Honours `prefers-reduced-motion` live: no growth animation and no idle rotation while it is on.
 */
export const createRenderer = (host, projection, options = {}) => {
  const config = resolveConfig(options.config);
  const t = translator(options.locale);
  const motion = createMotion(window.matchMedia?.bind(window));
  const handlers = { select: new Set(), expand: new Set(), strategy: new Set() };
  const cleanup = [];

  if (!document.getElementById(STYLE_ID)) document.head.append(el('style', { id: STYLE_ID, text: STYLE }));
  const stage = el('div', { class: 'egraph-stage' });
  const labelLayer = el('div', { class: 'egraph-labels' });
  const tip = el('div', { class: 'egraph-tip', hidden: '' });
  const home = el('button', { type: 'button', text: t('resetView') });
  const clear = el('button', { type: 'button', text: t('clearSelection'), disabled: '' });
  const legend = el('div', { class: 'egraph-float egraph-legend' });
  const find = el('div', { class: 'egraph-find' });
  const body = el('div', { class: 'egraph-body', 'aria-live': 'polite' });
  const root = el(
    'div',
    { class: 'egraph', lang: options.locale ?? 'en' },
    el(
      'section',
      { class: 'egraph-main' },
      stage,
      el('div', { class: 'egraph-float egraph-tl' }, el('div', { class: 'egraph-seg' }, home, clear)),
      legend,
      el('p', { class: 'egraph-hint', text: t('hint') }),
    ),
    el('aside', { class: 'egraph-side' }, find, body),
  );
  stage.append(labelLayer, tip);
  host.replaceChildren(root);

  let live = null;
  let state = { sel: null, dirty: true, grown: motion.reduced ? 1 : 0, idleSince: performance.now(), frameId: 0, last: 0 };
  const EMPTY_FILTER = Object.freeze({ labels: [], severities: [], query: '', mode: 'dim', annotation: null });
  let filter = EMPTY_FILTER;
  let finder = null;
  let makeFinder = null;
  let compiled = null;

  const emit = (type, payload) => handlers[type].forEach((fn) => fn(payload));

  /** What height means under each strategy: the layer the kernel ranks, the nesting depth under containment. */
  const HEIGHTS = Object.freeze({ containment: 'legendDepth' });
  const swatch = (color, text, cls = '') => el('span', {}, el('i', { class: cls, style: `background:${color}` }), text);
  const drawLegend = (theme, strategy) =>
    legend.replaceChildren(
      swatch(theme.palette.element, t('legendPlain')),
      swatch(theme.severities.info, t('legendInfo')),
      swatch(theme.severities.warning, t('legendWarning')),
      el('span', { text: t('legendSize') }),
      el('span', { class: 'egraph-height', text: t(HEIGHTS[strategy] ?? 'legendHeight') }),
      swatch(theme.palette.thread, t('legendThread'), 'thread'),
    );

  const teardown = () => {
    live?.work?.stop();
    live?.scene.dispose();
    live = null;
    compiled = null;
  };

  const applySelection = (sel) => {
    if (!live) return;
    const { projection: p, layoutResult, built, scene, panel } = live;
    const picked = selectionOf(p, layoutResult, sel);
    const any = picked.containers.size > 0 || picked.units.size > 0;
    const at = built.elementParticle[picked.ring] * 3;
    const ringAt = picked.ring === -1 ? null : { x: built.position[at], y: built.position[at + 1], z: built.position[at + 2] };
    scene.select({
      keep: any ? Float32Array.from(built.unit, (u, i) => (picked.units.has(u) || picked.containers.has(built.container[i]) ? 1 : 0)) : null,
      lines: buildCurves(picked.lines, config.threads.selectionLift, config),
      ring: any ? ringAt : null,
    });
    panel.show(any ? sel : null);
    if (any) clear.removeAttribute('disabled');
    else clear.setAttribute('disabled', '');
    root.dataset.egraphSelection = any ? `${sel.type}:${sel.index}` : '';
    state.dirty = true;
  };

  /** Compile the current filter and push it to the cloud, the labels and the match list; no structure is touched. */
  const applyFilter = () => {
    if (!live) return;
    compiled = compileFilter(live.projection, live.names, filter);
    const mask = compiled.active ? particleMask(live.built, compiled) : null;
    live.scene.filter(mask, filter.mode === 'hide');
    root.dataset.egraphLit = String(mask ? mask.reduce((n, lit) => n + (lit > 0 ? 1 : 0), 0) : live.built.count);
    live.matches = compiled.matches && new Set(compiled.matches);
    finder?.show(compiled.matches, live.names, live.projection.containers.map((c) => c.path));
    state.dirty = true;
  };

  /** Wait for the door, then show what it brought: the filter offers any new key, the panel redraws the selection. */
  const ask = (asking) => {
    const at = live;
    root.dataset.egraphLazy = 'loading';
    asking.then(
      () => {
        if (live !== at) return;
        finder = makeFinder(at.projection);
        finder.sync(filter);
        applyFilter();
        at.panel.show(state.sel);
        root.dataset.egraphLazy = 'ready';
      },
      () => live === at && (root.dataset.egraphLazy = 'failed'),
    );
  };

  /** A job moved: the root says how it stands, the panel redraws its work, and a finished one brings its layers to the filter and the panel. */
  const watch = (at, entry) => {
    if (live !== at) return;
    root.dataset.egraphJob = entry.state;
    if (entry.state !== 'done') return at.panel.refresh();
    finder = makeFinder(at.projection);
    finder.sync(filter);
    applyFilter();
    at.panel.show(state.sel);
  };

  /** Wait for the door's text of the selected node, then redraw the panel with it: `data-egraph-content` reads `loading`, `ready` or `failed`. */
  const askText = (asking) => {
    const at = live;
    root.dataset.egraphContent = 'loading';
    asking.then(
      () => {
        if (live !== at) return;
        at.panel.show(state.sel);
        root.dataset.egraphContent = 'ready';
      },
      () => live === at && (root.dataset.egraphContent = 'failed'),
    );
  };

  /** A selected container, unit or element whose layers the door still holds is asked for them. */
  const askFor = (sel) => {
    const item = live?.lazy && { container: live.projection.containers, unit: live.projection.units, element: live.projection.elements }[sel?.type]?.[sel.index];
    if (item && !live.lazy.loaded(item.id)) ask(live.lazy.load(item.id));
    if (item?.source?.uri && !live.lazy.contentLoaded(item.id)) askText(live.lazy.content(item.id));
  };

  const select = (sel) => {
    const size = live && { container: live.projection.containers.length, unit: live.projection.units.length, element: live.projection.elements.length, signal: live.projection.signals.length };
    const valid = Number.isInteger(sel?.index) && sel.index >= 0 && sel.index < (size?.[sel.type] ?? 0);
    state.sel = valid ? { type: sel.type, index: sel.index } : null;
    applySelection(state.sel);
    askFor(state.sel);
    emit('select', state.sel);
  };

  const mount = (next) => {
    teardown();
    const theme = resolveTheme(themeSpec(next, options.theme));
    stage.querySelector('.egraph-fallback')?.remove();
    drawLegend(theme, next.strategy);
    const layoutResult = layout(next, config);
    const built = buildParticles(next, layoutResult, theme, config);
    const consistent = consistency(next, built);
    root.dataset.egraphDrawn = String(built.elementParticle.filter((i) => i >= 0).length);
    root.dataset.egraphConsistent = String(consistent.ok);
    state = { ...state, sel: null, grown: motion.reduced ? 1 : 0, dirty: true, idleSince: performance.now() };
    const names = short(next.containers.map((c) => c.path));
    const unitNames = short(next.units.map((u) => u.name));
    filter = EMPTY_FILTER;
    makeFinder = (p) =>
      createFinder({
        root: find, labels: labelsOf(p), severities: severitiesOf(p), annotations: annotationKeysOf(p), theme, t, maxResults: config.find.maxResults,
        onChange: (spec) => ((filter = spec), applyFilter()),
        onPick: (index) => select({ type: 'container', index }),
      });
    finder = makeFinder(next);
    const lazy = options.door ? createLazy({ door: options.door, projection: next }) : null;
    const work = lazy ? createWork({ door: options.door, land: lazy.land }) : null;
    const panel = createPanel({ root: body, projection: next, unitNames, t, theme, consistent, limit: config.content.maxChars, work, onSelect: select, onFold: (index) => emit('expand', { index, id: next.containers[index].id, open: next.containers[index].collapsed }), onStrategy: options.strategies ? (type) => emit('strategy', { type }) : null });
    if (!hasWebgl2()) {
      stage.prepend(el('p', { class: 'egraph-fallback', text: t('noWebgl') }));
      panel.show(null);
      return;
    }
    const scene = createScene({ stage, built, threadVerts: buildThreads(next, layoutResult, config), theme, config, reduced: motion.reduced, ariaLabel: t('canvas') });
    const orbit = createOrbit(scene, config);
    const labels = createLabels({
      layer: labelLayer, projection: next, layoutResult, scene, t, theme, config,
      onSelect: (index) => (state.sel?.type === 'container' && state.sel.index === index ? select(null) : select({ type: 'container', index })),
    });
    live = { projection: next, names, unitNames, layoutResult, built, scene, orbit, labels, panel, lazy, work, matches: null };
    panel.show(null);
    applyFilter();
    resize();
    const at = live;
    work?.on((ns, id, entry) => watch(at, entry));
    work?.offer().then(() => live === at && panel.show(state.sel));
    if (lazy && options.under?.length) ask(Promise.all(options.under.map((id) => lazy.load(id, 'subtree'))));
  };

  const resize = () => {
    const r = stage.getBoundingClientRect();
    if (!live || !r.width || !r.height) return;
    live.scene.resize(r.width, r.height);
    state.dirty = true;
  };

  const frame = (now) => {
    if (live && host.isConnected && host.getClientRects().length > 0) {
      const dt = state.last ? Math.min(now - state.last, 100) : 16;
      const step = advance({ reduced: motion.reduced, grown: state.grown, dt, idleFor: now - state.idleSince, config });
      if (step.grown !== state.grown) {
        state.grown = step.grown;
        live.scene.uniforms.uGrow.value = state.grown * config.scene.growOvershoot;
        state.dirty = true;
      }
      if (step.idle) {
        live.orbit.idle(dt);
        state.dirty = true;
      }
      if (state.dirty) {
        live.scene.render();
        live.labels.place(state.sel?.type === 'container' ? state.sel.index : -1, live.matches, compiled?.active ? compiled.containers : null);
        state.dirty = false;
      }
      state.last = now;
    } else state.last = 0;
    state.frameId = requestAnimationFrame(frame);
  };

  // ##### POINTER #####
  let drag = null;
  let hover = -1;
  const pick = (e) => {
    const r = e.target.getBoundingClientRect();
    return pickUnit(live.layoutResult.unitCenter, live.scene.project, e.clientX - r.left, e.clientY - r.top, config.pick);
  };
  const onDown = (e) => {
    drag = { x: e.clientX, y: e.clientY, moved: false };
    e.target.setPointerCapture(e.pointerId);
    state.idleSince = Infinity;
  };
  const onMove = (e) => {
    if (drag) {
      const [dx, dy] = [e.clientX - drag.x, e.clientY - drag.y];
      drag.moved ||= Math.abs(dx) + Math.abs(dy) > 2;
      live.orbit.rotate(dx, dy);
      Object.assign(drag, { x: e.clientX, y: e.clientY });
      state.dirty = true;
      return;
    }
    const r = e.target.getBoundingClientRect();
    const u = pick(e);
    if (u !== hover) {
      hover = u;
      e.target.style.cursor = u === -1 ? 'grab' : 'pointer';
    }
    tip.hidden = u === -1;
    if (u === -1) return;
    const { units, elements } = live.projection;
    const count = elements.filter((x) => x.unit === u).length;
    tip.replaceChildren(
      el('b', { text: live.unitNames[u] }),
      ...(live.unitNames[u] === units[u].name ? [] : [el('span', { text: units[u].name }), el('br')]),
      `${live.names[units[u].container]} · ${fmt(units[u].size)} ${t('size')} · ${fmt(count)} ${t('elements')}`,
    );
    tip.style.transform = `translate(${Math.min(e.clientX - r.left + 14, r.width - 300)}px, ${e.clientY - r.top + 14}px)`;
  };
  const onUp = (e) => {
    if (drag && !drag.moved) {
      const u = pick(e);
      select(u === -1 ? null : { type: 'unit', index: u });
    }
    drag = null;
    state.idleSince = performance.now();
  };
  const onWheel = (e) => {
    if (!live || e.target !== live.scene.canvas) return;
    e.preventDefault();
    live.orbit.zoom(e.deltaY > 0 ? 1.08 : 0.92);
    state.dirty = true;
    state.idleSince = performance.now();
  };
  const resetCamera = () => {
    live?.orbit.reset();
    state.dirty = true;
  };
  // ### The canvas is recreated with each projection; listeners sit on the stage and act only on events aimed at the canvas.
  const onCanvas = (fn) => (e) => live && e.target === live.scene.canvas && fn(e);
  const stageListeners = [
    ['pointerdown', onCanvas(onDown)], ['pointermove', onCanvas(onMove)], ['pointerup', onCanvas(onUp)],
    ['pointerleave', () => (tip.hidden = true)], ['dblclick', onCanvas(resetCamera)], ['wheel', onWheel],
  ];
  stageListeners.forEach(([type, fn]) => {
    stage.addEventListener(type, fn, { passive: false });
    cleanup.push(() => stage.removeEventListener(type, fn));
  });

  home.addEventListener('click', resetCamera);
  clear.addEventListener('click', () => select(null));
  const onKey = (e) => e.key === 'Escape' && state.sel && host.getClientRects().length > 0 && select(null);
  document.addEventListener('keydown', onKey);
  cleanup.push(() => document.removeEventListener('keydown', onKey));
  const observer = window.ResizeObserver ? new ResizeObserver(resize) : null;
  observer?.observe(stage);

  mount(projection);
  state.frameId = requestAnimationFrame(frame);

  return {
    /** Replace the data; the camera is kept, the selection cleared, the growth plays again. */
    setProjection(next) {
      mount(next);
      emit('select', null);
    },
    /** Select `{ type: 'container' | 'unit' | 'element' | 'signal', index }`. */
    select,
    clearSelection: () => select(null),
    /**
     * Filter what is drawn: `labels` (kinds), `severities`, `query` (container name or path), `annotation` (an own annotation
     * `{ namespace, key, value }`; value blank: any); keys left out keep their value.
     * What fails dims, or with `mode: 'hide'` vanishes. A new projection resets the filter.
     */
    setFilter(spec) {
      filter = { ...filter, ...spec };
      finder?.sync(filter);
      applyFilter();
    },
    /** Subscribe to 'select' (`{ type, index }` or null), 'expand' or 'strategy'; returns the unsubscribe function. */
    on(type, handler) {
      handlers[type].add(handler);
      return () => handlers[type].delete(handler);
    },
    resetCamera,
    /** The camera's orbit `{ theta, phi, dist, home }`, or null before the first draw. */
    camera: () => live?.orbit.state() ?? null,
    dispose() {
      cancelAnimationFrame(state.frameId);
      observer?.disconnect();
      cleanup.forEach((fn) => fn());
      motion.dispose();
      teardown();
      host.replaceChildren();
    },
  };
};
