"use strict";

const COMPONENT = {5126: Float32Array, 5123: Uint16Array, 5125: Uint32Array};
const WIDTH = {SCALAR: 1, VEC3: 3, VEC4: 4, MAT4: 16};

function readGLB(buffer) {
  const view = new DataView(buffer);
  if (view.getUint32(0, true) !== 0x46546c67 || view.getUint32(4, true) !== 2 ||
      view.getUint32(8, true) !== buffer.byteLength || view.getUint32(16, true) !== 0x4e4f534a) {
    throw new Error("Invalid GLB header");
  }
  const jsonLength = view.getUint32(12, true);
  const binaryOffset = 28 + jsonLength;
  if (view.getUint32(binaryOffset - 4, true) !== 0x004e4942) throw new Error("Missing GLB binary chunk");
  const doc = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 20, jsonLength)));
  function read(id) {
    const a = doc.accessors[id], b = doc.bufferViews[a.bufferView];
    if (b.buffer !== 0 || b.byteStride || a.sparse || a.normalized) {
      throw new Error("Expected tightly packed, non-normalized demo accessors");
    }
    return new COMPONENT[a.componentType](buffer, binaryOffset + (b.byteOffset ?? 0) +
      (a.byteOffset ?? 0), a.count * WIDTH[a.type]);
  }
  return {doc, read};
}

function multiply(out, a, b) {
  for (let col = 0; col < 4; col++) {
    for (let row = 0; row < 4; row++) {
      const i = col * 4;
      out[i + row] = a[row] * b[i] + a[4 + row] * b[i + 1] +
                     a[8 + row] * b[i + 2] + a[12 + row] * b[i + 3];
    }
  }
}

function transform(out, [x, y, z, w], [tx, ty, tz]) {
  out.set([
    1-2*(y*y+z*z), 2*(x*y+z*w), 2*(x*z-y*w), 0,
    2*(x*y-z*w), 1-2*(x*x+z*z), 2*(y*z+x*w), 0,
    2*(x*z+y*w), 2*(y*z-x*w), 1-2*(x*x+y*y), 0,
    tx, ty, tz, 1,
  ]);
}

function interval(times, time) {
  let lower = 0, upper = times.length - 1;
  while (upper - lower > 1) {
    const middle = (upper + lower) >>> 1;
    if (times[middle] <= time) lower = middle;
    else upper = middle;
  }
  const factor = Math.min(1, Math.max(0, (time - times[lower]) / (times[upper] - times[lower])));
  return [lower, upper, factor];
}

function interpolate(out, data, [lower, upper, t], rotation) {
  const n = out.length, a = lower * n, b = upper * n;
  let left = 1 - t, right = t;
  if (rotation) {
    let dot = 0;
    for (let i = 0; i < n; i++) dot += data[a + i] * data[b + i];
    const sign = dot < 0 ? -1 : 1;
    if (Math.abs(dot) < 0.9995) {
      const theta = Math.acos(Math.abs(dot)), invSin = 1 / Math.sin(theta);
      left = Math.sin(left * theta) * invSin;
      right = Math.sin(right * theta) * invSin;
    }
    right *= sign;
  }
  for (let i = 0; i < n; i++) out[i] = data[a + i] * left + data[b + i] * right;
  if (rotation) {
    const length = Math.hypot(...out);
    for (let i = 0; i < n; i++) out[i] /= length;
  }
}

function rig({doc, read}) {
  const animation = doc.animations.find(a => a.name === "Performance");
  const skin = doc.skins[0], nodes = doc.nodes;
  const keys = read(animation.samplers[0].input);
  const parents = new Int16Array(nodes.length).fill(-1);
  nodes.forEach((node, i) => node.children?.forEach(child => { parents[child] = i; }));
  const transforms = nodes.map(node => ({
    rotation: new Float32Array(node.rotation ?? [0, 0, 0, 1]),
    translation: new Float32Array(node.translation ?? [0, 0, 0]),
  }));
  const channels = animation.channels.map(({target, sampler}) => {
    const s = animation.samplers[sampler];
    if (s.interpolation !== "LINEAR" || s.input !== animation.samplers[0].input) {
      throw new Error("Unexpected interpolation in Performance");
    }
    return {target, data: read(s.output)};
  });
  const weights = new Float32Array(7);
  const local = new Float32Array(16);
  const world = nodes.map(() => new Float32Array(16));
  const inverseBind = read(skin.inverseBindMatrices);
  const palette = new Float32Array(skin.joints.length * 16);
  const binds = skin.joints.map((_, i) => inverseBind.subarray(16 * i, 16 * (i + 1)));
  const matrices = skin.joints.map((_, i) => palette.subarray(16 * i, 16 * (i + 1)));

  function sample(time) {
    const range = interval(keys, time);
    for (const {target: {node, path}, data} of channels) {
      const out = path === "weights" ? weights : transforms[node][path];
      interpolate(out, data, range, path === "rotation");
    }
    // This exporter writes joints in parent-first order.
    nodes.forEach((_, i) => {
      transform(local, transforms[i].rotation, transforms[i].translation);
      const parent = parents[i];
      if (parent === -1) world[i].set(local);
      else {
        if (parent >= i) throw new Error("Expected parent-first joint order");
        multiply(world[i], world[parent], local);
      }
    });
    skin.joints.forEach((joint, i) => multiply(matrices[i], world[joint], binds[i]));
    return {weights, world, palette};
  }
  return {sample, duration: keys[keys.length - 1], keys};
}

if (typeof module !== "undefined") module.exports = {readGLB, rig, interval, interpolate};
