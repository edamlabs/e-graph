// Annotations as the panel reads them: generic over whatever namespaces and keys a projection carries.
// Nothing here knows a namespace, a key or what a value means; it lays out what the projection says.
import { el } from './dom.js';

/** One value as text: scalars as written, lists joined, anything else as JSON. */
export const valueText = (value) =>
  Array.isArray(value) ? value.map(valueText).join(', ') : value !== null && typeof value === 'object' ? JSON.stringify(value) : String(value);

/**
 * What the panel and the filter read of an item: its traits as one more layer under the intrinsics' name, first, then its
 * extrinsic annotations; its trait roll-up likewise before its roll-up. Without intrinsics, the item as it is.
 */
export const layersOf = (item, intrinsics) => {
  const [own, rollup] = [item.annotations ?? {}, item.rollup ?? {}];
  if (!intrinsics) return { annotations: own, rollup };
  const named = (values) => (values && Object.keys(values).length ? { [intrinsics.name]: values } : {});
  return { annotations: { ...named(item.traits), ...own }, rollup: { ...named(item.traitRollup), ...rollup } };
};

const text = (layer, key) => (layer && Object.hasOwn(layer, key) ? valueText(layer[key]) : null);

/**
 * The rows of one item: `[{ namespace, version, keys: [{ key, own, rollup }] }]`, namespaces in the order the projection
 * declares them (any other after, sorted), keys sorted; `own` and `rollup` are text, or null when absent. `item.annotations`
 * and `item.rollup` are what the projection carries; either may be missing.
 */
export const rowsOf = (item, namespaces = []) => {
  const [own, rollup] = [item.annotations ?? {}, item.rollup ?? {}];
  const declared = namespaces.map((n) => n.name);
  const rest = [...new Set([...Object.keys(own), ...Object.keys(rollup)])].filter((n) => !declared.includes(n)).sort();
  return [...declared, ...rest]
    .filter((namespace) => namespace in own || namespace in rollup)
    .map((namespace) => ({
      namespace,
      version: namespaces.find((n) => n.name === namespace)?.version ?? null,
      keys: [...new Set([...Object.keys(own[namespace] ?? {}), ...Object.keys(rollup[namespace] ?? {})])].sort().map((key) => ({
        key,
        own: text(own[namespace], key),
        rollup: text(rollup[namespace], key),
      })),
    }));
};

const heading = (title, note) => el('h5', { class: 'egraph-h' }, title, note ? el('small', { text: note }) : null);

const table = (row, rolled, t) =>
  el(
    'table',
    { class: 'egraph-ann', 'data-ns': row.namespace },
    rolled ? el('tr', {}, el('th', { text: '' }), el('th', { text: t('own') }), el('th', { text: t('rollup') })) : null,
    row.keys.map(({ key, own, rollup }) =>
      el('tr', { 'data-key': key }, el('th', { text: key }), el('td', { 'data-col': 'own', text: own ?? '' }), rolled ? el('td', { 'data-col': 'rollup', text: rollup ?? '' }) : null),
    ),
  );

/** Panel sections for one item: a heading and a key table per namespace; `rolled` adds the roll-up column. Nothing when it has none. */
export const sectionsOf = (item, namespaces, rolled, t) =>
  rowsOf(item, namespaces).flatMap((row) => [heading(row.namespace, row.version), table(row, rolled, t)]);

/** Overview sections: the declared namespaces, the graph's own values per namespace, then the failed annotators. */
export const overviewOf = (projection, t) => {
  const { namespaces = [], annotations = {}, annotationErrors = [] } = projection;
  return [
    ...(namespaces.length
      ? [heading(t('namespaces'), String(namespaces.length)), ...namespaces.map((n) => el('p', { class: 'egraph-ns', 'data-egraph-annotations': n.name }, el('b', { text: n.name }), el('span', { text: `${n.version} · ${n.provenance}` })))]
      : []),
    ...sectionsOf({ annotations }, namespaces, false, t),
    ...(annotationErrors.length
      ? [
          heading(t('annotationErrors'), String(annotationErrors.length)),
          ...annotationErrors.map((e) =>
            el('p', { class: 'egraph-err', 'data-kind': e.kind }, el('b', { text: `${e.kind} · ${e.namespace}` }), el('span', { text: e.message }), e.target ? el('em', { text: e.target }) : null),
          ),
        ]
      : []),
  ];
};
