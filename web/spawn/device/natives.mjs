import { mediaUrl, codeUrl, workerName } from "./site.mjs";
import { asker, missing, placeIn } from "./faults.mjs";

export const makeWorker = (fault) => globalThis.Worker && class Worker extends globalThis.Worker {
  constructor(path, options = {}) {
    const url = codeUrl(path), ours = !/^(blob|data):/.test(url);
    super(url, { type: options.type ?? (ours ? "module" : "classic"), name: ours ? workerName() : options.name });
    this.addEventListener("error", (event) => fault(event.error ?? event.message ?? "a worker stopped", placeIn(event.filename + ":" + event.lineno) || String(path)));
  }
};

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
