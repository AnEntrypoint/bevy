const isPlain = (key) => typeof key === "symbol" || key === "then";
const answering = () => { const own = function () {}; return new Proxy(own, { get: (t, k) => (isPlain(k) ? undefined : k === "length" ? 0 : (t[k] ??= answering())), set: (t, k, v) => { t[k] = v; return true; }, apply: () => answering(), construct: () => answering() }); };

function flat(canvas) {
  const cells = (width, height) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) }), stops = () => ({ addColorStop() {} });
  const own = { canvas, measureText: (text) => ({ width: String(text).length * 8, actualBoundingBoxAscent: 8, actualBoundingBoxDescent: 2, actualBoundingBoxLeft: 0, actualBoundingBoxRight: 8, fontBoundingBoxAscent: 9, fontBoundingBoxDescent: 3 }), getImageData: (x, y, w, h) => cells(w, h), createImageData: cells, createLinearGradient: stops, createRadialGradient: stops };
  return new Proxy(own, { get: (t, k) => (k in t ? t[k] : isPlain(k) ? undefined : () => {}), set: (t, k, v) => { t[k] = v; return true; } });
}

class Quiet extends EventTarget { postMessage() {} terminate() {} close() {} start() {} }
class Sheet extends EventTarget {
  constructor(width = 300, height = 150) { super(); Object.assign(this, { width, height }); }
  getContext(kind) { return kind === "2d" ? (this.drawn ??= flat(this)) : null; }
}

const GIVEN = {
  addEventListener() {}, removeEventListener() {}, requestAnimationFrame: () => 0, devicePixelRatio: 1, innerWidth: 800, innerHeight: 600,
  matchMedia: () => ({ matches: false, addEventListener() {} }), location: new URL("https://game.test/"), Worker: Quiet, OffscreenCanvas: Sheet, HTMLCanvasElement: Sheet,
};

export function layBrowser() {
  GIVEN.document = answering();
  GIVEN.window = GIVEN.self = globalThis;
  for (const name of ["HTMLElement", "AudioContext", "Image", "FontFace", "ResizeObserver", "IntersectionObserver", "MutationObserver", "GPUBufferUsage"]) GIVEN[name] = class {};
  for (const [name, value] of Object.entries(GIVEN)) if (!(name in globalThis)) Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
}
