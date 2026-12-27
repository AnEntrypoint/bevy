export function keepCanvasesOnProcessor(world = globalThis) {
  for (const kind of ["HTMLCanvasElement", "OffscreenCanvas"]) {
    const proto = world[kind]?.prototype;
    if (!proto?.getContext) continue;
    const get = proto.getContext;
    proto.getContext = function (type, options) { return get.call(this, type, type === "2d" ? { ...options, willReadFrequently: true } : options); };
  }
}

keepCanvasesOnProcessor();
