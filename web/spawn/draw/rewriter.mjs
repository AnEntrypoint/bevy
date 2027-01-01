import { rewrite } from "./rewrite-worker.mjs";
import { workerName } from "../device/site.mjs";

const MOST_WORKERS = 2, REST_PER_BUSY = 2;
const waits = new Map(), asked = new WeakSet(), workers = [];
let count = 0, isBroken = false, freeAt = 0;

export const isThreaded = () => !isBroken && typeof Worker !== "undefined" && typeof document !== "undefined";
export const rewriting = () => waits.size;
export const mayLink = () => performance.now() >= freeAt;
export const spent = (ms) => { freeAt = performance.now() + ms * REST_PER_BUSY; };

const textOf = (made) => made.pieces.join("\n");
function here(made) { Object.assign(made, rewrite(textOf(made))); }
function takeBack() {
  isBroken = true;
  for (const one of workers.splice(0)) one.terminate();
  waits.clear();
}
function heard({ data }) {
  const one = waits.get(data.id); if (!one) return;
  waits.delete(data.id); one.worker.load--;
  const { made, text } = one;
  if (data.fault !== undefined) { made.fault = data.fault; return; }
  made.once = data.once ?? text; made.wgsl = data.wgsl ?? made.once; made.clean = data.clean ?? made.wgsl;
}
function hire() {
  const most = Math.max(1, Math.min(MOST_WORKERS, (globalThis.navigator?.hardwareConcurrency ?? 2) - 2));
  const idle = workers.find((one) => one.load === 0); if (idle) return idle;
  if (workers.length >= most) return workers.reduce((a, b) => (b.load < a.load ? b : a));
  const one = new Worker(new URL("./rewrite-worker.mjs", import.meta.url), { type: "module", name: workerName() });
  one.load = 0; one.onmessage = heard; one.onerror = takeBack; one.onmessageerror = takeBack; workers.push(one);
  return one;
}
export function rewritten(made) {
  if (made.clean !== undefined) return true;
  if (!isThreaded() || made.fault !== undefined) { here(made); return true; }
  if (asked.has(made)) return false;
  try {
    const worker = hire(), id = ++count, text = textOf(made);
    worker.postMessage({ id, text }); worker.load++; waits.set(id, { made, text, worker }); asked.add(made);
  } catch { takeBack(); here(made); return true; }
  return false;
}
