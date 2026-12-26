"use strict";
const $ = id => document.getElementById(id);
const {worlds,records} = JSON.parse($("inventory").textContent);
const modes = ["globe","height","mask"];
const number = (v, digits=0) => v.toLocaleString("en-US", {maximumFractionDigits:digits});
const size = (w,h) => number(w) + " × " + number(h);
const metres = m => m < 1000 ? number(m,1)+" m" : number(m/1000,3)+" km";
const degree = (v,pos,neg,d=0) => number(Math.abs(v),d)+"°"+(v>0 ? pos : v<0 ? neg : "");
const coordinates = (lat,lon,d=0) => degree(lat,"N","S",d)+"  "+degree(lon,"E","W",d);
const normalize = s => s.normalize("NFKD").replace(/[^\p{L}\p{N}]/gu,"").toLowerCase();
const count = n => String(n).padStart(2,"0");
function add(parent,tag,text) {
  const node = document.createElement(tag);
  node.textContent = text;
  parent.append(node);
  return node;
}
let current, mode = "globe", data, request, plane, pointer;
const buttons = worlds.map((w,i) => {
  if (worlds[i-1]?.group !== w.group) add($("worlds"),"h2",w.group);
  const button = add($("worlds"),"button","");
  add(button,"span",count(i+1));
  button.append(w.body);
  button.onclick = () => choose(i);
  $("selectWorld").add(new Option(w.body,w.body));
  $("scope").add(new Option(w.body,w.body));
  return button;
});
$("count").textContent = worlds.length;
$("selectWorld").onchange = e => choose(worlds.findIndex(w => w.body === e.target.value));
$("prev").onclick = () => choose(worlds.indexOf(current)-1);
$("next").onclick = () => choose(worlds.indexOf(current)+1);
modes.forEach(id => { $(id).onclick = () => { mode=id; display(); }; });
function choose(i) {
  const w = worlds[(i+worlds.length)%worlds.length];
  if (w === current) return;
  current = w;
  data = plane = request = null;
  const n = worlds.indexOf(w);
  for (let j=0; j<buttons.length; j++) buttons[j].setAttribute("aria-current",String(j===n));
  const rail = $("worlds"), button = buttons[n];
  const item = button.getBoundingClientRect(), list = rail.getBoundingClientRect();
  if (item.bottom > list.bottom || item.top < list.top) rail.scrollTop += item.top-list.top-list.height/2;
  $("selectWorld").value = w.body;
  $("title").textContent = w.body;
  $("location").textContent = w.group+"  /  "+count(n+1);
  document.title = w.body+" · Terrain atlas · Astral Explorers";
  const [lat,lon,light] = w.camera;
  pointer = [(lon+180)/360,(90-lat)/180];
  $("frame").src = $("full").href = $("original").href = w.body+".png";
  $("frame").alt = w.body+" as rendered in Astral Explorers, centered at "+coordinates(lat,lon);
  $("framing").textContent = coordinates(lat,lon)+" · Light "+light+"°";
  $("method").textContent = w.dataset+".";
  $("radius").textContent = number(w.radius_km,2)+" km";
  $("size").textContent = size(w.width,w.height);
  $("spacing").textContent = metres(w.equatorial_spacing_m);
  $("range").textContent = number(w.min_m)+" to "+number(w.max_m)+" m";
  $("coverage").textContent = number(w.packed_support_percent,2)+"%";
  $("lod").max = Math.log2(w.width)-3;
  $("lod").value = 0;
  $("notes").href = w.source+".txt";
  $("landing").hidden = w.body !== "Moon";
  const total = records.filter(r => r.names.includes(normalize(w.body))).length;
  $("localRecords").hidden = !total;
  $("localRecords").textContent = "Browse "+number(total)+" archive "+(total===1 ? "file" : "files")+" →";
  if (location.hash !== "#"+w.body) history.replaceState(null,"","#"+w.body);
  display();
}

function display() {
  modes.forEach(id => $(id).setAttribute("aria-pressed",String(id===mode)));
  $("photo").hidden = mode !== "globe";
  $("grid").hidden = mode === "globe" || !data;
  $("message").hidden = true;
  $("help").textContent = {
    globe: "Grid support includes interpolated and estimated relief. The figures describe the baked grid before local terrain detail.",
    height: "Signed heights use this world’s reference surface and include the grid support weight. Select a cell to inspect its center. Local edits and generated detail are excluded.",
    mask: "Support is the map’s contribution before procedural fill. It includes estimates from photos and interpolation. Even a full grid can have sparse direct measurements."
  }[mode];
  if (mode === "globe") return;
  if (data) return draw();
  $("message").hidden = false;
  $("message").textContent = "Reading local grid…";
  if (request) return;
  const script = document.createElement("script");
  request = script;
  script.src = current.body+".js";
  script.onload = () => script.remove();
  script.onerror = () => {
    script.remove();
    if (script !== request) return;
    request = null;
    $("message").textContent = "Grid unavailable. Keep the data files beside index.html.";
  };
  document.head.append(script);
}

// Loaded from a single local payload, only when an atlas layer is requested.
function loadTerrain(name,base64) {
  if (current.body !== name) return;
  const raw = atob(base64);
  const bytes = new Uint8Array(raw.length);
  for (let i=0; i<raw.length; i++) bytes[i] = raw.charCodeAt(i);
  const grid = new DataView(bytes.buffer);
  const w = grid.getUint16(4,true), flags = grid.getUint16(6,true);
  const posts = 2*(w*w-16)/3;
  if (grid.getUint32(0,false)!==0x44454d01 || w!==current.width || flags>1 ||
      bytes.length!==12+posts*(2+flags)) {
    $("message").textContent = "Grid format mismatch. Rebuild the terrain atlas.";
    return;
  }
  data = {grid, scale:grid.getFloat32(8,true), mask:flags ? 12+2*posts : 0};
  request = null;
  display();
}

// A fixed scale per world keeps the color of a given height stable across levels.
const colors = {
  height:["#13213b","#234871","#256c84","#488e95","#93bcb0","#d5c99b","#eeb774","#c5673d","#fcf6da"],
  mask:["#111b2f","#314967","#4f8797","#90d8bd","#ffedb7"]
};
function palette(stops) {
  const rgb = stops.map(s=>s.slice(1).match(/../g).map(c=>parseInt(c,16)));
  const table = new Uint8ClampedArray(256*3);
  for (let i=0; i<256; i++) {
    const t = i/255*(rgb.length-1), a = Math.min(rgb.length-2,Math.floor(t));
    for (let c=0; c<3; c++) table[3*i+c] = rgb[a][c]+(t-a)*(rgb[a+1][c]-rgb[a][c]);
  }
  return table;
}
function draw() {
  const lod = Number($("lod").value);
  const w = current.width >> lod, h = w/2;
  const start = 2*(current.width**2-w**2)/3;
  const height = i => data.grid.getInt16(12+2*(start+i),true)*data.scale;
  const weight = i => data.mask ? data.grid.getUint8(data.mask+start+i) : 255;
  plane = {w,h,height,weight};
  const canvas = $("map");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  const bitmap = ctx.createImageData(w,h);
  const table = palette(colors[mode]);
  const lo = current.min_m, hi = current.max_m, k = 255/(hi-lo || 1);
  for (let i=0; i<w*h; i++) {
    const a = weight(i);
    const shade = mode==="mask" ? a : Math.min(255,Math.max(0,Math.round((height(i)-lo)*k)));
    for (let c=0; c<3; c++) bitmap.data[4*i+c] = mode==="height" && !a ? 12 : table[3*shade+c];
    bitmap.data[4*i+3] = 255;
  }
  ctx.putImageData(bitmap,0,0);
  $("low").textContent = mode==="height" ? number(lo)+" m" : "0%";
  $("high").textContent = mode==="height" ? number(hi)+" m" : "100%";
  document.querySelector(".legend i").style.background = "linear-gradient(to right,"+colors[mode].join(",")+")";
  $("level").textContent = lod+" / "+$("lod").max+" · "+size(w,h)+" · "+metres(current.equatorial_spacing_m*2**lod);
  readout();
}
function cell() {
  const {w,h} = plane;
  return [Math.min(w-1,Math.max(0,Math.floor(pointer[0]*w))),
          Math.min(h-1,Math.max(0,Math.floor(pointer[1]*h)))];
}
function readout() {
  const {w,h,height,weight} = plane;
  const [x,y] = cell(), i = x+w*y;
  $("cross").style.left = (x+.5)*100/w+"%";
  $("cross").style.top = (y+.5)*100/h+"%";
  const pos = coordinates(90-(y+.5)*180/h,(x+.5)*360/w-180,3);
  const sample = weight(i) ? number(height(i),2)+" m" : "Procedural fill";
  $("sample").textContent = pos+" · "+sample+" · "+number(weight(i)/2.55,1)+"% support";
}
$("lod").oninput = draw;
$("plane").onpointerdown = e => {
  const box = $("plane").getBoundingClientRect();
  pointer = [(e.clientX-box.left)/box.width,(e.clientY-box.top)/box.height];
  readout();
};
$("plane").onkeydown = e => {
  const step = {ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
  if (!step) return;
  e.preventDefault();
  const {w,h} = plane;
  const [x,y] = cell();
  pointer = [((x+step[0]+w)%w+.5)/w,(Math.max(0,Math.min(h-1,y+step[1]))+.5)/h];
  readout();
};

function filterRecords() {
  const search = normalize($("search").value);
  const body = normalize($("scope").value);
  // A short body name such as Io would otherwise match "mission" or
  // "elevation" in unrelated records. Prefer exact body identifiers.
  const exact = search && records.some(r=>r.names.includes(search));
  const items = records.filter(r => (!body || r.names.includes(body)) &&
    (!search || (exact ? r.names.includes(search) :
      [r.body,r.dataset,r.format,r.product,r.download].some(s=>normalize(s).includes(search)))));
  $("results").textContent = number(items.length)+" matching "+(items.length===1 ? "file" : "files");
  const list = $("records");
  list.replaceChildren();
  list.scrollTop = 0;
  let first = 0;
  function batch() {
    for (const r of items.slice(first,first+40)) {
      const block = add(list,"section","");
      add(block,"p",[r.body,r.product,r.format].join("  /  "));
      add(block,"h3",r.dataset);
      for (const [url,text] of [[r.source,"Source ↗"],[r.download,"Get file ↗"]]) {
        const a = add(block,"a",text);
        a.href = url;
        a.target = "_blank";
        a.rel = "noopener noreferrer";
      }
    }
    first += 40;
    if (first < items.length) {
      const more = add(list,"button","Show more");
      more.onclick = () => { more.remove(); batch(); };
    }
  }
  batch();
}
function archive(body) {
  $("scope").value = body;
  $("search").value = "";
  filterRecords();
  $("archive").showModal();
  $("search").focus();
}
$("allRecords").onclick = () => archive("");
$("localRecords").onclick = () => archive(current.body);
$("close").onclick = () => $("archive").close();
$("search").oninput = $("scope").onchange = filterRecords;
function fromHash() {
  const i = worlds.findIndex(w => w.body.toLowerCase() === location.hash.slice(1).toLowerCase());
  choose(i < 0 ? worlds.findIndex(w=>w.body==="Mars") : i);
}
window.addEventListener("hashchange",fromHash);
fromHash();
