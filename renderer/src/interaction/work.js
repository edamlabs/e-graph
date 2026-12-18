// Work asked of an `egraph serve` door over a subtree: an annotator run as a job. The viewer sizes the subtree (`/load`),
// submits it async (`/annotate`), follows the job (`/jobs/<id>`), may cancel it, and hands what it left (`/jobs/<id>/result`)
// to `land`, the same path the lazy layers take. Nothing here knows a namespace: the door says which annotators it offers.

const TERMINAL = new Set(['done', 'failed', 'cancelled']);
const NONE = Object.freeze({ annotators: [], jobs: false });
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * `offer()` asks `${door}/annotators` once (a door that cannot answer offers none); `offered()` reads it, null before.
 * `run(ns, id)` runs annotator `ns` over the subtree of graph id `id` and settles when the run ends, whatever its end:
 * `entry(ns, id)` is `{ state: 'running'|'done'|'failed'|'cancelled', progress, nodes, job, message }`, and `on(fn)` calls
 * `fn(ns, id, entry)` at each change. `cancel(ns, id)` asks the door to stop the job. `stop()` ends every polling.
 */
export const createWork = ({ door, fetch = globalThis.fetch, land, wait = sleep, interval = 400 }) => {
  const entries = new Map();
  const listeners = new Set();
  const wanted = new Set();
  let offer = null;
  let offering = null;
  let stopped = false;
  const key = (ns, id) => `${ns}\0${id}`;

  const call = async (method, path, query = {}) => {
    const response = await fetch(`${door}${path}?${new URLSearchParams(query).toString().replaceAll('+', '%20')}`, { method });
    const body = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(body.message ?? `HTTP ${response.status}`);
    return body;
  };
  const patch = (ns, id, fields) => {
    const entry = { ...entries.get(key(ns, id)), ...fields };
    entries.set(key(ns, id), entry);
    listeners.forEach((fn) => fn(ns, id, entry));
    return entry;
  };
  const seen = ({ state, progress, message }) => ({ state: state === 'queued' ? 'running' : state, progress, message: message ?? null });
  const alive = () => {
    if (stopped) throw new Error('stopped');
  };

  /** Poll until the job ends. A `done` is announced only once what it left has landed, so whoever listens finds it drawn. */
  const follow = async (ns, id, job) => {
    for (;;) {
      const status = await call('GET', `/jobs/${job}`);
      alive();
      status.state === 'done' && land(await call('GET', `/jobs/${job}/result`));
      patch(ns, id, seen(status));
      if (TERMINAL.has(status.state)) return;
      await wait(interval);
      alive();
    }
  };

  const start = async (ns, id) => {
    const { nodes } = await call('GET', '/load', { node: id, depth: 'subtree' });
    patch(ns, id, { nodes });
    const { job } = await call('POST', '/annotate', { node: id, depth: 'subtree', ns, async: 'true' });
    patch(ns, id, { job });
    wanted.has(key(ns, id)) && (await call('DELETE', `/jobs/${job}`));
    await follow(ns, id, job);
  };

  return {
    offered: () => offer,
    offer: () =>
      (offering ??= call('GET', '/annotators').then(
        (answer) => (offer = answer),
        () => (offer = NONE),
      )),
    entry: (ns, id) => entries.get(key(ns, id)),
    on: (fn) => listeners.add(fn),
    stop: () => (stopped = true),
    async run(ns, id) {
      if (entries.get(key(ns, id))?.state === 'running') return;
      wanted.delete(key(ns, id));
      patch(ns, id, { state: 'running', progress: 0, nodes: null, job: null, message: null });
      await start(ns, id).catch((error) => !stopped && patch(ns, id, { state: 'failed', message: error.message }));
    },
    async cancel(ns, id) {
      const { job } = entries.get(key(ns, id)) ?? {};
      wanted.add(key(ns, id));
      if (job) await call('DELETE', `/jobs/${job}`).then((status) => patch(ns, id, seen(status)), (error) => patch(ns, id, { message: error.message }));
    },
  };
};
