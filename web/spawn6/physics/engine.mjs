export const desk = { engine: null, memory: null, view: null, loading: null };

export function setEngine(engine, memory) {
  desk.engine = engine;
  desk.memory = memory;
  desk.view = null;
  known.clear();
}

export function loadEngine(kit = null) {
  if (desk.engine !== null) return Promise.resolve(desk);
  desk.loading ??= (async () => {
    const engine = kit?.engine ?? await import("../../spawn/engine/spawn.js"), memory = kit?.engineMemory ?? (await engine.default()).memory;
    if (typeof engine.yard_new !== "function" || typeof engine.yard_strangers !== "function") throw new Error("the engine in spawn/engine is older than the physics of Spawn 6 games: it has no yards; build the engine anew");
    if (kit !== null) { kit.engine = engine; kit.engineMemory = memory; }
    setEngine(engine, memory);
    return desk;
  })().catch((error) => { desk.loading = null; throw error; });
  return desk.loading;
}

export function room(count = 256) {
  const { engine, memory } = desk, most = count < 256 ? 256 : count, at = engine.yard_numbers(most), view = desk.view;
  if (view !== null && view.byteOffset === at && view.buffer === memory.buffer && view.length >= most) return view;
  return (desk.view = new Float64Array(memory.buffer, at, most));
}

export function bytes(count) {
  const at = desk.engine.yard_bytes(count);
  return new Uint8Array(desk.memory.buffer, at, count);
}

const known = new Map(), MOST = 4096;

export function shapeOf(key, make) {
  let id = known.get(key);
  if (id !== undefined) return id;
  if (known.size >= MOST) {
    for (const old of known.values()) if (old > 0) desk.engine.yard_shape_drop(old);
    known.clear();
  }
  id = make(desk.engine);
  known.set(key, id);
  return id;
}

export const ballOf = (radius) => shapeOf(`1,${radius}`, (e) => e.yard_shape(1, radius, 0, 0));
export const boxOf = (x, y, z) => shapeOf(`0,${x},${y},${z}`, (e) => e.yard_shape(0, x, y, z));
export const capsuleOf = (half, radius) => (half > 1e-6 ? shapeOf(`2,${half},${radius}`, (e) => e.yard_shape(2, half, radius, 0)) : ballOf(radius));

export function hullOf(key, points) {
  return shapeOf(`h${key}`, (e) => { room(points.length).set(points); return e.yard_hull(points.length / 3); });
}

export function meshOf(key, points, corners) {
  return shapeOf(`m${key}`, (e) => { const n = room(points.length + corners.length); n.set(points); n.set(corners, points.length); return e.yard_mesh(points.length / 3, corners.length / 3); });
}

export function fieldShape(heights, rows, columns, wide, deep) {
  room(heights.length).set(heights);
  return desk.engine.yard_field(rows, columns, wide, deep);
}
