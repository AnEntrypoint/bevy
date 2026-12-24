import { desk } from "./desk.mjs";
import { files } from "../device/device.mjs";
import { hasLost } from "./loss.mjs";

const LITTLE_GB = 4, WORTH = 512 * 512, HEAD = 26;
const waits = new Map(), workers = []; let count = 0, isOn = null;
export const isLean = () => (isOn ??= typeof ImageDecoder !== "undefined" && typeof Worker !== "undefined" && (hasLost() || (globalThis.navigator?.deviceMemory ?? 8) <= LITTLE_GB)) && desk.features.has("texture-compression-bc");

export const goLean = () => { if (typeof ImageDecoder !== "undefined" && typeof Worker !== "undefined") isOn = true; return isLean(); };
export const isWorth = (w, h) => w * h >= WORTH && w % 4 === 0 && h % 4 === 0;

export function shapeOfPng(bytes) { if (bytes.length < HEAD || bytes[0] !== 0x89 || bytes[1] !== 0x50) return null; const v = new DataView(bytes.buffer, bytes.byteOffset); return [v.getUint32(16), v.getUint32(20)]; }
const crew = () => ((navigator.hardwareConcurrency ?? 2) > 4 ? 2 : 1);
function answers(id, its) { const one = waits.get(id); if (!one) return; waits.delete(id); one.worker.load -= one.size; one.done(its); if (waits.size === 0) for (const worker of workers.splice(0)) worker.terminate(); }
function hire(size) {
  if (workers.length < crew()) {
    const worker = new Worker(new URL("./squeeze.mjs", import.meta.url), { type: "module", name: "spawn-squeeze" }); worker.load = 0; workers.push(worker);
    worker.onmessage = ({ data }) => answers(data.id, data.fault === undefined ? data : null);
    worker.onerror = () => { const at = workers.indexOf(worker); if (at >= 0) workers.splice(at, 1); worker.terminate(); for (const [id, one] of [...waits]) if (one.worker === worker) answers(id, null); };
  }
  const worker = workers.reduce((a, b) => (b.load < a.load ? b : a)); worker.load += size; return worker;
}
export async function leanPicture(path, isDeep) {
  const bytes = await files.full(path, 0), shape = bytes ? shapeOfPng(bytes) : null; if (!shape || !isWorth(...shape)) return null;
  const sent = bytes.slice(), id = ++count; return new Promise((done) => { const size = shape[0] * shape[1], worker = hire(size); waits.set(id, { done, worker, size }); worker.postMessage({ id, bytes: sent, type: "image/png", isDeep }, [sent.buffer]); });
}
