import { mediaUrl, codeUrl, workerName } from "./site.mjs";

export const makeWorker = (fault) => globalThis.Worker && class Worker extends globalThis.Worker {
  constructor(path, options = {}) {
    const url = codeUrl(path), ours = !/^(blob|data):/.test(url);
    super(url, { type: options.type ?? (ours ? "module" : "classic"), name: ours ? workerName() : options.name });
    this.addEventListener("error", (event) => fault(event.error ?? event.message ?? "a worker stopped", String(path) + (event.lineno ? ":" + event.lineno : "")));
  }
};

const NativeFace = globalThis.FontFace;
const placed = (source) => source.replace(/url\(\s*(["']?)([^"')]+)\1\s*\)/g, (_, quote, path) => 'url("' + mediaUrl(path) + '")');
export const FontFace = NativeFace && class FontFace extends NativeFace {
  constructor(family, source, how) { super(family, typeof source === "string" ? placed(source) : source, how); }
};
