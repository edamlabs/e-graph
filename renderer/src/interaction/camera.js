// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// The orbit camera: spherical coordinates around a target, clamped between a near and a far limit.

/** Orbit state over a three.js camera; `home` is the framing of the whole drawing. */
export const createOrbit = (scene, config) => {
  const K = config.camera;
  const { boxSize, boxCenter, half, camera } = scene;
  const orbit = { theta: K.theta, phi: K.phi, dist: Math.hypot(boxSize.y, half * 2 * Math.SQRT2) * K.distFactor, target: { x: 0, y: boxCenter.y * K.targetShare, z: 0 } };
  const home = { theta: orbit.theta, phi: orbit.phi, dist: orbit.dist, target: { ...orbit.target } };
  const apply = () => {
    orbit.phi = Math.min(K.phiMax, Math.max(K.phiMin, orbit.phi));
    orbit.dist = Math.min(home.dist * K.distMax, Math.max(home.dist * K.distMin, orbit.dist));
    const { theta, phi, dist, target } = orbit;
    camera.position.set(target.x + dist * Math.sin(phi) * Math.cos(theta), target.y + dist * Math.cos(phi), target.z + dist * Math.sin(phi) * Math.sin(theta));
    camera.lookAt(target.x, target.y, target.z);
  };
  apply();
  return {
    /** Turn by a pointer delta in pixels. */
    rotate(dx, dy) {
      orbit.theta += dx * 0.006;
      orbit.phi -= dy * 0.005;
      apply();
    },
    /** Slow turn while idle; `dt` in milliseconds. */
    idle(dt) {
      orbit.theta += (K.idleSpeed * dt) / 16;
      apply();
    },
    zoom(factor) {
      orbit.dist *= factor;
      apply();
    },
    reset() {
      Object.assign(orbit, { theta: home.theta, phi: home.phi, dist: home.dist, target: { ...home.target } });
      apply();
    },
    /** Where the camera is, and where home is: plain numbers. */
    state: () => ({ theta: orbit.theta, phi: orbit.phi, dist: orbit.dist, home: { theta: home.theta, phi: home.phi, dist: home.dist } }),
  };
};
