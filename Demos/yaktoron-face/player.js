"use strict";

async function decode() {
  if (typeof DecompressionStream !== "function") throw new Error("This browser needs gzip DecompressionStream support.");
  if (!globalThis.YAKTORON_GZIP) throw new Error("The local face-data.js asset is missing.");
  const packed = Uint8Array.from(atob(globalThis.YAKTORON_GZIP), c => c.charCodeAt(0));
  const stream = new Blob([packed]).stream().pipeThrough(new DecompressionStream("gzip"));
  return readGLB(await new Response(stream).arrayBuffer());
}

async function start() {
  const get = id => document.getElementById(id);
  const status = get("status");
  const canvas = get("model"), slider = get("time"), rate = get("speed"), play = get("play");
  const asset = await decode();
  const motion = rig(asset);
  const draw = renderer(canvas, asset);
  let fullBody = false, oblique = false, time = 0, last = 0, playing = false, request;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const landmarks = [...document.querySelectorAll("[data-time]")];

  function paint() {
    draw(motion.sample(time), fullBody, oblique ? 0.42 : 0);
    slider.value = time;
    slider.setAttribute("aria-valuetext", time.toFixed(2) + " seconds");
    get("clock").textContent = time.toFixed(2) + " / " + motion.duration.toFixed(2) + " s";
    for (const button of landmarks) {
      if (Math.abs(time - Number(button.dataset.time)) < 0.005) button.setAttribute("aria-current", "true");
      else button.removeAttribute("aria-current");
    }
  }

  function camera() {
    get("face").setAttribute("aria-pressed", !fullBody);
    get("body").setAttribute("aria-pressed", fullBody);
    get("front").setAttribute("aria-pressed", !oblique);
    get("angle").setAttribute("aria-pressed", oblique);
    get("camera-label").textContent = (fullBody ? "Full body" : "Face") + " · " +
                                      (oblique ? "Three-quarter" : "Front");
    paint();
  }

  function pause() {
    cancelAnimationFrame(request);
    playing = false;
    play.textContent = "Play";
  }

  function animate(now) {
    time = Math.min(motion.duration, time + (now - last) * Number(rate.value) / 1000);
    last = now;
    paint();
    if (time >= motion.duration) pause();
    else request = requestAnimationFrame(animate);
  }

  function begin() {
    if (playing) return;
    if (time >= motion.duration) time = 0;
    playing = true;
    play.textContent = "Pause";
    last = performance.now();
    request = requestAnimationFrame(animate);
  }

  function seek(value) {
    pause();
    time = Math.max(0, Math.min(motion.duration, value));
    paint();
  }

  play.onclick = () => playing ? pause() : begin();
  get("replay").onclick = () => { seek(0); begin(); };
  slider.oninput = () => seek(Number(slider.value));
  for (const button of landmarks) button.onclick = () => seek(Number(button.dataset.time));
  get("face").onclick = () => { fullBody = false; camera(); };
  get("body").onclick = () => { fullBody = true; camera(); };
  get("front").onclick = () => { oblique = false; camera(); };
  get("angle").onclick = () => { oblique = true; camera(); };
  get("reset").onclick = () => { fullBody = false; oblique = false; camera(); };
  reduced.addEventListener("change", event => { if (event.matches) pause(); });
  document.addEventListener("visibilitychange", () => { if (document.hidden) pause(); });
  document.addEventListener("keydown", event => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.target.closest("input, select")) return;
    if (event.code === "Space" && !event.target.closest("button")) play.click();
    else if (event.key === "ArrowLeft") seek(time - 0.1);
    else if (event.key === "ArrowRight") seek(time + 0.1);
    else return;
    event.preventDefault();
  });
  canvas.addEventListener("webglcontextlost", () => {
    pause();
    document.querySelectorAll("button, input, select").forEach(control => { control.disabled = true; });
    status.textContent = "The browser paused WebGL. Reload to reopen the model.";
    status.hidden = false;
  });
  new ResizeObserver(paint).observe(canvas);
  paint();
  document.querySelectorAll("button, input, select").forEach(control => { control.disabled = false; });
  status.hidden = true;
}

start().catch(error => {
  document.getElementById("status").textContent = error.message;
});
