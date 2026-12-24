import { unpackAll, unpackPicture } from "./unpack.mjs";

const buffersOf = (its) => {
  const out = new Set();
  const add = (cells) => { if (cells?.buffer instanceof ArrayBuffer) out.add(cells.buffer); };
  for (const cells of its.views?.values() ?? []) add(cells);
  for (const face of its.faces ?? []) { add(face.index); for (const cells of Object.values(face.attributes)) add(cells); }
  for (const cells of its.levels ?? []) add(cells);
  add(its.mean);
  return [...out];
};
export async function answer({ id, picture, model }) {
  try { const its = picture ? await unpackPicture(...picture) : await unpackAll(model); return [{ id, its }, buffersOf(its)]; }
  catch (error) { return [{ id, fault: String(error?.message ?? error) }, []]; }
}
if (typeof WorkerGlobalScope !== "undefined" && globalThis instanceof WorkerGlobalScope) {
  let turn = Promise.resolve();
  globalThis.onmessage = ({ data }) => { turn = turn.then(async () => postMessage(...(await answer(data)))); };
}
