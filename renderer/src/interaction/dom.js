/**
 * Element builder: `el('p', { class: 'x', text: 'hi', 'data-k': 1 }, child, ...)`. Text always goes through textContent,
 * so projection strings (names, paths, messages) can never inject markup.
 */
export const el = (tag, attrs = {}, ...children) => {
  const node = document.createElement(tag);
  Object.entries(attrs).forEach(([k, v]) => (k === 'text' ? (node.textContent = v) : node.setAttribute(k, v)));
  node.append(...children.flat().filter((c) => c !== null && c !== undefined && c !== false));
  return node;
};

export const fmt = (n) => Number(n).toLocaleString('en-US');
