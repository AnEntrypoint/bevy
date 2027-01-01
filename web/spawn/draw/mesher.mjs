import { rowOf } from "../core/memory.mjs";
import { workerName } from "../device/site.mjs";
import { keyOf } from "./mesh-worker.mjs";

const SILENT_MS = 60000, DEEPEST = 6;

export const mesher = {
  isOn: globalThis.__spawnMeshWorker === true,
  hire: typeof Worker !== "undefined" && typeof document !== "undefined" ? () => new Worker(new URL("./mesh-thread.mjs", import.meta.url), { type: "module", name: workerName() }) : null,
  load: (url) => import(url),
  urlOf: (file) => new URL("../../game/world/" + file, import.meta.url).href,
};

const queue = [];
let worker = null, now = null, count = 0, isBroken = false, timer = 0;

export const isHired = () => mesher.isOn && !isBroken && mesher.hire !== null;

function plain(v, deep = 0) {
  if (v === undefined || v === null || typeof v === "boolean" || typeof v === "string") return true;
  if (typeof v === "number") return rowOf(v) === 0;
  if (typeof v !== "object" || deep > DEEPEST) return false;
  if (ArrayBuffer.isView(v) || v instanceof ArrayBuffer) return true;
  const kind = Object.getPrototypeOf(v);
  if (!Array.isArray(v) && kind !== Object.prototype && kind !== null) return false;
  return Object.values(v).every((one) => plain(one, deep + 1));
}

export function encode(v) {
  if (plain(v)) return { v: ArrayBuffer.isView(v) ? v.slice() : v };
  if (typeof v === "object" && !Array.isArray(v)) return { branch: true };
  return null;
}

export const lookAt = (of, path) => { let v = of; for (const key of path) v = v[key]; return v; };

function settle(said) {
  const one = now; now = null; clearTimeout(timer);
  one.done(said); next();
}
function breaks(reason) {
  isBroken = true; worker?.terminate(); worker = null; clearTimeout(timer);
  const all = now ? [now, ...queue.splice(0)] : queue.splice(0); now = null;
  for (const one of all) one.done({ refuse: reason });
}
function watch() { clearTimeout(timer); timer = setTimeout(() => breaks("the mesh worker is silent"), SILENT_MS); timer.unref?.(); }

async function heard({ data }) {
  const one = now; if (!one || data.id !== one.job.id) return;
  if (!data.need) return settle(data);
  watch();
  let reply = null;
  try { reply = await one.answers(data.need); } catch (error) { reply = null; one.why = String(error?.message ?? error); }
  if (now !== one) return;
  if (!reply) return settle({ refuse: one.why ?? "a value the mesh reads cannot be handed over" });
  try { worker.postMessage({ id: data.id, have: [keyOf(data.need), reply] }); } catch (error) { settle({ refuse: String(error?.message ?? error) }); }
}

function next() {
  while (!now && queue.length > 0 && queue[0].wanted?.() === false) queue.shift().done({ isUnwanted: true });
  if (now || queue.length === 0) return;
  now = queue.shift();
  try {
    if (!worker) { worker = mesher.hire(); worker.onmessage = heard; worker.onerror = worker.onmessageerror = (e) => breaks(String(e?.message ?? "the mesh worker failed")); }
    worker.postMessage({ job: now.job }); watch();
  } catch (error) { breaks(String(error?.message ?? error)); }
}

export function ask(job, answers, done, isFirst = false, wanted = null) {
  job.id = ++count;
  queue[isFirst ? "unshift" : "push"]({ job, answers, done, wanted });
  queueMicrotask(next);
}

export function forgets() { worker?.terminate(); worker = null; now = null; queue.length = 0; isBroken = false; clearTimeout(timer); }
