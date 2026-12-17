// Filters by label, severity and search query: which containers, units, elements and particles stay lit.
// Pure data in, masks out; nothing here touches structure or the particle buffers' contents.
import { matchContainers } from './search.js';

const SEVERITY_ORDER = Object.freeze(['error', 'warning', 'info']);
const set = (list) => new Set(list ?? []);

/** Labels present in the projection (containers, units, elements), sorted. */
export const labelsOf = ({ containers, units, elements }) => [...new Set([...containers, ...units, ...elements].map((x) => x.label))].sort();

/** Severities present among the signals: known ones in error, warning, info order, then any other, sorted. */
export const severitiesOf = ({ signals }) => {
  const present = new Set(signals.map((s) => s.severity));
  return [...SEVERITY_ORDER.filter((s) => present.has(s)), ...[...present].filter((s) => !SEVERITY_ORDER.includes(s)).sort()];
};

/** The layer an item holds under `namespace`: its traits under the intrinsics' name, else its own annotation. */
const layerOf = (item, namespace, intrinsics) => (namespace === intrinsics?.name ? item.traits : item.annotations?.[namespace]);

/** The distinct `{ namespace, key }` pairs `fill(add)` reports, sorted. */
const pairsOf = (fill) => {
  const seen = new Map();
  fill((namespace, key) => seen.set(`${namespace}\0${key}`, { namespace, key }));
  return [...seen.entries()].sort(([a], [b]) => (a < b ? -1 : 1)).map(([, pair]) => pair);
};

/** Every `{ namespace, key }` some container, unit or element carries as its own: traits first, under the intrinsics' name, then annotations. */
export const annotationKeysOf = ({ containers, units, elements, intrinsics }) => {
  const items = [...containers, ...units, ...elements];
  const traits = intrinsics ? pairsOf((add) => items.forEach((item) => Object.keys(item.traits ?? {}).forEach((key) => add(intrinsics.name, key)))) : [];
  const own = pairsOf((add) => items.forEach((item) => Object.entries(item.annotations ?? {}).forEach(([namespace, values]) => Object.keys(values).forEach((key) => add(namespace, key)))));
  return [...traits, ...own];
};

/**
 * Compile `{ labels, severities, query, annotation }` against a projection (`names`: the containers' short names). Criteria combine with AND;
 * an empty list or blank query is no criterion. Returns `{ active, matches, containers, units, elements }` where the three
 * masks are Uint8Array (1 = stays lit) and `matches` is the container indices the query hit (null without a query).
 *
 * `annotation` is `{ namespace, key, value }`: an item holds it when its own annotation, or its trait when the namespace is
 * the intrinsics' name, under that key is the value (as text;
 * any member of a list), or, with no value, merely has the key.
 *
 * An element passes when its own label, its unit's or its container's is chosen (so a label can name any level; so can an
 * annotation), its signal's severity is chosen, and its container matches the query. A unit or container passes when anything below it does,
 * or, with nothing below to speak for it (no elements, no units), when it passes on its own label, listed signals and query.
 */
export const compileFilter = (projection, names, spec = {}) => {
  const { containers, units, elements, signals } = projection;
  const labels = set(spec.labels);
  const severities = set(spec.severities);
  const matches = matchContainers(containers, names, spec.query);
  const hits = matches && set(matches);
  const wanted = spec.annotation?.namespace && spec.annotation?.key ? spec.annotation : null;
  const active = labels.size > 0 || severities.size > 0 || matches !== null || wanted !== null;
  if (!active) {
    return { active, matches, containers: new Uint8Array(containers.length).fill(1), units: new Uint8Array(units.length).fill(1), elements: new Uint8Array(elements.length).fill(1) };
  }
  const queryOk = (c) => hits === null || hits.has(c);
  const labelOk = (...names_) => labels.size === 0 || names_.some((n) => labels.has(n));
  const holds = (item) => {
    const found = layerOf(item, wanted.namespace, projection.intrinsics)?.[wanted.key];
    return found !== undefined && (!wanted.value || [found].flat().some((x) => String(x) === String(wanted.value)));
  };
  const annotationOk = (...items) => wanted === null || items.some(holds);
  const severityOk = (list) => severities.size === 0 || list.some((s) => severities.has(s));
  const severityBy = (pick) => {
    const by = new Map();
    signals.forEach((s) => pick(s).forEach((i) => by.set(i, [...(by.get(i) ?? []), s.severity])));
    return by;
  };
  const ofUnit = severityBy((s) => s.units);
  const ofContainer = severityBy((s) => s.containers);

  const element = Uint8Array.from(elements, (e) => {
    const u = units[e.unit];
    const severity = e.signal === -1 ? [] : [signals[e.signal]?.severity];
    return Number(labelOk(e.label, u.label, containers[u.container].label) && severityOk(severity) && queryOk(u.container) && annotationOk(e, u, containers[u.container]));
  });
  const unit = new Uint8Array(units.length);
  const bare = units.map(() => true);
  elements.forEach((e, i) => {
    bare[e.unit] = false;
    unit[e.unit] ||= element[i];
  });
  units.forEach((u, i) => {
    unit[i] ||= Number(bare[i] && labelOk(u.label, containers[u.container].label) && severityOk(ofUnit.get(i) ?? []) && queryOk(u.container) && annotationOk(u, containers[u.container]));
  });
  const container = new Uint8Array(containers.length);
  const empty = containers.map(() => true);
  units.forEach((u, i) => {
    empty[u.container] = false;
    container[u.container] ||= unit[i];
  });
  containers.forEach((c, i) => {
    container[i] ||= Number(empty[i] && labelOk(c.label) && severityOk(ofContainer.get(i) ?? []) && queryOk(i) && annotationOk(c));
  });
  return { active, matches, containers: container, units: unit, elements: element };
};

/** Float32Array per particle, 1 = lit, 0 = filtered out; each particle follows its element, else its unit, else its container; decoration is always lit. */
export const particleMask = (built, filter) =>
  Float32Array.from({ length: built.count }, (_, i) =>
    built.element[i] >= 0 ? filter.elements[built.element[i]] : built.unit[i] >= 0 ? filter.units[built.unit[i]] : built.container[i] >= 0 ? filter.containers[built.container[i]] : 1,
  );
