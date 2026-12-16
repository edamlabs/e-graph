// Reduced motion: one place that knows whether the user asked for none, and what each frame may move.

const QUERY = '(prefers-reduced-motion: reduce)';

/** `reduced` follows `matchMedia`'s preference live; a missing `matchMedia` means motion is allowed. `dispose()` unsubscribes. */
export const createMotion = (matchMedia) => {
  const mq = matchMedia?.(QUERY) ?? null;
  const state = { reduced: Boolean(mq?.matches) };
  const onChange = (e) => (state.reduced = Boolean(e.matches));
  mq?.addEventListener?.('change', onChange);
  return {
    get reduced() {
      return state.reduced;
    },
    dispose: () => mq?.removeEventListener?.('change', onChange),
  };
};

/**
 * What a frame may animate. Returns `{ grown, idle, moving }`: the growth progress after `dt` ms, whether the camera turns
 * on its own (idle for `idleFor` ms, for at most `idleSpanMs`), and whether either asks for a redraw. Reduced motion:
 * grown at once, never idle. Past the span the model rests and no frame is drawn until something changes.
 */
export const advance = ({ reduced, grown, dt, idleFor, config }) =>
  reduced
    ? { grown: 1, idle: false, moving: false }
    : (() => {
        const next = Math.min(1, grown + dt / config.scene.growMs);
        const idle = idleFor > config.camera.idleMs && idleFor < config.camera.idleMs + config.camera.idleSpanMs;
        return { grown: next, idle, moving: grown < 1 || idle };
      })();
