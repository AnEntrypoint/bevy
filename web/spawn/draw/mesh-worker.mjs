import { shapeOf, Bytes } from "./writer.mjs";

const STOP = new Error("the page has to answer");
const out = new Bytes(), rests = new Set();

export const keyOf = (need) => (need.read ? "r" + need.read.join("\u0000") : need.table !== undefined ? "t" + need.table : "s" + need.nth);

function thingOf(state, base) {
  const read = (key) => {
    const path = [...base, key], need = { read: path }, got = state.known.get(keyOf(need));
    if (!got) { state.need ??= need; throw STOP; }
    state.reads.push(path);
    return got.branch ? thingOf(state, path) : got.v;
  };
  const refuse = () => { state.refused ??= "the mesh walks or writes its thing"; throw STOP; };
  return new Proxy({}, {
    get: (_, key) => (typeof key === "string" ? read(key) : refuse()),
    has: (_, key) => (typeof key === "string" ? read(key) !== undefined : refuse()),
    ownKeys: refuse, set: refuse, defineProperty: refuse, deleteProperty: refuse, getPrototypeOf: refuse, getOwnPropertyDescriptor: refuse,
  });
}

export function attempt(exports, job, known) {
  const fn = exports[job.name], shape = shapeOf(job.attributes, job.instanceAttributes), stride = shape.layout.stride;
  const state = { known, need: null, refused: null, reads: [] }, made = { solid: Infinity };
  out.top = 0;
  const vertex = shape.make(out);
  vertex.places = (array, from = 0, count = array.length / 3) => { const n = count > array.length / 3 ? Math.floor(count / 3) : count; out.need(n * stride); for (let i = 0, k = from; i < n; i++) vertex(array[k++], array[k++], array[k++]); };
  const answer = (need) => { const got = known.get(keyOf(need)); if (!got) { state.need ??= need; throw STOP; } return got.v; };
  let nth = 0, waits = false;
  const m = {
    lod: job.lod, surfaces: job.hasSurfaces ? exports.surfaces : undefined, textures: job.hasTextures ? exports.textures : undefined,
    vertex, dye(r, g, b) { made.dye = [r, g, b]; }, within(meters) { made.within = meters; }, none() { made.none = true; },
    drawn() { if (made.solid === Infinity) { made.solid = out.top / stride; made.drawnFrom = true; } },
    table(name) { const is = answer({ table: name }); if (is === null) waits ||= false; return is; },
    waits() {},
    same(list, key, keysOfLevels) { if (job.isProof) return false; const is = answer({ nth: nth++, same: [list, key, typeof keysOfLevels === "function"] }); if (is) made.isKept = true; return is; },
    rests(rest, soon) { rests.add(rest); return soon ? true : performance.now(); },
    instance() { state.refused ??= "the mesh stands other meshes"; throw STOP; },
  };
  try { fn(m, job.lod, thingOf(state, [])); } catch (error) { if (error !== STOP) state.refused ??= String(error?.stack ?? error); }
  const bytes = out.taken();
  if (out.room > 1 << 25) out.lay(new ArrayBuffer(65536));
  if (state.refused) return { refuse: state.refused };
  if (state.need) return { need: state.need };
  return { done: { ...made, bytes: made.isKept ? null : bytes, reads: state.reads } };
}

export function hands(post, load = (url) => import(url)) {
  const loaded = new Map(), failed = new Set();
  let now = null, idle = 0;
  const go = async () => {
    const { job, known } = now;
    let said;
    try {
      for (const url of job.with) if (!loaded.has(url) && !failed.has(url)) { try { loaded.set(url, await load(url)); } catch { failed.add(url); } }
      let exports = loaded.get(job.url);
      if (!exports) loaded.set(job.url, (exports = await load(job.url)));
      said = attempt(exports, job, known);
    } catch (error) { said = { refuse: String(error?.stack ?? error) }; }
    if (!said.need) { now = null; idle = setTimeout(() => { for (const rest of rests) try { rest(); } catch {} rests.clear(); }, 2000); }
    try { post({ id: job.id, ...said }, said.done?.bytes ? [said.done.bytes.buffer] : []); }
    catch (error) { now = null; post({ id: job.id, refuse: String(error?.message ?? error) }, []); }
  };
  return (data) => {
    if (data.job) { clearTimeout(idle); now = { job: data.job, known: new Map(data.job.known) }; go(); }
    else if (now && data.id === now.job.id) { now.known.set(data.have[0], data.have[1]); go(); }
  };
}
