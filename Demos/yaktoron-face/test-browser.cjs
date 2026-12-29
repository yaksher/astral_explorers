"use strict";

const { spawn } = require('node:child_process');
const { mkdirSync, mkdtempSync, rmSync, writeFileSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { resolve, join } = require('node:path');
const { pathToFileURL } = require('node:url');
const assert = require('node:assert/strict');

const output = process.argv[2];
if (output) mkdirSync(output, {recursive: true});
const profile = mkdtempSync(join(tmpdir(), 'yaktoron-review-chrome-'));
const chrome = spawn(process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', [
  '--headless', '--disable-background-networking', '--disable-component-update',
  '--disable-sync', '--disk-cache-size=1', '--no-first-run', '--remote-debugging-pipe', '--user-data-dir=' + profile,
  'about:blank'
], {stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe']});
let seq = 0, incoming = '';
const requests = new Map();
const urls = [];
chrome.stdio[4].setEncoding('utf8').on('data', chunk => {
  incoming += chunk;
  const messages = incoming.split('\0');
  incoming = messages.pop();
  for (const msg of messages) {
    const { id, error, result, method, params } = JSON.parse(msg);
    if (method === "Network.requestWillBeSent") urls.push(params.request.url);
    if (requests.has(id)) {
      const [res, rej] = requests.get(id);
      requests.delete(id);
      if (error) rej(error); else res(result);
    }
  }
});
const exited = new Promise(resolveExit => {
  function failPending(error) {
    for (const [, reject] of requests.values()) reject(error);
    requests.clear();
    resolveExit();
  }
  chrome.once('error', failPending);
  chrome.once('exit', code => failPending(new Error('Chrome exited with status ' + code)));
});

function send(method, params, sessionId) {
  const id = ++seq;
  chrome.stdio[3].write(JSON.stringify({id, method, params, sessionId}) + '\0');
  return new Promise((res, rej) => requests.set(id,[res,rej]));
}
const timeout = setTimeout(() => { console.error('Chrome check timed out'); chrome.kill(); process.exitCode = 1; }, 12000);
(async () => {
  const {targetId} = await send('Target.createTarget',{url:'about:blank'});
  const {sessionId} = await send('Target.attachToTarget',{targetId,flatten:true});
  const page = (m,p) => send(m,p,sessionId);
  const run = async expression => {
    const r = await page('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});
    if (r.exceptionDetails) throw Error(JSON.stringify(r.exceptionDetails));
    return r.result.value;
  };
  const clock = () => run('Number(document.getElementById("time").value)');
  const click = selector => run('document.querySelector(' + JSON.stringify(selector) + ').click()');
  const snap = async name => {
    if (!output) return;
    const s = await page("Page.captureScreenshot", {format: "jpeg", quality: 88});
    writeFileSync(join(output, name + ".jpg"), Buffer.from(s.data, "base64"));
  };
  // Read the current framebuffer before returning from the same JS task
  // that draws it. Alpha isolates model pixels from the CSS stage.
  const silhouette = selector => run(`(() => {
    document.querySelector(${JSON.stringify(selector)}).click();
    const c = document.getElementById("model");
    const gl = c.getContext("webgl2");
    const pixels = new Uint8Array(c.width*c.height*4);
    gl.readPixels(0,0,c.width,c.height,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
    let x0 = c.width, x1 = 0, y0 = c.height, y1 = 0, count = 0, checksum = 0;
    for (let j = 0; j < pixels.length; j += 4) {
      if (!pixels[j+3]) continue;
      const i = j/4, x = i % c.width, y = Math.floor(i / c.width);
      x0 = Math.min(x0,x); x1 = Math.max(x1,x); y0 = Math.min(y0,y); y1 = Math.max(y1,y);
      count++;
      checksum = (checksum + (pixels[j]+3*pixels[j+1]+7*pixels[j+2])*i) >>> 0;
    }
    return {x0, x1, y0, y1, count, checksum, width:c.width, height:c.height, error:gl.getError()};
  })()`);
  const sleep = ms => new Promise(resolveSleep => setTimeout(resolveSleep, ms));

  await page("Network.enable", {});
  await page("Emulation.setEmulatedMedia", {features: [{name: "prefers-reduced-motion", value: "reduce"}]});
  await page("Emulation.setDeviceMetricsOverride", {width: 1280, height: 900, deviceScaleFactor: 1, mobile: false});
  await page("Page.navigate", {url: pathToFileURL(resolve(__dirname, "index.html")).href});
  for (let i = 0; i < 75 && !(await run('document.getElementById("status")?.hidden')); i++) await sleep(80);
  assert(await run('document.getElementById("status").hidden'), await run('document.getElementById("status").textContent'));
  assert.equal(await clock(), 0);
  await click("#play");
  await sleep(560);
  await click("#play");
  const normal = await clock();
  assert(normal > 0.35 && normal < 1.2, "1× playback");
  await sleep(160);
  assert.equal(await clock(), normal);
  await run('document.getElementById("speed").value = ".25"');
  await click("#replay");
  await sleep(560);
  await click("#play");
  const quarter = await clock();
  assert(quarter > 0.075 && quarter < normal * 0.45, "quarter speed");

  await run(`(() => {
    const slider=document.getElementById("time");
    slider.value=4.2;
    slider.dispatchEvent(new Event("input", {bubbles:true}));
  })()`);
  assert.equal(await clock(), 4.2);
  assert.equal(await run('document.getElementById("clock").textContent'), "4.20 / 8.00 s");
  const appearances = new Set();
  for (const time of [0.9, 1.7, 2.63, 4.54, 6.4]) {
    const b = await silhouette(`[data-time="${time}"]`);
    assert.equal(await clock(), time);
    assert(b.count > 1500 && b.x0 > 12 && b.x1 < b.width - 12 && b.y1 < b.height - 12);
    assert.equal(b.error, 0);
    appearances.add(b.checksum);
    if (time === 2.63 || time === 6.4) await snap(time === 2.63 ? "blink" : "wink");
  }
  assert.equal(appearances.size, 5);
  const colours = new Set(), blushes = new Set(), fingertips = new Set();
  for (const hex of ["C987E6", "DE5C64", "ECC955", "66C085", "5EA3E3", "936CD2", "EB934E", "BADA55"]) {
    const b = await silhouette('[data-hex="' + hex + '"]');
    assert.equal(b.error, 0);
    assert.equal(await clock(), 6.4);
    assert((await run('document.getElementById("tone").textContent')).endsWith("#" + hex));
    const [blush, tips] = await run('[document.getElementById("blush").textContent, document.getElementById("tips").textContent]');
    assert.match(blush, /^#[0-9A-F]{6}$/);
    assert.match(tips, /^#[0-9A-F]{6}$/);
    blushes.add(blush);
    fingertips.add(tips);
    colours.add(b.checksum);
    await snap(hex);
  }
  assert.equal(colours.size, 8);
  assert.equal(blushes.size, 8);
  assert.equal(fingertips.size, 8);

  // Vary each pigment alone on a stationary lime pilot. This catches
  // disconnected shaders even when the skin swatch and text look correct.
  const lime = '[data-hex="BADA55"]';
  const baseline = await silhouette("#body");
  await snap("lime-body");
  for (const field of ["blush", "tips"]) {
    const data = `document.querySelector('${lime}').dataset.${field}`;
    const original = await run(data);
    await run(data + ' = "301037"');
    const changed = await silhouette(lime);
    assert.equal(changed.count, baseline.count);
    assert.notEqual(changed.checksum, baseline.checksum, field);
    await run(data + ' = "' + original + '"');
    assert.equal((await silhouette(lime)).checksum, baseline.checksum, field);
  }
  assert(await run('rollPilot([[1,2,3],[186,218,85]], () => 0.0099).rgb.join() === "186,218,85"'));
  await click("#reroll");
  const selected = '["tone", "blush", "tips"].map(id => document.getElementById(id).textContent)';
  const chosen = await run(selected);
  await click("#face");
  assert.deepEqual(await run(selected), chosen);
  await click('[data-hex="C987E6"]');
  await click("#angle");
  const body = await silhouette("#body");
  assert(body.count > 1500 && body.x0 > 12 && body.x1 < body.width - 12 &&
         body.y0 > 12 && body.y1 < body.height - 12);
  await snap("full-body");
  await click("#reset");
  assert.equal(await run('document.getElementById("camera-label").textContent'), "Face · Front");
  await page("Emulation.setDeviceMetricsOverride", {width: 390, height: 844, deviceScaleFactor: 1, mobile: false});
  await sleep(140);
  const narrow = await silhouette('[data-time="1.7"]');
  assert(narrow.count > 1500 && narrow.x0 > 10 && narrow.x1 < narrow.width - 10 && narrow.y1 < narrow.height - 10, JSON.stringify(narrow));
  assert(await run('document.documentElement.scrollWidth === document.documentElement.clientWidth'));
  await snap("narrow");
  const narrowBody = await silhouette("#body");
  assert(narrowBody.count > 1500 && narrowBody.x0 > 10 && narrowBody.x1 < narrowBody.width - 10 &&
         narrowBody.y0 > 10 && narrowBody.y1 < narrowBody.height - 10);
  await click("#reset");
  await run('document.body.dispatchEvent(new KeyboardEvent("keydown",{key:"ArrowLeft",bubbles:true}))');
  assert.equal(await clock(), 1.6);
  assert(urls.length >= 6 && urls.every(url => url.startsWith("file:")), urls.join("\n"));
  console.log("Chrome local file, reduced motion, playback, quarter speed, all five landmarks, framing, keyboard and local requests passed.");
  console.log("Rendered with " + await run(`(() => {
    const gl=document.getElementById("model").getContext("webgl2");
    const dbg=gl.getExtension("WEBGL_debug_renderer_info");
    return dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
  })()`));
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
}).finally(async () => {
  clearTimeout(timeout);
  chrome.kill();
  await exited;
  // A Chrome helper can finish writing its cache just after the parent exits.
  rmSync(profile, {recursive: true, force: true, maxRetries: 5, retryDelay: 100});
});
