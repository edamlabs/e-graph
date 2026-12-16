// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// HTML labels over containers and the layer ticks on the case's left edge, projected to the screen each frame.
import { chooseLabels, TIER } from './budget.js';
import { el } from './dom.js';
import { short } from './short.js';

/** Label buttons for every container and a tick label per height level; `place()` repositions them for the current camera. */
export const createLabels = ({ layer, projection, layoutResult, scene, t, theme, config, onSelect }) => {
  const { containers } = projection;
  const hasCycles = projection.stats?.hasCycles ?? false;
  const { nodes, trunk, blob, maxRank, layerY, trunkHeight } = layoutResult;
  const names = short(containers.map((c) => c.path));
  const baseLayer = containers[trunk]?.layer ?? 0;
  const buttons = containers.map((c, i) => {
    const b = el('button', { type: 'button', class: `egraph-lbl${i === trunk ? ' core' : ''}${c.collapsed ? ' folded' : ''}`, text: c.collapsed ? `${names[i]} +` : names[i] });
    const color = theme.labels[c.label]?.color;
    if (color) b.style.color = color;
    b.addEventListener('click', () => onSelect(i));
    return b;
  });
  const levelText = (r) =>
    hasCycles ? (r === 0 ? t('levelTrunk') : t('level', { n: r })) : r === 0 ? t('layerFoundations', { n: baseLayer }) : t('layer', { n: baseLayer + r });
  const ticks = Array.from({ length: maxRank + 1 }, (_, r) => ({ r, node: el('span', { class: 'egraph-layer', text: levelText(r) }) }));
  layer.replaceChildren(...buttons, ...ticks.map((x) => x.node));

  const half = scene.half;
  const corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
  let tickCorner = -1;

  return {
    /**
     * Reposition the labels for the current camera and show at most `config.labels.max` of them. `selected` is the selected
     * container index or -1 (always labelled); `matches` is the search hit set or null; `lit` the filter's container mask or null.
     * Priority: selection, trunk, search matches, then nearest to the camera; overlapping labels are hidden.
     */
    place(selected, matches = null, lit = null) {
      const [W, H] = scene.size;
      const items = containers.map((_, i) => {
        const anchor = i === trunk ? { x: 0, y: trunkHeight * 0.42, z: 0 } : { x: nodes[i].x, y: nodes[i].y + blob[i] + 0.06, z: nodes[i].z };
        const [x, y, z] = scene.project(anchor);
        const w = buttons[i].offsetWidth || 60;
        const tier = selected === i ? TIER.selected : i === trunk ? TIER.trunk : matches?.has(i) ? TIER.match : TIER.rest;
        return { i, x, y, w, depth: z, tier, box: [x - w / 2, y - 18, x + w / 2, y], hidden: !(z < 1 && x > 0 && x < W && y > 0 && y < H) };
      });
      const shown = chooseLabels(items, config.labels.max);
      items.forEach(({ i, x, y, w }) => {
        const b = buttons[i];
        b.style.transform = `translate(${Math.round(x - w / 2)}px, ${Math.round(y - 18)}px)`;
        b.hidden = !shown.has(i);
        b.classList.toggle('on', selected === i);
        b.classList.toggle('hit', Boolean(matches?.has(i)));
        b.classList.toggle('dim', (matches !== null && !matches.has(i)) || (lit !== null && !lit[i]));
      });
      // ### Layer ticks go on whichever vertical edge of the case is at the viewer's left.
      const screenX = corners.map(([x, z]) => scene.project({ x, y: 0, z })[0]);
      const left = screenX.indexOf(Math.min(...screenX));
      const [cx, cz] = corners[left];
      if (left !== tickCorner) {
        tickCorner = left;
        const len = Math.hypot(cx, cz) || 1;
        const inward = { x: (-cx / len) * 0.14, z: (-cz / len) * 0.14 };
        scene.setTicks(Float32Array.from(ticks.flatMap(({ r }) => [cx, layerY[r] + (r === 0 ? 0.02 : 0), cz, cx + inward.x, layerY[r] + (r === 0 ? 0.02 : 0), cz + inward.z])));
      }
      ticks.forEach(({ r, node }) => {
        const [x, y, z] = scene.project({ x: cx, y: layerY[r] + (r === 0 ? 0.02 : 0), z: cz });
        node.style.transform = `translate(${Math.round(x) - 8}px, ${Math.round(y) - 9}px) translateX(-100%)`;
        node.hidden = z >= 1 || x < (node.offsetWidth || 90) + 12;
      });
    },
  };
};
