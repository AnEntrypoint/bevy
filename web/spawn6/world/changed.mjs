import { isMap, plain, same } from "./value.mjs";

function readGlob(glob) {
  const parts = glob.split(".");
  let scope, id = null, place = null, rest;
  if (parts[0] !== "place" && parts[0] !== "world") throw new Error(`ctx.changed(${glob}): a path begins with place. or world.`);
  if (parts[0] === "world" && parts[1] === "places") { place = parts[2] ?? "*"; parts.splice(0, 3, "place"); } else if (parts[0] === "world") place = "*"; else place = ".";
  if (parts[1] === "players" || parts[1] === "objects") { scope = parts[1]; id = parts[2] ?? "*"; rest = parts.slice(3); } else { scope = parts[0]; rest = parts.slice(1); }
  return { scope, id, place, rest, head: glob.split(".") };
}

export class Cursor {
  constructor(world, glob, placeId) {
    this.world = world;
    this.glob = readGlob(glob);
    this.placeId = placeId;
    this.text = glob;
    this.last = new Map();
    this.pending = new Set();
    for (const row of world.table) if (row && row.alive && this.covers(row)) this.pending.add(row);
  }

  covers(row) {
    const { scope, id, place } = this.glob;
    if (scope === "world") return row.kind === "world";
    const where = row.kind === "place" ? row.id : row.place;
    if (place !== "*" && where !== (place === "." ? this.placeId : place)) return false;
    if (scope === "place") return row.kind === "place";
    if (scope === "players" ? row.kind !== "player" : row.kind !== "player" && row.kind !== "object") return false;
    return id === "*" || row.name === id;
  }

  note(row, path) {
    if (this.pending.has(row)) return;
    const root = this.glob.rest[0];
    if (root !== undefined && root !== "*" && root !== "**" && path !== null) {
      const dot = path.indexOf("."), own = dot < 0 ? path.length : dot;
      if (own !== root.length || !path.startsWith(root)) return;
    }
    if (this.covers(row)) this.pending.add(row);
  }

  gone(row) { if (this.last.has(row)) this.pending.add(row); }

  pathOf(row, tail) {
    const { scope } = this.glob, head = scope === "world" ? "world" : scope === "place" ? (this.glob.place === "." ? "place" : `world.places.${row.id}`) : this.glob.place === "." ? `place.${scope}.${row.name}` : this.glob.place === "*" ? `world.${scope}.${row.id}` : `world.places.${row.place}.${scope}.${row.id}`;
    return tail === "" ? head : `${head}.${tail}`;
  }

  take() {
    const out = [];
    for (const row of this.pending) {
      const now = new Map();
      if (row.alive && this.covers(row)) collect(this.world.readable(row, this.glob.rest[0]), this.glob.rest, 0, "", now);
      const before = this.last.get(row);
      for (const [tail, value] of now) {
        const prev = before?.get(tail);
        if (before?.has(tail) && same(prev, value)) { now.set(tail, prev); continue; }
        const kept = plain(value);
        out.push({ path: this.pathOf(row, tail), value: kept, prev });
        now.set(tail, kept);
      }
      if (before) for (const [tail, prev] of before) if (!now.has(tail)) out.push({ path: this.pathOf(row, tail), value: undefined, prev });
      if (now.size > 0) this.last.set(row, now); else this.last.delete(row);
    }
    this.pending.clear();
    return out;
  }
}

function collect(value, rest, i, path, out) {
  if (value === undefined) return;
  if (i === rest.length) { out.set(path, value); return; }
  const seg = rest[i];
  if (seg === "**") {
    if (isMap(value)) for (const key of Object.keys(value)) collect(value[key], rest, i, path === "" ? key : `${path}.${key}`, out);
    else out.set(path, value);
    return;
  }
  if (value === null || typeof value !== "object") return;
  if (seg === "*") { for (const key of Object.keys(value)) if (!key.startsWith("~")) collect(value[key], rest, i + 1, path === "" ? key : `${path}.${key}`, out); return; }
  collect(value[seg], rest, i + 1, path === "" ? seg : `${path}.${seg}`, out);
}
