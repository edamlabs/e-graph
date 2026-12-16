// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// @edamlabs/egraph-renderer: draws an egraph projection as a 3D particle tree and lets the user explore it.
import { resolveConfig } from './config.js';
import { createOrbit } from './interaction/camera.js';
import { el, fmt } from './interaction/dom.js';
import { createLabels } from './interaction/labels.js';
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
 * Options: `theme` (name or partial theme, over `projection.theme`), `locale` ('en' | 'es'), `config` (partial overrides of DEFAULT_CONFIG).
 * Returns `{ setProjection, select, clearSelection, on, resetCamera, dispose }`; `on('select', fn)` hands `{ type, index }` or null.
 */
export const createRenderer = (host, projection, options = {}) => {
  const config = resolveConfig(options.config);
  const t = translator(options.locale);
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const handlers = { select: new Set(), expand: new Set() };
  const cleanup = [];

  if (!document.getElementById(STYLE_ID)) document.head.append(el('style', { id: STYLE_ID, text: STYLE }));
  const stage = el('div', { class: 'egraph-stage' });
  const labelLayer = el('div', { class: 'egraph-labels' });
  const tip = el('div', { class: 'egraph-tip', hidden: '' });
  const home = el('button', { type: 'button', text: t('resetView') });
  const clear = el('button', { type: 'button', text: t('clearSelection'), disabled: '' });
  const legend = el('div', { class: 'egraph-float egraph-legend' });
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
    el('aside', { class: 'egraph-side' }, body),
  );
  stage.append(labelLayer, tip);
  host.replaceChildren(root);

  let live = null;
  let state = { sel: null, dirty: true, grown: reduced ? 1 : 0, idleSince: performance.now(), frameId: 0, last: 0 };

  const emit = (type, payload) => handlers[type].forEach((fn) => fn(payload));

  const swatch = (color, text, cls = '') => el('span', {}, el('i', { class: cls, style: `background:${color}` }), text);
  const drawLegend = (theme) =>
    legend.replaceChildren(
      swatch(theme.palette.element, t('legendPlain')),
      swatch(theme.severities.info, t('legendInfo')),
      swatch(theme.severities.warning, t('legendWarning')),
      el('span', { text: t('legendSize') }),
      el('span', { text: t('legendHeight') }),
      swatch(theme.palette.thread, t('legendThread'), 'thread'),
    );

  const teardown = () => {
    live?.scene.dispose();
    live = null;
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

  const select = (sel) => {
    const size = live && { container: live.projection.containers.length, unit: live.projection.units.length, element: live.projection.elements.length, signal: live.projection.signals.length };
    const valid = Number.isInteger(sel?.index) && sel.index >= 0 && sel.index < (size?.[sel.type] ?? 0);
    state.sel = valid ? { type: sel.type, index: sel.index } : null;
    applySelection(state.sel);
    emit('select', state.sel);
  };

  const mount = (next) => {
    teardown();
    const theme = resolveTheme(themeSpec(next, options.theme));
    stage.querySelector('.egraph-fallback')?.remove();
    drawLegend(theme);
    const layoutResult = layout(next, config);
    const built = buildParticles(next, layoutResult, theme, config);
    const consistent = consistency(next, built);
    root.dataset.egraphDrawn = String(built.elementParticle.filter((i) => i >= 0).length);
    root.dataset.egraphConsistent = String(consistent.ok);
    state = { ...state, sel: null, grown: reduced ? 1 : 0, dirty: true, idleSince: performance.now() };
    const panel = createPanel({ root: body, projection: next, t, theme, consistent, onSelect: select });
    if (!hasWebgl2()) {
      stage.prepend(el('p', { class: 'egraph-fallback', text: t('noWebgl') }));
      panel.show(null);
      return;
    }
    const scene = createScene({ stage, built, threadVerts: buildThreads(next, layoutResult, config), theme, config, reduced, ariaLabel: t('canvas') });
    const orbit = createOrbit(scene, config);
    const labels = createLabels({
      layer: labelLayer, projection: next, layoutResult, scene, t, theme,
      onSelect: (index) => (state.sel?.type === 'container' && state.sel.index === index ? select(null) : select({ type: 'container', index })),
    });
    live = { projection: next, names: short(next.containers.map((c) => c.path)), layoutResult, built, scene, orbit, labels, panel };
    panel.show(null);
    resize();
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
      if (!reduced) {
        if (state.grown < 1) {
          state.grown = Math.min(1, state.grown + dt / config.scene.growMs);
          live.scene.uniforms.uGrow.value = state.grown * config.scene.growOvershoot;
          state.dirty = true;
        }
        if (now - state.idleSince > config.camera.idleMs) {
          live.orbit.idle(dt);
          state.dirty = true;
        }
      }
      if (state.dirty) {
        live.scene.render();
        live.labels.place(state.sel?.type === 'container' ? state.sel.index : -1);
        state.dirty = false;
      }
      state.last = now;
    } else state.last = 0;
    state.frameId = requestAnimationFrame(frame);
  };

  // ----- pointer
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
    tip.replaceChildren(el('b', { text: units[u].name }), `${live.names[units[u].container]} · ${fmt(units[u].size)} ${t('size')} · ${fmt(count)} ${t('elements')}`);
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
  // The canvas is recreated with each projection; listeners sit on the stage and act only on events aimed at the canvas.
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
    /** Subscribe to 'select' (`{ type, index }` or null) or 'expand' (phase 5); returns the unsubscribe function. */
    on(type, handler) {
      handlers[type].add(handler);
      return () => handlers[type].delete(handler);
    },
    resetCamera,
    dispose() {
      cancelAnimationFrame(state.frameId);
      observer?.disconnect();
      cleanup.forEach((fn) => fn());
      teardown();
      host.replaceChildren();
    },
  };
};
