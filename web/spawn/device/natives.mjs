import { mediaUrl, codeUrl, workerName } from "./site.mjs";
import { asker, missing, placeIn } from "./faults.mjs";
import { PAUSES, clock, losses } from "./again.mjs";
import { tally } from "./tally.mjs";

const erring = (event) => {
  const told = new Event("error", { cancelable: true });
  for (const key of ["message", "filename", "lineno", "colno", "error"]) Object.defineProperty(told, key, { value: event?.[key], enumerable: true });
  return told;
};
const HANDLED = ["message", "messageerror", "error"];

export const makeWorker = (fault, its = clock) => globalThis.Worker && ((Native) => class Worker extends EventTarget {
  #url; #how; #path; #inner = null; #kept = []; #heard = false; #turn = 0; #on = {};
  constructor(path, options = {}) {
    super();
    const url = codeUrl(path);
    if (/^(blob|data):/.test(url)) return new Native(url, { type: options.type ?? "classic", name: options.name });
    this.#url = url;
    this.#how = { type: options.type ?? "module", name: workerName() };
    this.#path = String(path);
    this.addEventListener("error", (event) => fault(event.error ?? event.message ?? "a worker stopped", placeIn(event.filename + ":" + event.lineno) || this.#path));
    this.#open();
  }
  #open() {
    const inner = (this.#inner = new Native(this.#url, this.#how));
    inner.addEventListener("message", (event) => this.#hears(inner, event));
    inner.addEventListener("messageerror", () => { if (inner === this.#inner) this.dispatchEvent(new MessageEvent("messageerror")); });
    inner.addEventListener("error", (event) => this.#errs(inner, event));
  }
  #hears(inner, event) {
    if (inner !== this.#inner) return;
    this.#heard = true;
    this.#kept = null;
    const word = event.data?.spawnThread;
    if (word === "ran") return;
    if (word === "bytes") { tally.to?.(...event.data.of); return; }
    if (word === "lost") { losses.tell(event.data.what); return; }
    this.dispatchEvent(new MessageEvent("message", { data: event.data, ports: [...(event.ports ?? [])] }));
  }
  #errs(inner, event) {
    if (inner !== this.#inner) return;
    if (!this.#heard && !event.message) {
      event.preventDefault?.();
      inner.terminate();
      this.#inner = null;
      if (Array.isArray(this.#kept) && this.#turn < PAUSES.length) { its.pause(PAUSES[this.#turn++]).then(() => this.#anew()); return; }
      losses.tell(this.#path);
    }
    const told = erring(event);
    this.dispatchEvent(told);
    if (told.defaultPrevented) event.preventDefault?.();
  }
  #anew() {
    if (!Array.isArray(this.#kept) || this.#inner !== null) return;
    this.#open();
    for (const data of this.#kept) this.#inner.postMessage(data);
  }
  postMessage(data, transfer) {
    if (!this.#heard && Array.isArray(this.#kept)) {
      try { this.#kept.push(structuredClone(data)); } catch { this.#kept = null; if (this.#inner === null) losses.tell(this.#path); }
      if (this.#inner === null && transfer !== undefined && this.#kept !== null) structuredClone(null, { transfer: Array.isArray(transfer) ? transfer : transfer.transfer ?? [] });
    }
    if (transfer === undefined) this.#inner?.postMessage(data); else this.#inner?.postMessage(data, transfer);
  }
  terminate() {
    this.#kept = null;
    this.#inner?.terminate();
    this.#inner = null;
  }
  static {
    for (const type of HANDLED) Object.defineProperty(this.prototype, "on" + type, {
      get() { return this.#on[type]?.fn ?? null; },
      set(fn) {
        if (this.#on[type]) this.removeEventListener(type, this.#on[type].hears);
        if (typeof fn !== "function") { delete this.#on[type]; return; }
        const hears = (event) => fn.call(this, event);
        this.#on[type] = { fn, hears };
        this.addEventListener(type, hears);
      },
    });
  }
})(globalThis.Worker);

const NativeFace = globalThis.FontFace;
const placed = (source) => source.replace(/url\(\s*(["']?)([^"')]+)\1\s*\)/g, (_, quote, path) => 'url("' + mediaUrl(path) + '")');
const saidOf = new WeakMap();
export const FontFace = NativeFace && class FontFace extends NativeFace {
  constructor(family, source, how) {
    const of = typeof source === "string" ? placed(source) : ArrayBuffer.isView(source) ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength).slice() : source.slice(0);
    super(family, of, how);
    saidOf.set(this, [family, of, how]);
    const asked = asker();
    this.loaded?.then(undefined, () => missing("the font " + family, asked, "it did not load"));
  }
};
export function facesHere() {
  const list = [];
  (globalThis.document?.fonts ?? globalThis.fonts)?.forEach((face) => { const said = saidOf.get(face); if (said !== undefined && face.status === "loaded") list.push(said); });
  return list;
}
