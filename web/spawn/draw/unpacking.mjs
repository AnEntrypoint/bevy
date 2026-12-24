import { packedView, unpackAll, unpackPicture, PACKED_FACES } from "./unpack.mjs";
import { workerName } from "../device/site.mjs";

const IDLE_MS = 20000, FULL = { 5120: 127, 5121: 255, 5122: 32767, 5123: 65535 };
const waits = new Map();
let worker = null, count = 0, isBroken = false, resting = null;

function retire() { worker?.terminate(); worker = null; }
function takeBack() { isBroken = true; retire(); const all = [...waits.values()]; waits.clear(); for (const one of all) one.local(); }
function hire() {
  if (worker) return worker;
  worker = new Worker(new URL("./unpacker.mjs", import.meta.url), { type: "module", name: workerName() });
  worker.onmessage = ({ data }) => {
    const one = waits.get(data.id);
    waits.delete(data.id);
    if (!waits.size) { clearTimeout(resting); resting = setTimeout(() => { if (!waits.size) retire(); }, IDLE_MS); }
    if (one) data.fault === undefined ? one.done(data.its) : one.fail(new Error(data.fault));
  };
  worker.onerror = takeBack; worker.onmessageerror = takeBack;
  return worker;
}
function hand(job, sent, local) {
  if (isBroken || typeof Worker === "undefined") return local();
  return new Promise((done, fail) => {
    const id = ++count;
    waits.set(id, { done, fail, local: () => { local().then(done, fail); } });
    try { hire().postMessage({ id, ...job }, sent); } catch { takeBack(); }
  });
}

export function pictureUnpacked(bytes, isColor, hasBlocks) {
  const own = bytes.slice();
  return hand({ picture: [own, isColor, hasBlocks] }, [], () => unpackPicture(own, isColor, hasBlocks));
}

export async function partsOf(json, cut) {
  const views = [], faces = [], seats = new Map();
  (json.bufferViews ?? []).forEach((view, i) => { const its = packedView(view); if (its) views.push([i, { count: its.count, byteStride: its.byteStride, mode: its.mode, filter: its.filter }, cut(its).slice()]); });
  const packed = new Set(views.map(([i]) => i));
  for (const mesh of json.meshes ?? []) for (const p of mesh.primitives) {
    const its = p.extensions?.[PACKED_FACES];
    if (!its) continue;
    const wanted = {};
    for (const [name, id] of Object.entries(its.attributes)) { const a = json.accessors[p.attributes[name]]; wanted[name] = { id, full: a?.normalized ? FULL[a.componentType] : 0 }; }
    seats.set(p, faces.length);
    faces.push({ view: packed.has(its.bufferView) ? its.bufferView : -1, bytes: packed.has(its.bufferView) ? null : cut(json.bufferViews[its.bufferView]).slice(), wanted });
  }
  const model = { views, faces }, got = views.length || faces.length ? await hand({ model }, [], () => unpackAll(model)) : { views: new Map(), faces: [] };
  return { part: (i) => got.views.get(i) ?? cut(json.bufferViews[i]), faces: (p) => (seats.has(p) ? got.faces[seats.get(p)] : null) };
}
