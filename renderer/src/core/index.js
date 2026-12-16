// Loader of the egraph core compiled to WebAssembly (`make wasm` writes ./pkg).
import init, { initSync, project, validate } from './pkg/egraph_wasm.js';

/** Wasm throws the bare `code: message` string; surface it as an Error. */
const guard = (fn) => (...docs) => {
  try {
    return fn(...docs);
  } catch (e) {
    throw new Error(String(e));
  }
};

/**
 * Load the core once.
 * @param {{ bytes?: BufferSource }} [source] wasm bytes (tests, workers); default: fetched next to the glue.
 * @returns {Promise<{ project(graph: object, view: object, cut?: object): object, validate(graph: object, view: object): void }>}
 */
export async function loadCore({ bytes } = {}) {
  await (bytes ? initSync({ module: bytes }) : init());
  const run = guard(project);
  const check = guard(validate);
  return {
    project: (graph, view, cut = {}) =>
      JSON.parse(run(JSON.stringify(graph), JSON.stringify(view), JSON.stringify(cut))),
    validate: (graph, view) => check(JSON.stringify(graph), JSON.stringify(view)),
  };
}
