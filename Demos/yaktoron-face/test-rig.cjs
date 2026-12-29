"use strict";
const assert = require("node:assert/strict");
const {createHash} = require("node:crypto");
const {gunzipSync} = require("node:zlib");
const {readGLB, rig, interval} = require("./rig.js");
require("./face-data.js");

const bytes = gunzipSync(Buffer.from(globalThis.YAKTORON_GZIP, "base64"));
assert.equal(bytes.length, 11120492);
assert.equal(createHash("sha256").update(bytes).digest("hex"),
             "0036ec8948a226074454f93bd87a7c5f43b1af8b158a2673049d365a71f10c29");
const asset = readGLB(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));
const performance = asset.doc.animations.find(a => a.name === "Performance");
const motion = rig(asset);
assert.equal(motion.duration, 8);
assert.equal(performance.channels.length, 95);
assert.equal(asset.doc.skins[0].joints.length, 47);
// The shader uses the hand and palm joints while leaving the toes alone.
const bones = asset.doc.skins[0].joints.map(j => asset.doc.nodes[j].name);
for (const [start, side] of [[23, "L"], [35, "R"]]) {
  assert.deepEqual(bones.slice(start, start + 12),
    ["Inner toe", "Toe", "Outer toe", "Hallux", "Inner pad", "Pad", "Outer pad", "Hook",
     "Index", "Middle", "Little", "Thumb"].map(name => name + "." + side));
}
assert.deepEqual(asset.doc.meshes.map(m => m.primitives[0].targets?.length ?? 0), [0, 7]);
assert.equal(asset.doc.meshes.reduce((total, mesh) =>
  total + asset.doc.accessors[mesh.primitives[0].indices].count / 3, 0), 153904);
const channel = performance.channels.find(c => c.target.path === "weights");
const source = asset.read(performance.samplers[channel.sampler].output);
const pose = time => {
  const {weights, world} = motion.sample(time);
  return {weights: [...weights], antennae: [[...world[3]], [...world[4]]]};
};
for (const time of [0, 0.9, 1.7, 2.63, 4.54, 6.4, 8]) {
  const [lo, hi, blend] = interval(motion.keys, time);
  pose(time).weights.forEach((value, i) => {
    assert(Math.abs(value - (source[lo*7+i] * (1-blend) + source[hi*7+i] * blend)) < 1e-7);
  });
}
const before = pose(0.9), after = pose(1.7);
assert.notDeepEqual(before.weights, after.weights);
assert(before.antennae.every((antenna, i) => antenna.some((v, j) => Math.abs(v - after.antennae[i][j]) > 0.001)));
const blink = pose(2.63), wink = pose(6.4);
assert.notDeepEqual(blink.weights, wink.weights);
console.log("Exact GLB, 153904 triangles, 47 joints, 7 targets, interpolated landmark weights and moving antennae verified.");
