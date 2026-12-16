// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// GLSL of the particle cloud and of the selection ring.
// `color` is three.js' own vertex-colour attribute (declared by ShaderMaterial when vertexColors is on).

export const CLOUD_VERTEX = `
attribute float aSize; attribute float aAlpha; attribute float aDelay; attribute float aMark; attribute float aLit;
uniform float uGrow; uniform float uScale; uniform float uDim; uniform float uFilterDim;
varying vec3 vColor; varying float vAlpha;
void main() {
  float g = clamp((uGrow - aDelay) / 0.15, 0.0, 1.0);
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  gl_Position = projectionMatrix * mv;
  gl_PointSize = aSize * uScale * g / -mv.z;
  vColor = color;
  vAlpha = aAlpha * g * mix(1.0, mix(0.07, 1.25, aMark), uDim) * mix(uFilterDim, 1.0, aLit);
}`;

export const CLOUD_FRAGMENT = `
varying vec3 vColor; varying float vAlpha;
void main() {
  float d = length(gl_PointCoord - 0.5);
  float a = smoothstep(0.5, 0.05, d);
  gl_FragColor = vec4(vColor * (0.85 + 0.6 * smoothstep(0.25, 0.0, d)), a * vAlpha);
}`;

export const RING_VERTEX =
  'uniform float uScale; void main(){ vec4 mv = modelViewMatrix * vec4(position,1.0); gl_Position = projectionMatrix * mv; gl_PointSize = 6.0 * uScale / -mv.z; }';

export const RING_FRAGMENT =
  'void main(){ float d = length(gl_PointCoord - 0.5); float a = smoothstep(0.03, 0.0, abs(d - 0.42)); gl_FragColor = vec4(1.0, 0.92, 0.95, a); }';
