// A document just big enough for the panel's `el` builder: elements with attributes, text, children and listeners.
// No browser is needed to prove what the panel writes; real layout and clicks are the integration suite's.

class Text {
  constructor(text) {
    this.textContent = text;
  }
}

export class FakeElement {
  constructor(tag) {
    this.tag = tag;
    this.attrs = {};
    this.children = [];
    this.listeners = {};
    this.own = '';
    this.scrollTop = 0;
  }

  set textContent(value) {
    this.own = String(value);
    this.children = [];
  }

  get textContent() {
    return this.own + this.children.map((c) => c.textContent).join('');
  }

  setAttribute(name, value) {
    this.attrs[name] = String(value);
  }

  removeAttribute(name) {
    delete this.attrs[name];
  }

  append(...nodes) {
    this.children.push(...nodes.map((n) => (typeof n === 'string' ? new Text(n) : n)));
  }

  replaceChildren(...nodes) {
    this.own = '';
    this.children = [];
    this.append(...nodes);
  }

  addEventListener(type, fn) {
    (this.listeners[type] ??= []).push(fn);
  }

  /** Every descendant element satisfying `test`, depth first. */
  all(test) {
    return this.children.flatMap((c) => (c instanceof FakeElement ? [...(test(c) ? [c] : []), ...c.all(test)] : []));
  }

  /** The descendants carrying the attribute `name` (= `value` when given). */
  withAttr(name, value) {
    return this.all((e) => name in e.attrs && (value === undefined || e.attrs[name] === value));
  }
}

/** A `document` whose elements are `FakeElement`s, for `vi.stubGlobal('document', fakeDocument())`. */
export const fakeDocument = () => ({ createElement: (tag) => new FakeElement(tag) });
