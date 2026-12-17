// The search box, the label and severity chips, the annotation filter and the list of matches, above the side panel.
// A view only: it reports what the user chose through `onChange` and is told the matches through `show`.
import { el } from './dom.js';

/**
 * `labels` and `severities` are the chips offered (what the projection holds); `annotations` the `{ namespace, key }` pairs
 * it offers to filter by; `theme` colours the severity dots.
 * `onChange({ labels, severities, query, mode, annotation })` fires on every edit; `onPick(container)` when a match is chosen
 * (a click, or Enter for the first). Returns `{ show(matches, names, paths), sync(spec) }`.
 */
export const createFinder = ({ root, labels, severities, annotations = [], theme, t, maxResults, onChange, onPick }) => {
  const input = el('input', { type: 'search', class: 'egraph-q', placeholder: t('searchPlaceholder'), 'aria-label': t('search'), autocomplete: 'off', spellcheck: 'false' });
  const chosen = { labels: new Set(), severities: new Set() };
  let hide = false;
  let current = [];

  const pairKey = ({ namespace, key }) => JSON.stringify([namespace, key]);
  const pairs = el('select', { class: 'egraph-ann-key', 'aria-label': t('filterAnnotation') }, el('option', { value: '', text: t('annotationAny') }), annotations.map((a) => el('option', { value: pairKey(a), text: `${a.namespace} · ${a.key}` })));
  const wanted = el('input', { type: 'search', class: 'egraph-ann-value', placeholder: t('annotationValue'), 'aria-label': t('annotationValue'), autocomplete: 'off', spellcheck: 'false' });
  const annotation = () => {
    const [namespace, key] = pairs.value ? JSON.parse(pairs.value) : [];
    return key === undefined ? null : { namespace, key, value: wanted.value };
  };
  const emit = () => onChange({ labels: [...chosen.labels], severities: [...chosen.severities], query: input.value, mode: hide ? 'hide' : 'dim', annotation: annotation() });
  const press = (button, on) => button.setAttribute('aria-pressed', String(on));
  const chip = (group, value, color) => {
    const b = el('button', { type: 'button', class: 'egraph-chip', 'aria-pressed': 'false', 'data-value': value }, color ? el('i', { style: `background:${color}` }) : null, value);
    b.addEventListener('click', () => {
      chosen[group].has(value) ? chosen[group].delete(value) : chosen[group].add(value);
      press(b, chosen[group].has(value));
      emit();
    });
    return b;
  };
  const group = (title, name, values, color) => el('div', { class: 'egraph-chips', role: 'group', 'aria-label': title }, values.length ? el('small', { text: title }) : null, values.map((v) => chip(name, v, color?.(v))));
  const hideButton = el('button', { type: 'button', class: 'egraph-chip', 'aria-pressed': 'false', text: t('hideMode') });
  hideButton.addEventListener('click', () => {
    hide = !hide;
    press(hideButton, hide);
    emit();
  });
  const hits = el('div', { class: 'egraph-hits', 'aria-live': 'polite' });

  input.addEventListener('input', emit);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && current.length) onPick(current[0]);
    if (e.key === 'Escape' && input.value) {
      input.value = '';
      emit();
      e.stopPropagation();
    }
  });

  const labelsGroup = group(t('filterLabels'), 'labels', labels);
  const severitiesGroup = group(t('filterSeverities'), 'severities', severities, (s) => theme.severities[s]);
  [pairs, wanted].forEach((control) => ['input', 'change'].forEach((type) => control.addEventListener(type, emit)));
  root.replaceChildren(input, labelsGroup, severitiesGroup, annotations.length ? el('div', { class: 'egraph-ann-row' }, pairs, wanted) : null, el('div', { class: 'egraph-chips' }, hideButton), hits);

  return {
    /** The match list: `matches` are container indices (null clears it), `names` and `paths` their short names and full paths. */
    show(matches, names, paths) {
      current = matches ?? [];
      const rows = current.slice(0, maxResults).map((c) => {
        const b = el('button', { type: 'button', class: 'egraph-rel' }, el('i', { style: `background:${theme.palette.element}` }), el('span', { text: names[c] }), el('em', { text: paths[c] }));
        b.addEventListener('click', () => onPick(c));
        return b;
      });
      hits.replaceChildren(
        ...(matches === null ? [] : [el('p', { class: 'egraph-note', text: current.length ? t('hits', { n: current.length }) : t('noHits') }), ...rows]),
        ...(current.length > maxResults ? [el('p', { class: 'egraph-note', text: t('moreHits', { n: current.length - maxResults }) })] : []),
      );
    },
    /** Make the controls show `spec` (a `setFilter` call from outside). */
    sync(spec) {
      chosen.labels = new Set(spec.labels);
      chosen.severities = new Set(spec.severities);
      hide = spec.mode === 'hide';
      input.value = spec.query ?? '';
      pairs.value = spec.annotation ? pairKey(spec.annotation) : '';
      wanted.value = spec.annotation?.value ?? '';
      press(hideButton, hide);
      root.querySelectorAll('[data-value]').forEach((b) => {
        const g = b.parentElement === severitiesGroup ? chosen.severities : chosen.labels;
        press(b, g.has(b.dataset.value));
      });
    },
  };
};
