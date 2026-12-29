"use strict";

const VERTEX = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2DArray;
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec3 colour;
layout(location=3) in uvec4 joints;
layout(location=4) in vec4 skinWeights;

uniform mat4 jointMatrix[47];
uniform mat4 camera;
uniform vec3 pigments[3]; // skin, blush and fingertips in sRGB bytes
uniform float morphWeights[7];
uniform int morphCount;
uniform sampler2DArray morphs;
out vec3 worldNormal;
out vec3 vertexColour;

// JOINTS_0 in the pinned GLB lists four toes, four palm digits and four
// hand digits per side. The joint names and ordering are checked in test-rig.
bool finger(uint j) {
  return (j >= 27u && j <= 34u) || (j >= 39u && j <= 46u);
}

vec3 linearRGB(vec3 bytes) {
  vec3 c = clamp(round(bytes) / 255.0, 0.0, 1.0);
  return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
}

vec3 paintedColour() {
  vec3 base = pigments[0];
  vec3 tint = base - vec3(201.0, 135.0, 230.0);
  vec3 s = round(255.0 * (1.055 * pow(colour, vec3(1.0/2.4)) - 0.055));
  if (finger(joints.x) || finger(joints.y)) {
    // Undo the three linear pigment contributions in study/body.rs.
    // Only the apricot grip was multiplied by the ridge brightness.
    const mat3 inks = mat3(0.275, 0.103, 0.514, 0.675, 0.171, 0.351, 1.0, 0.48, 0.302);
    vec3 weights = inverse(inks) * colour;
    float amount = clamp(1.0 - weights.x, 0.0, 1.0);
    float shade = 1.0 - 0.45 * (1.0 - dot(weights, vec3(1.0)));
    if (amount > 0.00001) {
      // Fade from the already tinted knuckle. The export's unmodified
      // berry gradient would leave a lilac band below the new fingertip.
      vec3 knuckle = vec3(143.0, 90.0, 190.0) + (190.0 / 230.0) * tint;
      return linearRGB(mix(clamp(knuckle, 0.0, 255.0), pigments[2] * shade, amount));
    }
  }
  if (morphCount > 0) {
    // Only the two cheek patches use this precise lilac-to-pink ramp.
    // Sampling the unmorphed pigment makes it follow every expression.
    const vec3 lilac = vec3(0.585, 0.241, 0.794);
    const vec3 ramp = 0.65 * (vec3(0.963, 0.276, 0.447) - lilac);
    float blush = (colour.r - lilac.r) / ramp.r;
    if (blush > 0.0 && blush <= 1.00001 && distance(colour, lilac + ramp * blush) < 0.000001)
      return linearRGB(mix(base, pigments[1], min(blush, 1.0)));
  }
  float w = min(min((s.b-s.g)/95.0, s.b/230.0), min((s.b-s.r+16.0)/32.0, (s.b-112.0)/20.0));
  if (w <= 0.0 || all(equal(tint, vec3(0.0)))) return colour;
  return linearRGB(s + min(w, 1.0) * tint);
}

void main() {
  vec3 p = position;
  vec3 n = normal;
  ivec2 texel = ivec2(gl_VertexID % 256, gl_VertexID / 256);
  for (int i = 0; i < morphCount; ++i) {
    float w = morphWeights[i];
    if (w != 0.0) {
      p += w * texelFetch(morphs, ivec3(texel, 2 * i), 0).xyz;
      n += w * texelFetch(morphs, ivec3(texel, 2 * i + 1), 0).xyz;
    }
  }
  mat4 skin = skinWeights.x * jointMatrix[joints.x] + skinWeights.y * jointMatrix[joints.y]
            + skinWeights.z * jointMatrix[joints.z] + skinWeights.w * jointMatrix[joints.w];
  worldNormal = mat3(skin) * n;
  vertexColour = paintedColour();
  gl_Position = camera * skin * vec4(p, 1.0);
}
`;

const FRAGMENT = `#version 300 es
precision highp float;
in vec3 worldNormal;
in vec3 vertexColour;
out vec4 pixel;

void main() {
  vec3 n = normalize(worldNormal);
  vec3 key = normalize(vec3(-0.42, 0.65, 0.75));
  vec3 fill = normalize(vec3(0.74, 0.1, 0.62));
  float light = 0.48 + 0.52 * max(0.0, dot(n, key))
                     + 0.17 * max(0.0, dot(n, fill));
  vec3 linearColour = clamp(light * vertexColour, 0.0, 1.0);
  vec3 encoded = mix(12.92 * linearColour, 1.055 * pow(linearColour, vec3(1.0 / 2.4)) - 0.055,
                     step(vec3(0.0031308), linearColour));
  pixel = vec4(encoded, 1.0);
}
`;

function buildProgram(gl) {
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  return program;
}

function upload(gl, primitive, read) {
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  const fields = [["POSITION", 3], ["NORMAL", 3], ["COLOR_0", 3], ["JOINTS_0", 4], ["WEIGHTS_0", 4]];
  fields.forEach(([name, size], i) => {
    const data = read(primitive.attributes[name]);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(i);
    if (data instanceof Uint16Array) gl.vertexAttribIPointer(i, size, gl.UNSIGNED_SHORT, 0, 0);
    else gl.vertexAttribPointer(i, size, gl.FLOAT, false, 0, 0);
  });
  const indices = read(primitive.indices);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
  return {vao, count: indices.length,
          type: indices instanceof Uint32Array ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT,
          morphCount: primitive.targets?.length ?? 0};
}

function morphTexture(gl, targets, read) {
  gl.bindTexture(gl.TEXTURE_2D_ARRAY, gl.createTexture());
  const width = 256, height = Math.ceil(read(targets[0].POSITION).length / (width * 3));
  const layer = new Float32Array(width * height * 3);
  gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 1, gl.RGB32F, width, height, 2 * targets.length);
  gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  targets.forEach((target, i) => {
    for (const [j, name] of ["POSITION", "NORMAL"].entries()) {
      layer.set(read(target[name]));
      gl.texSubImage3D(gl.TEXTURE_2D_ARRAY, 0, 0, 0, 2 * i + j,
                       width, height, 1, gl.RGB, gl.FLOAT, layer);
    }
  });
}

function cameraMatrix(width, height, fullBody, angle) {
  // Both constraints are required so the antennae and the sides of the
  // head stay in view when the canvas changes aspect ratio.
  const centre = fullBody ? 0.71 : 1.06, depth = 0.12;
  const span = fullBody ? [1.15, 1.64] : [1.05, 0.90];
  const scale = Math.min(width / span[0], height / span[1]);
  const sx = 2 * scale / width, sy = 2 * scale / height;
  const c = Math.cos(angle), s = Math.sin(angle);
  return new Float32Array([
    sx * c, 0, -s/4, 0,
    0, sy, 0, 0,
    -sx * s, 0, -c/4, 0,
    sx * s * depth, -sy * centre, c * depth/4, 1,
  ]);
}

function renderer(canvas, asset) {
  const gl = canvas.getContext("webgl2", {alpha: true, antialias: true});
  if (!gl) throw new Error("WebGL 2 is unavailable. Open the file in a browser with WebGL enabled.");
  const program = buildProgram(gl);
  const uniform = name => gl.getUniformLocation(program, name);
  const camera = uniform("camera"), joints = uniform("jointMatrix[0]"), pigments = uniform("pigments[0]");
  const weights = uniform("morphWeights[0]"), morphCount = uniform("morphCount");
  const primitives = asset.doc.meshes.flatMap(mesh => mesh.primitives);
  const meshes = primitives.map(p => upload(gl, p, asset.read));
  morphTexture(gl, primitives.find(p => p.targets).targets, asset.read);
  gl.enable(gl.DEPTH_TEST);
  gl.clearColor(0, 0, 0, 0);
  if (gl.getError() !== gl.NO_ERROR) throw new Error("The browser could not upload the exported mesh");

  return function render(pose, fullBody, angle, palette) {
    gl.uniform3fv(pigments, palette);
    const dpr = Math.min(devicePixelRatio || 1, 2);
    const width = Math.max(1, Math.round(canvas.clientWidth * dpr));
    const height = Math.max(1, Math.round(canvas.clientHeight * dpr));
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
      gl.viewport(0, 0, width, height);
    }
    gl.uniformMatrix4fv(camera, false, cameraMatrix(width, height, fullBody, angle));
    gl.uniformMatrix4fv(joints, false, pose.palette);
    gl.uniform1fv(weights, pose.weights);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    for (const mesh of meshes) {
      gl.uniform1i(morphCount, mesh.morphCount);
      gl.bindVertexArray(mesh.vao);
      gl.drawElements(gl.TRIANGLES, mesh.count, mesh.type, 0);
    }
  };
}
