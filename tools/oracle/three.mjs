// The slice of three.js r128 that Archify's layout and particle block touches: Vector3, Color, CubicBezierCurve3.
// Formulas follow three.js r128 (MIT, Copyright © 2010-2021 three.js authors): Vector3 arithmetic, Color from a
// '#rrggbb' style without colour management, cubic Bézier as the sum of its four Bernstein terms in r128's order.

class Vector3 {
  constructor(x = 0, y = 0, z = 0) {
    this.x = x;
    this.y = y;
    this.z = z;
  }

  clone() {
    return new Vector3(this.x, this.y, this.z);
  }

  add(v) {
    this.x += v.x;
    this.y += v.y;
    this.z += v.z;
    return this;
  }

  multiplyScalar(s) {
    this.x *= s;
    this.y *= s;
    this.z *= s;
    return this;
  }
}

class Color {
  constructor(style) {
    const hex = Number.parseInt(/^#([0-9a-f]{6})$/i.exec(style)[1], 16);
    this.r = ((hex >> 16) & 255) / 255;
    this.g = ((hex >> 8) & 255) / 255;
    this.b = (hex & 255) / 255;
  }
}

const bezier = (t, p0, p1, p2, p3) => {
  const k = 1 - t;
  return k * k * k * p0 + 3 * k * k * t * p1 + 3 * k * t * t * p2 + t * t * t * p3;
};

class CubicBezierCurve3 {
  constructor(v0, v1, v2, v3) {
    this.v0 = v0;
    this.v1 = v1;
    this.v2 = v2;
    this.v3 = v3;
  }

  getPoint(t) {
    const { v0, v1, v2, v3 } = this;
    return new Vector3(bezier(t, v0.x, v1.x, v2.x, v3.x), bezier(t, v0.y, v1.y, v2.y, v3.y), bezier(t, v0.z, v1.z, v2.z, v3.z));
  }
}

export const THREE = Object.freeze({ Vector3, Color, CubicBezierCurve3 });
