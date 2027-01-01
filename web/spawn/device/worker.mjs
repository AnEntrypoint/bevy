import { KEYS } from "./keys.mjs";
import { site } from "./site.mjs";
import { storage, files } from "./store.mjs";
import { makeWorker, FontFace } from "./natives.mjs";
import { fault } from "./faults.mjs";
import { losses } from "./again.mjs";
import { tally } from "./tally.mjs";

export { storage, files, FontFace };
if (typeof WorkerGlobalScope !== "undefined") {
  losses.tell = (what) => globalThis.postMessage({ spawnThread: "lost", what });
  tally.to = (...of) => globalThis.postMessage({ spawnThread: "bytes", of });
}
const nothing = () => undefined, no = () => false, nought = () => 0;
const none = Object.freeze([]), list = () => none;
export { list as having, list as changed, list as gone, list as near, list as intersecting, list as crossed, list as typed };
export { nothing as destroy, nothing as watch, nothing as regroup, nothing as group, nothing as haptic };
export { no as worldPosition, no as hasAuthority, no as perPlayer, no as madeBefore, no as values };
export { nought as groupOf };
export const spawn = () => ({});
export const standin = () => null;
export const open = () => null;
export const parser = () => null;
export const parsed = nothing;
export const on = () => ({ wake: nothing, ran: false });
export const withAuthority = (fn) => (typeof fn === "function" ? fn() : none);
export const time = { now: 0, scale: 1 };
export const Date = globalThis.Date;
export const engine = null, chat = null;
export const me = undefined, mainCamera = undefined, canvas = undefined, AudioContext = undefined, Audio = undefined;
export const room = { name: "" };
export const detail = 1;
export const parts = list;
export { cpu } from "./cpu.mjs";

const inert = { features: new Set(), limits: {} };
export const gpu = new Proxy(inert, { get: (of, key) => (key in of ? of[key] : typeof key === "symbol" || key === "then" ? undefined : nothing), set: () => true });

const still = () => ({ x: NaN, y: NaN, dx: 0, dy: 0, buttons: 0, down: false, pressed: false, released: false, taken: false, pointerType: "mouse" });
export const pointers = Array.from({ length: 16 }, still);
export const pointer = Object.assign(still(), {
  wheel: 0, touch: false, at: null, thing: null, instanceIndex: 0, origin: { space: 0, x: 0, y: 0, z: 0 }, direction: { x: 0, y: 0, z: 0 },
  ray(out) { out[0] = -1; return out; },
});
export const pad = { axes: new Float64Array(17) };
export const keys = Object.defineProperty([...KEYS], "held", { value: no });

const seconds = () => (globalThis.performance?.now() ?? 0) / 1000;
export const page = {
  get time() { return seconds(); }, get elapsed() { return seconds(); },
  head: null, keys: null, said: 0, lowMemory: false, online: false, invited: false, query: {},
  stops: nothing, carried: (key) => (key === undefined ? 0 : false), canceled: nought, picked: (wait) => (wait === undefined ? true : undefined), wheel: nought,
  moment: () => null, used: nothing, counts: nothing,
  seen: false, sees: false, from: null, ways: [], brought: [], went: nothing, door: null, beside: null, near: () => null, steps: nothing, laid: no, wakes: nothing,
};
export const game = { get id() { return site.id; }, get name() { return site.name; }, get description() { return site.description; }, address: "" };

export const navigator = globalThis.navigator;
export const document = { fonts: globalThis.fonts };
export const Worker = makeWorker(fault);
export const createImageBitmap = (...of) => globalThis.createImageBitmap(...of);
export const addEventListener = (...of) => globalThis.addEventListener(...of);
export const removeEventListener = (...of) => globalThis.removeEventListener(...of);
