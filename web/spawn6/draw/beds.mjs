import { desk, tell } from "./desk.mjs";
import { shown } from "./rows.mjs";

const CELL = 2;
export class MeshGround {
  constructor(place, names, line) { Object.assign(this, { place, names, line, kind: "mesh", version: 0, held: new Map(), cells: new Map(), way: null }); this.follow(); }
  follow() {
    let isNews = false;
    for (const name of this.names) {
      const row = desk.world.named?.(name, this.place) ?? null, view = row ? shown[row.num] : null;
      let solid = null;
      if (view?.isUp) for (const part of view.parts.values()) if ((solid = part.triangles?.() ?? null)) break;
      const had = this.held.get(name), e = view?.matrix.elements;
      if (!solid?.indices?.length) { if (had) { this.held.delete(name); isNews = true; } continue; }
      if (had && had.version === (solid.version ?? solid) && had.matrix.every((v, k) => v === e[k])) continue;
      this.held.set(name, { solid, version: solid.version ?? solid, matrix: [...e] }); isNews = true;
    }
    if (isNews) { this.lay(); this.version++; }
    return isNews;
  }
  get isReady() { return this.held.size === this.names.length; }
  lay() {
    this.cells.clear();
    for (const { solid: { positions, indices }, matrix: e } of this.held.values()) for (let n = 0; n < indices.length; n += 3) {
      const p = [];
      for (let c = 0; c < 3; c++) { const at = 3 * indices[n + c], x = positions[at], y = positions[at + 1], z = positions[at + 2]; p.push(e[0] * x + e[4] * y + e[8] * z + e[12], e[1] * x + e[5] * y + e[9] * z + e[13], e[2] * x + e[6] * y + e[10] * z + e[14]); }
      const ux = p[3] - p[0], uy = p[4] - p[1], uz = p[5] - p[2], vx = p[6] - p[0], vy = p[7] - p[1], vz = p[8] - p[2], nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx, long = Math.hypot(nx, ny, nz);
      if (!(ny > 1e-4 * long)) continue;
      p.push(nx / long, ny / long, nz / long);
      for (let k = Math.floor(Math.min(p[2], p[5], p[8]) / CELL); k <= Math.floor(Math.max(p[2], p[5], p[8]) / CELL); k++) for (let i = Math.floor(Math.min(p[0], p[3], p[6]) / CELL); i <= Math.floor(Math.max(p[0], p[3], p[6]) / CELL); i++) { const key = i + "," + k; let list = this.cells.get(key); if (!list) this.cells.set(key, (list = [])); list.push(p); }
    }
  }
  heightAt(x, z) {
    let best = null;
    this.way = null;
    for (const p of this.cells.get(Math.floor(x / CELL) + "," + Math.floor(z / CELL)) ?? []) {
      const s = (p[3] - p[0]) * (z - p[2]) - (p[5] - p[2]) * (x - p[0]), t = (p[6] - p[3]) * (z - p[5]) - (p[8] - p[5]) * (x - p[3]), u = (p[0] - p[6]) * (z - p[8]) - (p[2] - p[8]) * (x - p[6]);
      if (Math.min(s, t, u) < -1e-9 && Math.max(s, t, u) > 1e-9) continue;
      const y = p[1] - (p[9] * (x - p[0]) + p[11] * (z - p[2])) / p[10];
      if (best === null || y > best) { best = y; this.way = p; }
    }
    return best;
  }
  normalAt(x, z, out = { x: 0, y: 1, z: 0 }) { if (this.heightAt(x, z) === null) return null; [out.x, out.y, out.z] = this.way.slice(9); return out; }
  dominantAt() { return null; }
  clearsScatter() { return false; }
  read(name, x, z) { return desk.world.ground(this.place).read(name, x, z); }
}

const SIDE = 100;
export function countOf(spec, ground, x, z) {
  const { bounds } = spec;
  if (spec.count !== undefined || bounds?.shape !== "field" || !(bounds.density > 0)) return spec.count ?? 0;
  let area = 0;
  for (let k = -SIDE; k < SIDE; k += 2) for (let i = -SIDE; i < SIDE; i += 2) if (ground.read(bounds.field, x + i + 1, z + k + 1) >= (bounds.threshold ?? 0.5)) area += 4;
  return Math.round(area * bounds.density);
}

export function bedOf(row, spec) {
  const { terrain } = desk.world.ground(row.place).place.data, layers = terrain?.decorations?.layers ?? {}, layer = layers["scatter:" + row.id] ?? layers["scatter:" + row.name];
  if (!layer) return spec;
  const templates = !layer.items?.length ? spec.templates : layer.items.map(({ kind, weight, wind, visibleRange, ...item }) => {
    if (kind === "sprite") return { weight, wind, sprite: item };
    if (kind === "scripted") return { weight, wind, primitive: { kind: "scripted", script: item.script, params: item.params, seed: item.seed }, material: item.color ? { color: item.color } : undefined };
    tell(new Error("no ground cover of kind '" + kind + "'"), "places/" + row.place + "/config.yaml terrain.decorations.layers.scatter:" + row.id);
    return {};
  });
  return { ...spec, maxDistance: layer.maxDistance ?? spec.maxDistance, templates: templates?.map((one) => (layer.material ? { ...one, material: layer.material } : one)) };
}
export function reachIn(place) { const { decorations } = desk.world.ground(place).place.data.terrain ?? {}, settings = decorations?.settings ?? {}; let far = 200; for (const layer of Object.values(decorations?.layers ?? {})) for (const item of layer?.items ?? []) far = Math.max(far, Math.min(item.maxDistance ?? settings.maxDistance ?? 200, settings.maxDistance ?? Infinity)); return far; }
