import { expect, test } from 'vitest';
import { DEFAULT_CONFIG } from '../src/config.js';
import { advance, createMotion } from '../src/interaction/motion.js';

const stub = (matches) => {
  const listeners = new Set();
  return {
    mq: { matches, addEventListener: (_, fn) => listeners.add(fn), removeEventListener: (_, fn) => listeners.delete(fn) },
    flip(next) {
      this.mq.matches = next;
      listeners.forEach((fn) => fn({ matches: next }));
    },
    listeners,
  };
};

test('reads prefers-reduced-motion from matchMedia and follows its changes', () => {
  const s = stub(true);
  const asked = [];
  const motion = createMotion((q) => (asked.push(q), s.mq));
  expect(asked).toEqual(['(prefers-reduced-motion: reduce)']);
  expect(motion.reduced).toBe(true);
  s.flip(false);
  expect(motion.reduced).toBe(false);
  motion.dispose();
  expect(s.listeners.size).toBe(0);
});

test('a missing matchMedia means motion is allowed', () => {
  expect(createMotion(undefined).reduced).toBe(false);
});

const K = DEFAULT_CONFIG;
const run = (reduced, state) => advance({ reduced, dt: 16, idleFor: K.camera.idleMs + 1, config: K, ...state });

test('reduced motion: fully grown at once and never idle-rotating', () => {
  expect(run(true, { grown: 0 })).toEqual({ grown: 1, idle: false, moving: false });
});

test('full motion: growth advances by dt/growMs and idle rotation starts after idleMs', () => {
  const g = run(false, { grown: 0, idleFor: 0 });
  expect(g.grown).toBeCloseTo(16 / K.scene.growMs);
  expect(g).toMatchObject({ idle: false, moving: true });
  expect(run(false, { grown: 1 })).toEqual({ grown: 1, idle: true, moving: true });
  expect(run(false, { grown: 1, idleFor: K.camera.idleMs - 1 }).idle).toBe(false);
});

test('the idle turn ends after its span, and then nothing asks for a frame', () => {
  const end = K.camera.idleMs + K.camera.idleSpanMs;
  expect(run(false, { grown: 1, idleFor: end - 1 }).idle).toBe(true);
  expect(run(false, { grown: 1, idleFor: end + 1 })).toEqual({ grown: 1, idle: false, moving: false });
});
