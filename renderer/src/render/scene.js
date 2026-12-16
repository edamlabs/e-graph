// Derived from Archify atlas3d.js (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// The WebGL scene: one additive particle cloud, faint threads, selection lines, a ring and the specimen-case frame.
// Colours are built in the linear working space and the output space is linear, so every colour on screen equals
// Archify's three.js r128 value (hex / 255, no colour management); nothing global is touched.
import * as THREE from 'three';
import { CLOUD_FRAGMENT, CLOUD_VERTEX, RING_FRAGMENT, RING_VERTEX } from './shaders.js';

const lin = (hex) => new THREE.Color().setHex(Number.parseInt(hex.slice(1), 16), THREE.LinearSRGBColorSpace);

const lineMaterial = (color, opacity, additive = true) =>
  new THREE.LineBasicMaterial({ color, transparent: true, opacity, ...(additive ? { blending: THREE.AdditiveBlending, depthWrite: false } : {}) });

const lines = (verts, material) => {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(verts, 3));
  return new THREE.LineSegments(geometry, material);
};

/** Replace a LineSegments' vertices (an empty array hides it). */
const setVerts = (segments, verts) => {
  segments.geometry.dispose();
  segments.geometry = new THREE.BufferGeometry();
  segments.geometry.setAttribute('position', new THREE.BufferAttribute(verts, 3));
  segments.visible = verts.length > 0;
};

/** Everything WebGL, built once per projection; `dispose()` frees it. */
export const createScene = ({ stage, built, threadVerts, theme, config, reduced, ariaLabel }) => {
  const S = config.scene;
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false, preserveDrawingBuffer: true });
  renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, S.pixelRatioCap));
  renderer.setClearColor(lin(theme.background), 1);
  renderer.domElement.setAttribute('role', 'img');
  renderer.domElement.setAttribute('aria-label', ariaLabel);
  stage.prepend(renderer.domElement);
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(config.camera.fov, 1, config.camera.near, config.camera.far);
  const uniforms = { uGrow: { value: reduced ? 1 : 0 }, uScale: { value: 1 }, uDim: { value: 0 }, uFilterDim: { value: S.filterDim } };

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(built.position, 3));
  geometry.setAttribute('color', new THREE.BufferAttribute(built.color, 3));
  geometry.setAttribute('aSize', new THREE.BufferAttribute(built.size, 1));
  geometry.setAttribute('aAlpha', new THREE.BufferAttribute(built.alpha, 1));
  geometry.setAttribute('aDelay', new THREE.BufferAttribute(built.delay, 1));
  const mark = new Float32Array(built.count).fill(1);
  const markAttr = new THREE.BufferAttribute(mark, 1);
  geometry.setAttribute('aMark', markAttr);
  // Filter lit-ness per particle (1 = lit): a separate attribute, so a filter never disturbs the selection marks or rebuilds the cloud.
  const lit = new Float32Array(built.count).fill(1);
  const litAttr = new THREE.BufferAttribute(lit, 1);
  geometry.setAttribute('aLit', litAttr);
  const cloudMaterial = new THREE.ShaderMaterial({
    uniforms, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending, vertexColors: true,
    vertexShader: CLOUD_VERTEX, fragmentShader: CLOUD_FRAGMENT,
  });
  scene.add(new THREE.Points(geometry, cloudMaterial));

  const threadMaterial = lineMaterial(lin(theme.palette.thread), S.threadOpacity[0]);
  scene.add(lines(threadVerts, threadMaterial));
  const selection = lines(new Float32Array(0), lineMaterial(lin(theme.palette.selection), S.selectionOpacity));
  selection.visible = false;
  scene.add(selection);

  const ringGeometry = new THREE.BufferGeometry();
  ringGeometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(3), 3));
  const ringMaterial = new THREE.ShaderMaterial({ transparent: true, depthTest: false, uniforms: { uScale: uniforms.uScale }, vertexShader: RING_VERTEX, fragmentShader: RING_FRAGMENT });
  const ring = new THREE.Points(ringGeometry, ringMaterial);
  ring.visible = false;
  scene.add(ring);

  // The frame: a box around the drawing and its central axis, like a specimen case.
  const bounds = new THREE.Box3().setFromBufferAttribute(geometry.getAttribute('position'));
  bounds.expandByScalar(S.boxMargin);
  bounds.min.y = -0.02;
  const boxSize = bounds.getSize(new THREE.Vector3());
  const boxCenter = bounds.getCenter(new THREE.Vector3());
  const half = Math.max(boxSize.x, boxSize.z) / 2;
  const frame = new THREE.LineSegments(new THREE.EdgesGeometry(new THREE.BoxGeometry(half * 2, boxSize.y, half * 2)), lineMaterial(0xffffff, 0.42, false));
  frame.position.set(0, boxCenter.y, 0);
  scene.add(frame);
  scene.add(lines(Float32Array.of(0, bounds.min.y, 0, 0, bounds.max.y, 0), lineMaterial(0xffffff, 0.1, false)));
  const ticks = lines(new Float32Array(0), lineMaterial(0xffffff, 0.7, false));
  scene.add(ticks);

  const point = new THREE.Vector3();
  let width = 1;
  let height = 1;

  return {
    canvas: renderer.domElement,
    camera,
    uniforms,
    half,
    boxSize: { x: boxSize.x, y: boxSize.y, z: boxSize.z },
    boxCenter: { x: boxCenter.x, y: boxCenter.y, z: boxCenter.z },
    get size() {
      return [width, height];
    },
    pixelRatio: () => renderer.getPixelRatio(),
    /** Resize the canvas to the stage; the point scale follows the height so the picture keeps its density. */
    resize(w, h) {
      [width, height] = [w, h];
      renderer.setSize(w, h, false);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      uniforms.uScale.value = (h * renderer.getPixelRatio()) / S.scaleDivisor;
    },
    /** Screen position [x, y, depth] of a world point, in stage pixels (depth >= 1 is behind the camera). */
    project: ({ x, y, z }) => {
      point.set(x, y, z).project(camera);
      return [((point.x + 1) / 2) * width, ((1 - point.y) / 2) * height, point.z];
    },
    /** Marks, selection lines and ring for a selection; `keep` null clears the dimming. */
    select({ keep, lines: verts, ring: at }) {
      uniforms.uDim.value = keep ? 1 : 0;
      if (keep) mark.set(keep);
      else mark.fill(1);
      markAttr.needsUpdate = true;
      setVerts(selection, verts);
      threadMaterial.opacity = keep ? S.threadOpacity[1] : S.threadOpacity[0];
      ring.visible = Boolean(at);
      if (at) {
        ringGeometry.getAttribute('position').setXYZ(0, at.x, at.y, at.z);
        ringGeometry.getAttribute('position').needsUpdate = true;
      }
    },
    /** Light only the particles whose mask entry is 1 (the rest dim, or vanish with `hide`); a null mask lights everything. */
    filter(mask, hide = false) {
      if (mask) lit.set(mask);
      else lit.fill(1);
      litAttr.needsUpdate = true;
      uniforms.uFilterDim.value = hide ? 0 : S.filterDim;
    },
    setTicks: (verts) => setVerts(ticks, verts),
    render: () => renderer.render(scene, camera),
    dispose() {
      scene.traverse((o) => {
        o.geometry?.dispose();
        o.material?.dispose();
      });
      renderer.dispose();
      renderer.domElement.remove();
    },
  };
};
