import { Worker as Thread } from "node:worker_threads";

const isPlain = (key) => typeof key === "symbol" || key === "then";
const answering = () => { const own = function () {}; return new Proxy(own, { get: (t, k) => (isPlain(k) ? undefined : k === "length" ? 0 : (t[k] ??= answering())), set: (t, k, v) => { t[k] = v; return true; }, apply: () => answering(), construct: () => answering() }); };

function flat(canvas) {
  const cells = (width, height) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) }), stops = () => ({ addColorStop() {} });
  const own = { canvas, measureText: (text) => ({ width: String(text).length * 8, actualBoundingBoxAscent: 8, actualBoundingBoxDescent: 2, actualBoundingBoxLeft: 0, actualBoundingBoxRight: 8, fontBoundingBoxAscent: 9, fontBoundingBoxDescent: 3 }), getImageData: (x, y, w, h) => cells(w, h), createImageData: cells, createLinearGradient: stops, createRadialGradient: stops };
  return new Proxy(own, { get: (t, k) => (k in t ? t[k] : isPlain(k) ? undefined : () => {}), set: (t, k, v) => { t[k] = v; return true; } });
}

class NodeWorker extends EventTarget {
  constructor(url, { name = "" } = {}) {
    super();
    this.thread = new Thread(new URL("./thread.mjs", import.meta.url), { workerData: { url: String(url), name } });
    this.thread.on("message", (data) => this.tell(new MessageEvent("message", { data })));
    this.thread.on("error", (error) => this.tell(Object.assign(new Event("error"), { error, message: error.message })));
    this.thread.unref();
  }
  tell(event) { this["on" + event.type]?.(event); this.dispatchEvent(event); }
  postMessage(data, hands) { this.thread.postMessage(data, hands?.transfer ?? hands); }
  terminate() { this.thread.terminate(); }
}
class Sheet extends EventTarget {
  constructor(width = 300, height = 150) { super(); Object.assign(this, { width, height }); }
  getContext(kind) { return kind === "2d" ? (this.drawn ??= flat(this)) : null; }
}

const GIVEN = {
  addEventListener() {}, removeEventListener() {}, requestAnimationFrame: () => 0, devicePixelRatio: 1, innerWidth: 800, innerHeight: 600,
  matchMedia: () => ({ matches: false, addEventListener() {} }), location: new URL("https://game.test/"), Worker: NodeWorker, OffscreenCanvas: Sheet, HTMLCanvasElement: Sheet,
};

const loosens = (name) => { const native = globalThis[name]; globalThis[name] = (...given) => { const timer = native(...given); timer.unref?.(); return timer; }; };
let isLaid = false;

export function layBrowser() {
  if (isLaid) return;
  isLaid = true;
  loosens("setTimeout");
  loosens("setInterval");
  GIVEN.document = answering();
  GIVEN.window = GIVEN.self = globalThis;
  for (const name of ["HTMLElement", "AudioContext", "Image", "FontFace", "ResizeObserver", "IntersectionObserver", "MutationObserver", "GPUBufferUsage"]) GIVEN[name] = class {};
  for (const [name, value] of Object.entries(GIVEN)) if (!(name in globalThis)) Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
}
